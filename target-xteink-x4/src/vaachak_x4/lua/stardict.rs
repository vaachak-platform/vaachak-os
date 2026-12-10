// StarDict dictionaries on the SD card, read the way CrossPoint reads them.
//
// A dictionary is a folder under `/dictionaries/` (or `/.dictionaries/`) with:
//
// - `<name>.ifo`: text, `StarDict's dict ifo file` then `key=value` lines.
// - `<name>.idx`: sorted entries `word\0` + u32 BE offset + u32 BE size.
// - `<name>.dict` or `<name>.dict.dz`: the definitions. `.dz` is dictzip, a
//   gzip file cut into chunks that can be inflated on their own.
//
// The idx is sorted by `g_ascii_strcasecmp`, then `strcmp`. A lookup binary
// searches a small in-memory "quick index" (the first word of every block of
// entries and that block's offset in the idx), then reads one block of the
// idx from the card. The quick index is built once by reading the whole idx
// and is saved next to the dictionary as `VAACHAK.QIX`.
//
// Nothing here touches the SD card: every read goes through a callback
// `FnMut(offset, &mut buf) -> Result<bytes_read, &'static str>`, so the
// module runs in host tests too.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

pub const STARDICT_ROOT_DIRS: [&str; 2] = [".dictionaries", "dictionaries"];
pub const STARDICT_QUICK_INDEX_FILE: &str = "VAACHAK.QIX";
pub const STARDICT_MAX_DICTIONARIES: usize = 8;
/// Longest definition kept, in bytes of the raw entry.
pub const STARDICT_MAX_DEFINITION_BYTES: usize = 12 * 1024;
/// Largest `.ifo` file read.
pub const STARDICT_MAX_IFO_BYTES: usize = 2048;
/// Most blocks in a quick index, so its size stays small whatever the
/// dictionary's size.
pub const QUICK_INDEX_MAX_BLOCKS: u32 = 1024;
pub const QUICK_INDEX_MIN_STRIDE: u32 = 16;
/// Longest head word stored per block. Longer heads are cut; the linear
/// scan after the binary search still finds the right entry.
pub const QUICK_INDEX_MAX_HEAD: usize = 48;
const QUICK_INDEX_MAGIC: &[u8; 8] = b"VQIX\x01\0\0\0";
/// StarDict words are at most 256 bytes.
const MAX_WORD_BYTES: usize = 256;
const IDX_ENTRY_TAIL: usize = 8;
const IDX_SCAN_BUF: usize = 4096;
const DEFLATE_WINDOW: usize = 32 * 1024;
const DEFLATE_READ_BUF: usize = 4096;

pub type ReadResult = Result<usize, &'static str>;

// ---------------------------------------------------------------- .ifo

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IfoInfo {
    pub bookname: String,
    pub wordcount: u32,
    pub idx_file_size: u32,
    pub offset_bits_64: bool,
    pub same_type_sequence: String,
    pub syn_word_count: u32,
}

pub fn parse_ifo(text: &str) -> Result<IfoInfo, &'static str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("").trim();
    if first != "StarDict's dict ifo file" {
        return Err("not a StarDict .ifo file");
    }
    let mut info = IfoInfo::default();
    for line in lines {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim_end_matches('\r').trim();
        match key {
            "bookname" => info.bookname = String::from(value),
            "wordcount" => info.wordcount = value.parse().unwrap_or(0),
            "idxfilesize" => info.idx_file_size = value.parse().unwrap_or(0),
            "idxoffsetbits" => info.offset_bits_64 = value == "64",
            "sametypesequence" => info.same_type_sequence = String::from(value),
            "synwordcount" => info.syn_word_count = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    Ok(info)
}

// ---------------------------------------------------------------- order

/// `g_ascii_strcasecmp`: bytes compared with ASCII letters lowercased.
pub fn ascii_casecmp(a: &[u8], b: &[u8]) -> Ordering {
    let n = a.len().min(b.len());
    for i in 0..n {
        let x = a[i].to_ascii_lowercase();
        let y = b[i].to_ascii_lowercase();
        if x != y {
            return x.cmp(&y);
        }
    }
    a.len().cmp(&b.len())
}

/// The order of a StarDict `.idx`: case-insensitive first, then exact.
pub fn stardict_cmp(a: &[u8], b: &[u8]) -> Ordering {
    match ascii_casecmp(a, b) {
        Ordering::Equal => a.cmp(b),
        other => other,
    }
}

// ---------------------------------------------------------------- .idx

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdxEntry {
    pub word: String,
    pub offset: u32,
    pub size: u32,
}

/// Parses one entry at the start of `buf`. Returns the word's bytes, the
/// definition's offset and size, and the entry's length, or `None` when
/// `buf` ends before the entry does.
pub fn parse_idx_entry(buf: &[u8]) -> Option<(&[u8], u32, u32, usize)> {
    let nul = buf.iter().take(MAX_WORD_BYTES + 1).position(|&b| b == 0)?;
    let end = nul + 1 + IDX_ENTRY_TAIL;
    if buf.len() < end {
        return None;
    }
    let t = &buf[nul + 1..end];
    let offset = u32::from_be_bytes([t[0], t[1], t[2], t[3]]);
    let size = u32::from_be_bytes([t[4], t[5], t[6], t[7]]);
    Some((&buf[..nul], offset, size, end))
}

// ---------------------------------------------------------------- quick index

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuickIndex {
    pub idx_size: u32,
    pub entries: u32,
    pub stride: u32,
    /// Offset in the idx of each block's first entry.
    pub offsets: Vec<u32>,
    /// Each block's first word, cut to `QUICK_INDEX_MAX_HEAD` bytes.
    pub heads: Vec<Vec<u8>>,
}

pub fn quick_index_stride(wordcount: u32) -> u32 {
    let per_block = wordcount.div_ceil(QUICK_INDEX_MAX_BLOCKS);
    per_block.max(QUICK_INDEX_MIN_STRIDE)
}

/// Builds a quick index from the idx bytes pushed in order, in any chunk
/// sizes.
pub struct QuickIndexBuilder {
    index: QuickIndex,
    carry: Vec<u8>,
    pos: u32,
}

impl QuickIndexBuilder {
    pub fn new(idx_size: u32, wordcount: u32) -> Self {
        Self {
            index: QuickIndex {
                idx_size,
                entries: 0,
                stride: quick_index_stride(wordcount),
                offsets: Vec::new(),
                heads: Vec::new(),
            },
            carry: Vec::new(),
            pos: 0,
        }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        self.carry.extend_from_slice(bytes);
        let mut at = 0usize;
        while let Some((word, _off, _size, len)) = parse_idx_entry(&self.carry[at..]) {
            if self.index.entries.is_multiple_of(self.index.stride) {
                let head = &word[..word.len().min(QUICK_INDEX_MAX_HEAD)];
                self.index.offsets.push(self.pos);
                self.index.heads.push(Vec::from(head));
            }
            self.index.entries += 1;
            self.pos += len as u32;
            at += len;
        }
        self.carry.drain(..at);
        if self.carry.len() > MAX_WORD_BYTES + 1 + IDX_ENTRY_TAIL {
            return Err("idx entry too long");
        }
        Ok(())
    }

    pub fn finish(self) -> Result<QuickIndex, &'static str> {
        if !self.carry.is_empty() {
            return Err("idx ends inside an entry");
        }
        Ok(self.index)
    }
}

/// Reads the whole idx through `read` and builds its quick index.
pub fn build_quick_index<R>(
    read: &mut R,
    idx_size: u32,
    wordcount: u32,
) -> Result<QuickIndex, &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    let mut builder = QuickIndexBuilder::new(idx_size, wordcount);
    let mut buf = alloc::vec![0u8; 8 * 1024];
    let mut pos = 0u32;
    while pos < idx_size {
        let want = buf.len().min((idx_size - pos) as usize);
        let n = read(pos, &mut buf[..want])?;
        if n == 0 {
            return Err("idx shorter than expected");
        }
        builder.push(&buf[..n])?;
        pos += n as u32;
    }
    builder.finish()
}

impl QuickIndex {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(QUICK_INDEX_MAGIC);
        for v in [
            self.idx_size,
            self.entries,
            self.stride,
            self.offsets.len() as u32,
        ] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for (offset, head) in self.offsets.iter().zip(self.heads.iter()) {
            out.extend_from_slice(&offset.to_le_bytes());
            out.push(head.len() as u8);
            out.extend_from_slice(head);
        }
        out
    }

    /// Parses a saved quick index. It is refused when it was built for an
    /// idx of another size, so a replaced dictionary is indexed again.
    pub fn from_bytes(bytes: &[u8], idx_size: u32) -> Option<Self> {
        if bytes.len() < 24 || &bytes[..8] != QUICK_INDEX_MAGIC {
            return None;
        }
        let word = |at: usize| {
            bytes
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let saved_size = word(8)?;
        let entries = word(12)?;
        let stride = word(16)?;
        let blocks = word(20)? as usize;
        if saved_size != idx_size || stride == 0 || blocks > QUICK_INDEX_MAX_BLOCKS as usize + 1 {
            return None;
        }
        let mut index = QuickIndex {
            idx_size,
            entries,
            stride,
            offsets: Vec::with_capacity(blocks),
            heads: Vec::with_capacity(blocks),
        };
        let mut at = 24usize;
        for _ in 0..blocks {
            let offset = word(at)?;
            let len = *bytes.get(at + 4)? as usize;
            let head = bytes.get(at + 5..at + 5 + len)?;
            index.offsets.push(offset);
            index.heads.push(Vec::from(head));
            at += 5 + len;
        }
        if at != bytes.len() {
            return None;
        }
        Some(index)
    }

    /// The block to start scanning for `query`: the last block whose head
    /// sorts before or at the query, case ignored.
    fn start_block(&self, query: &[u8]) -> usize {
        // partition point: first head that sorts after the query
        let after = self
            .heads
            .partition_point(|head| ascii_casecmp(head, query) != Ordering::Greater);
        after.saturating_sub(1)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupHit {
    pub entry: IdxEntry,
    /// The word equals the query, case ignored.
    pub exact: bool,
    /// Offset in the idx of the entry, and of the one after it.
    pub idx_offset: u32,
    pub next_idx_offset: u32,
}

/// Finds the first entry that sorts at or after `query`, case ignored: the
/// word itself, or the nearest word after it. `None` when the query sorts
/// after every word.
pub fn lookup<R>(
    index: &QuickIndex,
    read_idx: &mut R,
    query: &str,
) -> Result<Option<LookupHit>, &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    if index.offsets.is_empty() {
        return Ok(None);
    }
    let q = query.as_bytes();
    let start = index.offsets[index.start_block(q)];
    scan_from(index.idx_size, read_idx, start, |word| {
        ascii_casecmp(word, q) != Ordering::Less
    })
    .map(|hit| {
        hit.map(|mut hit| {
            hit.exact = ascii_casecmp(hit.entry.word.as_bytes(), q) == Ordering::Equal;
            hit
        })
    })
}

/// The entry at `idx_offset` (from a hit's `next_idx_offset`), for paging
/// through words in order.
pub fn entry_at<R>(
    idx_size: u32,
    read_idx: &mut R,
    idx_offset: u32,
) -> Result<Option<LookupHit>, &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    scan_from(idx_size, read_idx, idx_offset, |_| true)
}

fn scan_from<R, P>(
    idx_size: u32,
    read_idx: &mut R,
    mut pos: u32,
    mut stop: P,
) -> Result<Option<LookupHit>, &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
    P: FnMut(&[u8]) -> bool,
{
    let mut buf = alloc::vec![0u8; IDX_SCAN_BUF];
    while pos < idx_size {
        let want = buf.len().min((idx_size - pos) as usize);
        let n = read_idx(pos, &mut buf[..want])?;
        if n == 0 {
            return Err("idx read ended early");
        }
        let mut at = 0usize;
        let mut parsed_any = false;
        while let Some((word, offset, size, len)) = parse_idx_entry(&buf[at..n]) {
            parsed_any = true;
            if stop(word) {
                let entry_pos = pos + at as u32;
                return Ok(Some(LookupHit {
                    entry: IdxEntry {
                        word: String::from_utf8_lossy(word).into_owned(),
                        offset,
                        size,
                    },
                    exact: false,
                    idx_offset: entry_pos,
                    next_idx_offset: entry_pos + len as u32,
                }));
            }
            at += len;
        }
        if !parsed_any {
            return Err("idx entry too long");
        }
        pos += at as u32;
    }
    Ok(None)
}

// ---------------------------------------------------------------- .dict

/// Reads `size` bytes at `offset` of a plain `.dict`.
pub fn read_plain_range<R>(
    read: &mut R,
    offset: u32,
    size: u32,
    out: &mut Vec<u8>,
) -> Result<(), &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    out.clear();
    out.resize(size as usize, 0);
    let mut done = 0usize;
    while done < out.len() {
        let n = read(offset + done as u32, &mut out[done..])?;
        if n == 0 {
            return Err("dict read ended early");
        }
        done += n;
    }
    Ok(())
}

/// The chunk table of a dictzip file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictZip {
    /// Uncompressed bytes per chunk.
    pub chunk_len: u32,
    /// File offset of each chunk's compressed data, plus one past the last.
    pub chunk_offsets: Vec<u32>,
}

/// Reads a dictzip header: the gzip header and its "RA" extra field.
pub fn parse_dictzip_header<R>(read: &mut R) -> Result<DictZip, &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    let mut fixed = [0u8; 12];
    read_exact(read, 0, &mut fixed)?;
    if fixed[0] != 0x1f || fixed[1] != 0x8b || fixed[2] != 8 {
        return Err("dict.dz is not gzip");
    }
    let flags = fixed[3];
    if flags & 0x04 == 0 {
        return Err("dict.dz has no dictzip table");
    }
    let xlen = u16::from_le_bytes([fixed[10], fixed[11]]) as usize;
    let mut extra = alloc::vec![0u8; xlen];
    read_exact(read, 12, &mut extra)?;

    let mut table: Option<(u32, Vec<u16>)> = None;
    let mut at = 0usize;
    while at + 4 <= extra.len() {
        let si = (extra[at], extra[at + 1]);
        let len = u16::from_le_bytes([extra[at + 2], extra[at + 3]]) as usize;
        let data = extra
            .get(at + 4..at + 4 + len)
            .ok_or("dict.dz extra field cut")?;
        if si == (b'R', b'A') && data.len() >= 6 {
            let chlen = u16::from_le_bytes([data[2], data[3]]) as u32;
            let chcnt = u16::from_le_bytes([data[4], data[5]]) as usize;
            if data.len() < 6 + chcnt * 2 || chlen == 0 {
                return Err("dict.dz chunk table cut");
            }
            let sizes = (0..chcnt)
                .map(|i| u16::from_le_bytes([data[6 + i * 2], data[7 + i * 2]]))
                .collect();
            table = Some((chlen, sizes));
        }
        at += 4 + len;
    }
    let (chunk_len, sizes) = table.ok_or("dict.dz has no dictzip table")?;

    let mut pos = 12 + xlen as u32;
    // FNAME, FCOMMENT: zero-terminated strings
    for flag in [0x08u8, 0x10] {
        if flags & flag != 0 {
            pos = skip_cstring(read, pos)?;
        }
    }
    if flags & 0x02 != 0 {
        pos += 2;
    }
    let mut chunk_offsets = Vec::with_capacity(sizes.len() + 1);
    chunk_offsets.push(pos);
    for size in sizes {
        pos += size as u32;
        chunk_offsets.push(pos);
    }
    Ok(DictZip {
        chunk_len,
        chunk_offsets,
    })
}

fn read_exact<R>(read: &mut R, offset: u32, out: &mut [u8]) -> Result<(), &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    let mut done = 0usize;
    while done < out.len() {
        let n = read(offset + done as u32, &mut out[done..])?;
        if n == 0 {
            return Err("file ended early");
        }
        done += n;
    }
    Ok(())
}

fn skip_cstring<R>(read: &mut R, mut pos: u32) -> Result<u32, &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    let mut buf = [0u8; 64];
    loop {
        let n = read(pos, &mut buf)?;
        if n == 0 {
            return Err("dict.dz header cut");
        }
        if let Some(i) = buf[..n].iter().position(|&b| b == 0) {
            return Ok(pos + i as u32 + 1);
        }
        pos += n as u32;
    }
}

/// Reads `size` bytes at uncompressed `offset` of a dictzip file. It
/// inflates from the start of the chunk that holds `offset`, through a
/// 32 KB window, and keeps going into the next chunks when the entry
/// crosses one.
pub fn read_dictzip_range<R>(
    dz: &DictZip,
    read: &mut R,
    offset: u32,
    size: u32,
    out: &mut Vec<u8>,
) -> Result<(), &'static str>
where
    R: FnMut(u32, &mut [u8]) -> ReadResult,
{
    use miniz_oxide::inflate::TINFLStatus;
    use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};

    out.clear();
    if size == 0 {
        return Ok(());
    }
    let chunk = (offset / dz.chunk_len) as usize;
    if chunk + 1 >= dz.chunk_offsets.len() {
        return Err("definition past the end of dict.dz");
    }
    let mut skip = (offset - chunk as u32 * dz.chunk_len) as usize;
    let want = size as usize;
    let mut file_pos = dz.chunk_offsets[chunk];
    let file_end = *dz.chunk_offsets.last().unwrap_or(&file_pos);

    // allocated zeroed on the heap: built on the stack it would take 11 KB
    // of it (a zeroed decompressor is a fresh one)
    let layout = core::alloc::Layout::new::<DecompressorOxide>();
    // SAFETY: the layout is the decompressor's, and all zeros is its start
    // state, the same as `DecompressorOxide::new()`
    let ptr = unsafe { alloc::alloc::alloc_zeroed(layout) } as *mut DecompressorOxide;
    if ptr.is_null() {
        return Err("Not enough memory to read dict.dz");
    }
    // SAFETY: allocated just above with the global allocator and this layout
    let mut decomp: Box<DecompressorOxide> = unsafe { Box::from_raw(ptr) };
    let mut window = alloc::vec![0u8; DEFLATE_WINDOW];
    let mut rbuf = alloc::vec![0u8; DEFLATE_READ_BUF];
    let mut in_avail = 0usize;
    let mut write_pos = 0usize;
    out.reserve(want);

    loop {
        if in_avail < rbuf.len() && file_pos < file_end {
            let room = (rbuf.len() - in_avail).min((file_end - file_pos) as usize);
            let n = read(file_pos, &mut rbuf[in_avail..in_avail + room])?;
            if n == 0 {
                return Err("dict.dz read ended early");
            }
            file_pos += n as u32;
            in_avail += n;
        }
        let flags = if file_pos < file_end {
            inflate_flags::TINFL_FLAG_HAS_MORE_INPUT
        } else {
            0
        };
        let (status, consumed, produced) = decompress(
            &mut decomp,
            &rbuf[..in_avail],
            &mut window,
            write_pos,
            flags,
        );

        // take the produced bytes we want
        let mut produced_slice = &window[write_pos..write_pos + produced];
        if skip > 0 {
            let s = skip.min(produced_slice.len());
            skip -= s;
            produced_slice = &produced_slice[s..];
        }
        if skip == 0 && !produced_slice.is_empty() {
            let take = produced_slice.len().min(want - out.len());
            out.extend_from_slice(&produced_slice[..take]);
        }
        if out.len() >= want {
            return Ok(());
        }

        write_pos = (write_pos + produced) & (DEFLATE_WINDOW - 1);
        rbuf.copy_within(consumed..in_avail, 0);
        in_avail -= consumed;

        match status {
            TINFLStatus::Done => return Err("dict.dz ended inside an entry"),
            TINFLStatus::NeedsMoreInput | TINFLStatus::HasMoreOutput => {
                if consumed == 0 && produced == 0 && file_pos >= file_end {
                    return Err("dict.dz ended inside an entry");
                }
            }
            _ => return Err("dict.dz data damaged"),
        }
    }
}

// ---------------------------------------------------------------- text

/// Turns a raw definition into plain text lines, by its type fields.
pub fn definition_text(raw: &[u8], same_type_sequence: &str) -> String {
    let mut out = String::new();
    let mut push_field = |kind: u8, data: &[u8]| {
        let text = match kind {
            b'm' | b'l' | b'y' | b'k' | b'w' => plain_text(data),
            b't' => {
                let t = plain_text(data);
                if t.is_empty() {
                    t
                } else {
                    let mut s = String::from("/");
                    s.push_str(&t);
                    s.push('/');
                    s
                }
            }
            b'g' | b'x' | b'h' => markup_to_text(data),
            _ => String::new(),
        };
        let text = text.trim();
        if !text.is_empty() {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(text);
        }
    };

    let mut at = 0usize;
    if !same_type_sequence.is_empty() {
        let kinds = same_type_sequence.as_bytes();
        for (i, &kind) in kinds.iter().enumerate() {
            if at >= raw.len() {
                break;
            }
            let last = i + 1 == kinds.len();
            let (data, next) = if last {
                (&raw[at..], raw.len())
            } else {
                field_with_end(raw, at, kind)
            };
            push_field(kind, data);
            at = next;
        }
    } else {
        while at < raw.len() {
            let kind = raw[at];
            at += 1;
            let (data, next) = field_with_end(raw, at, kind);
            push_field(kind, data);
            at = next;
        }
    }
    out
}

// a field that is not the last: lowercase types end at NUL, uppercase
// types start with a u32 BE size
fn field_with_end(raw: &[u8], at: usize, kind: u8) -> (&[u8], usize) {
    if kind.is_ascii_uppercase() {
        let Some(b) = raw.get(at..at + 4) else {
            return (&[], raw.len());
        };
        let len = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
        let start = at + 4;
        let end = start.saturating_add(len).min(raw.len());
        (&raw[start..end], end)
    } else {
        match raw[at..].iter().position(|&b| b == 0) {
            Some(i) => (&raw[at..at + i], at + i + 1),
            None => (&raw[at..], raw.len()),
        }
    }
}

fn plain_text(data: &[u8]) -> String {
    tidy_lines(&String::from_utf8_lossy(data))
}

/// Strips HTML, XDXF and Pango tags, keeps line breaks, decodes entities.
pub fn markup_to_text(data: &[u8]) -> String {
    let src = String::from_utf8_lossy(data);
    let mut out = String::with_capacity(src.len());
    let mut rest = src.as_ref();
    while let Some(lt) = rest.find('<') {
        out.push_str(&decode_entities(&rest[..lt]));
        let after = &rest[lt + 1..];
        let Some(gt) = after.find('>') else {
            rest = "";
            break;
        };
        let tag = after[..gt].trim();
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        match (name.as_str(), closing) {
            ("br", _) | ("p", true) | ("div", true) | ("tr", true) | ("blockquote", true) => {
                out.push('\n')
            }
            ("li", false) => out.push_str("\n• "),
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ol" | "ul" | "def", _) => out.push('\n'),
            ("td", true) => out.push(' '),
            // xdxf headword line
            ("k", true) => out.push('\n'),
            _ => {}
        }
        // drop style and script bodies
        if !closing && (name == "style" || name == "script") {
            let close = if name == "style" {
                "</style>"
            } else {
                "</script>"
            };
            let tail = &after[gt + 1..];
            rest = match find_ascii_ci(tail, close) {
                Some(i) => &tail[i + close.len()..],
                None => "",
            };
            continue;
        }
        rest = &after[gt + 1..];
    }
    out.push_str(&decode_entities(rest));
    tidy_lines(&out)
}

fn find_ascii_ci(hay: &str, needle: &str) -> Option<usize> {
    let h = hay.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return None;
    }
    (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let semi = after.find(';').filter(|&i| i <= 10);
        let decoded = semi.and_then(|i| {
            let name = &after[..i];
            let ch = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                "mdash" => Some('—'),
                "ndash" => Some('–'),
                "hellip" => Some('…'),
                _ => {
                    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                        u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                    } else if let Some(dec) = name.strip_prefix('#') {
                        dec.parse::<u32>().ok().and_then(char::from_u32)
                    } else {
                        None
                    }
                }
            };
            ch.map(|c| (c, i))
        });
        match decoded {
            Some((c, i)) => {
                out.push(c);
                rest = &after[i + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// collapse spaces inside lines, trim lines, at most one blank line in a row
fn tidy_lines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank_run = 0usize;
    for line in s.split('\n') {
        let mut tidy = String::new();
        for word in line.split(|c: char| c.is_whitespace()) {
            if word.is_empty() {
                continue;
            }
            if !tidy.is_empty() {
                tidy.push(' ');
            }
            tidy.push_str(word);
        }
        if tidy.is_empty() {
            blank_run += 1;
            if blank_run == 1 && !out.is_empty() {
                out.push('\n');
            }
            continue;
        }
        blank_run = 0;
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&tidy);
    }
    while out.ends_with('\n') {
        out.pop();
    }
    out
}

/// Breaks text into lines no wider than `max_width`, as measured by
/// `width`. A blank line in the text stays a blank line.
pub fn wrap_text<W>(text: &str, max_width: u32, mut width: W) -> Vec<String>
where
    W: FnMut(&str) -> u32,
{
    let mut lines = Vec::new();
    for para in text.split('\n') {
        if para.trim().is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in para.split(' ').filter(|w| !w.is_empty()) {
            let candidate_width = if line.is_empty() {
                width(word)
            } else {
                width(&line) + width(" ") + width(word)
            };
            if candidate_width <= max_width {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(word);
                continue;
            }
            if !line.is_empty() {
                lines.push(core::mem::take(&mut line));
            }
            // a word wider than the line is cut by characters
            if width(word) > max_width {
                let mut piece = String::new();
                for c in word.chars() {
                    let mut next = piece.clone();
                    next.push(c);
                    if width(&next) > max_width && !piece.is_empty() {
                        lines.push(core::mem::take(&mut piece));
                        piece.push(c);
                    } else {
                        piece = next;
                    }
                }
                line = piece;
            } else {
                line.push_str(word);
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}

/// Picks the dictionary's files from a folder listing of long names:
/// `(ifo, idx, dict, dict_is_dz)`, each the index in `names`.
pub fn pick_dictionary_files(names: &[&str]) -> Option<(Option<usize>, usize, usize, bool)> {
    let ends = |name: &str, ext: &str| {
        name.len() > ext.len()
            && name.as_bytes()[name.len() - ext.len()..].eq_ignore_ascii_case(ext.as_bytes())
    };
    let ifo = names.iter().position(|n| ends(n, ".ifo"));
    let idx = names.iter().position(|n| ends(n, ".idx"))?;
    if let Some(dict) = names.iter().position(|n| ends(n, ".dict")) {
        return Some((ifo, idx, dict, false));
    }
    let dz = names.iter().position(|n| ends(n, ".dict.dz"))?;
    Some((ifo, idx, dz, true))
}
