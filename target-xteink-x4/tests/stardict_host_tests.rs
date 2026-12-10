//! Host tests for the StarDict reader: .ifo parsing, idx order and lookup
//! through the quick index, plain .dict and dictzip .dict.dz reads, and
//! definition text cleanup.

#![allow(dead_code)]

extern crate alloc;

mod lua {
    pub mod stardict {
        include!("../src/vaachak_x4/lua/stardict.rs");
    }
}

use core::cmp::Ordering;
use lua::stardict::*;
use miniz_oxide::deflate::core::{
    CompressorOxide, TDEFLFlush, TDEFLStatus, compress, create_comp_flags_from_zip_params,
};

struct Dict {
    ifo: String,
    idx: Vec<u8>,
    dict: Vec<u8>,
    words: Vec<String>,
}

fn definition_for(word: &str) -> String {
    // long enough that entries cross dictzip chunks
    format!(
        "<b>{word}</b><br>Meaning of {word} &amp; more. {}",
        "filler ".repeat(word.len() * 7)
    )
}

fn make_dict(count: usize) -> Dict {
    let mut words: Vec<String> = (0..count)
        .map(|i| {
            let a = (b'a' + (i % 26) as u8) as char;
            let b = (b'a' + ((i / 26) % 26) as u8) as char;
            let c = (b'a' + ((i / 676) % 26) as u8) as char;
            if i % 5 == 0 {
                format!("{}{}{}", a.to_ascii_uppercase(), b, c)
            } else {
                format!("{a}{b}{c}word")
            }
        })
        .collect();
    words.push("apple".into());
    words.push("Apple".into());
    words.sort_by(|a, b| stardict_cmp(a.as_bytes(), b.as_bytes()));
    words.dedup();

    let mut idx = Vec::new();
    let mut dict = Vec::new();
    for w in &words {
        let def = definition_for(w);
        idx.extend_from_slice(w.as_bytes());
        idx.push(0);
        idx.extend_from_slice(&(dict.len() as u32).to_be_bytes());
        idx.extend_from_slice(&(def.len() as u32).to_be_bytes());
        dict.extend_from_slice(def.as_bytes());
    }
    let ifo = format!(
        "StarDict's dict ifo file\nversion=2.4.2\nbookname=Test Dictionary\nwordcount={}\nidxfilesize={}\nsametypesequence=h\n",
        words.len(),
        idx.len()
    );
    Dict {
        ifo,
        idx,
        dict,
        words,
    }
}

/// A dictzip file: gzip with an "RA" chunk table, each chunk deflated and
/// ended with a full flush, the way `dictzip` writes it.
fn dictzip(data: &[u8], chunk_len: usize, with_name: bool) -> Vec<u8> {
    let flags = create_comp_flags_from_zip_params(6, -15, 0);
    let mut comp = Box::new(CompressorOxide::new(flags));
    let mut body = Vec::new();
    let mut sizes = Vec::new();
    let chunks: Vec<&[u8]> = data.chunks(chunk_len).collect();
    for (i, chunk) in chunks.iter().enumerate() {
        let flush = if i + 1 == chunks.len() {
            TDEFLFlush::Finish
        } else {
            TDEFLFlush::Full
        };
        let mut out = vec![0u8; chunk_len * 2 + 1024];
        let (status, consumed, produced) = compress(&mut comp, chunk, &mut out, flush);
        assert!(matches!(status, TDEFLStatus::Okay | TDEFLStatus::Done));
        assert_eq!(consumed, chunk.len());
        sizes.push(produced as u16);
        body.extend_from_slice(&out[..produced]);
    }
    let mut ra = Vec::new();
    ra.extend_from_slice(&1u16.to_le_bytes());
    ra.extend_from_slice(&(chunk_len as u16).to_le_bytes());
    ra.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    for s in &sizes {
        ra.extend_from_slice(&s.to_le_bytes());
    }
    let mut extra = vec![b'R', b'A'];
    extra.extend_from_slice(&(ra.len() as u16).to_le_bytes());
    extra.extend_from_slice(&ra);

    let flg = 0x04 | if with_name { 0x08 } else { 0 };
    let mut out = vec![0x1f, 0x8b, 8, flg, 0, 0, 0, 0, 2, 3];
    out.extend_from_slice(&(extra.len() as u16).to_le_bytes());
    out.extend_from_slice(&extra);
    if with_name {
        out.extend_from_slice(b"test.dict\0");
    }
    out.extend_from_slice(&body);
    out.extend_from_slice(&[0u8; 8]); // crc and size are not checked
    out
}

/// A reader over bytes that returns at most `max` bytes a call, to test
/// short reads.
fn reader(bytes: &[u8], max: usize) -> impl FnMut(u32, &mut [u8]) -> ReadResult + '_ {
    move |offset, buf| {
        let start = (offset as usize).min(bytes.len());
        let n = buf.len().min(bytes.len() - start).min(max);
        buf[..n].copy_from_slice(&bytes[start..start + n]);
        Ok(n)
    }
}

#[test]
fn ifo_fields() {
    let d = make_dict(10);
    let info = parse_ifo(&d.ifo).unwrap();
    assert_eq!(info.bookname, "Test Dictionary");
    assert_eq!(info.wordcount as usize, d.words.len());
    assert_eq!(info.idx_file_size as usize, d.idx.len());
    assert_eq!(info.same_type_sequence, "h");
    assert!(!info.offset_bits_64);
    assert!(parse_ifo("hello\nbookname=x").is_err());
    let crlf =
        parse_ifo("\u{feff}StarDict's dict ifo file\r\nbookname=A B\r\nidxoffsetbits=64\r\n")
            .unwrap();
    assert_eq!(crlf.bookname, "A B");
    assert!(crlf.offset_bits_64);
}

#[test]
fn stardict_order() {
    assert_eq!(stardict_cmp(b"Apple", b"apple"), Ordering::Less);
    assert_eq!(ascii_casecmp(b"APPLE", b"apple"), Ordering::Equal);
    assert_eq!(ascii_casecmp(b"app", b"apple"), Ordering::Less);
    assert_eq!(ascii_casecmp(b"Zebra", b"apple"), Ordering::Greater);
    // '_' (0x5f) sorts after letters once they are lowercased
    assert_eq!(ascii_casecmp(b"a_", b"AZ"), Ordering::Less);
}

#[test]
fn quick_index_round_trip_and_chunking() {
    let d = make_dict(3000);
    let info = parse_ifo(&d.ifo).unwrap();
    let whole = build_quick_index(
        &mut reader(&d.idx, usize::MAX),
        info.idx_file_size,
        info.wordcount,
    )
    .unwrap();
    // pushed in odd sizes, the result is the same
    let mut b = QuickIndexBuilder::new(info.idx_file_size, info.wordcount);
    for piece in d.idx.chunks(37) {
        b.push(piece).unwrap();
    }
    let pieces = b.finish().unwrap();
    assert_eq!(whole, pieces);
    assert_eq!(whole.entries as usize, d.words.len());
    assert!(whole.offsets.len() as u32 <= QUICK_INDEX_MAX_BLOCKS + 1);

    let bytes = whole.to_bytes();
    assert_eq!(
        QuickIndex::from_bytes(&bytes, info.idx_file_size),
        Some(whole.clone())
    );
    assert_eq!(QuickIndex::from_bytes(&bytes, info.idx_file_size + 1), None);
    assert_eq!(
        QuickIndex::from_bytes(&bytes[..bytes.len() - 1], info.idx_file_size),
        None
    );
}

#[test]
fn quick_index_rejects_cut_idx() {
    let d = make_dict(50);
    let mut b = QuickIndexBuilder::new(d.idx.len() as u32, 50);
    b.push(&d.idx[..d.idx.len() - 3]).unwrap();
    assert!(b.finish().is_err());
}

#[test]
fn lookup_finds_every_word_and_nearest() {
    let d = make_dict(5000);
    let info = parse_ifo(&d.ifo).unwrap();
    let qi = build_quick_index(
        &mut reader(&d.idx, usize::MAX),
        info.idx_file_size,
        info.wordcount,
    )
    .unwrap();
    let mut read = reader(&d.idx, 1000);
    for (i, w) in d.words.iter().enumerate() {
        let hit = lookup(&qi, &mut read, w).unwrap().unwrap();
        assert!(hit.exact, "{w}");
        // the first of the case-insensitive equals
        let first = d
            .words
            .iter()
            .position(|x| ascii_casecmp(x.as_bytes(), w.as_bytes()) == Ordering::Equal)
            .unwrap();
        assert_eq!(hit.entry.word, d.words[first], "{w} at {i}");
    }
    // case does not matter
    let hit = lookup(&qi, &mut read, "APPLE").unwrap().unwrap();
    assert!(hit.exact);
    assert_eq!(hit.entry.word, "Apple");
    let next = entry_at(qi.idx_size, &mut read, hit.next_idx_offset)
        .unwrap()
        .unwrap();
    assert_eq!(next.entry.word, "apple");
    // a prefix finds the nearest word after it
    let hit = lookup(&qi, &mut read, "APP").unwrap().unwrap();
    assert!(!hit.exact);
    assert_eq!(hit.entry.word, "Apple");
    // before everything and after everything
    let hit = lookup(&qi, &mut read, "").unwrap().unwrap();
    assert_eq!(hit.entry.word, d.words[0]);
    assert!(lookup(&qi, &mut read, "zzzzzzz").unwrap().is_none());
}

#[test]
fn plain_and_dictzip_reads_match() {
    let d = make_dict(800);
    let info = parse_ifo(&d.ifo).unwrap();
    let qi = build_quick_index(
        &mut reader(&d.idx, usize::MAX),
        info.idx_file_size,
        info.wordcount,
    )
    .unwrap();
    for with_name in [false, true] {
        let dz_bytes = dictzip(&d.dict, 4096, with_name);
        let dz = parse_dictzip_header(&mut reader(&dz_bytes, 50)).unwrap();
        assert_eq!(dz.chunk_len, 4096);
        assert_eq!(dz.chunk_offsets.len(), d.dict.len().div_ceil(4096) + 1);
        let mut read_idx = reader(&d.idx, usize::MAX);
        for w in d.words.iter().step_by(7) {
            let hit = lookup(&qi, &mut read_idx, w).unwrap().unwrap();
            let mut plain = Vec::new();
            read_plain_range(
                &mut reader(&d.dict, 300),
                hit.entry.offset,
                hit.entry.size,
                &mut plain,
            )
            .unwrap();
            let mut packed = Vec::new();
            read_dictzip_range(
                &dz,
                &mut reader(&dz_bytes, 700),
                hit.entry.offset,
                hit.entry.size,
                &mut packed,
            )
            .unwrap();
            assert_eq!(plain, definition_for(&hit.entry.word).into_bytes());
            assert_eq!(packed, plain, "{w}");
        }
    }
}

#[test]
fn dictzip_entry_spanning_many_chunks() {
    let data: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();
    let dz_bytes = dictzip(&data, 1000, false);
    let dz = parse_dictzip_header(&mut reader(&dz_bytes, usize::MAX)).unwrap();
    let mut out = Vec::new();
    read_dictzip_range(&dz, &mut reader(&dz_bytes, 4096), 1500, 70_000, &mut out).unwrap();
    assert_eq!(out, &data[1500..71_500]);
    // the last bytes of the file
    read_dictzip_range(&dz, &mut reader(&dz_bytes, 4096), 199_990, 10, &mut out).unwrap();
    assert_eq!(out, &data[199_990..]);
    assert!(read_dictzip_range(&dz, &mut reader(&dz_bytes, 4096), 199_990, 20, &mut out).is_err());
}

#[test]
fn dictzip_needs_chunk_table() {
    let plain_gzip = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3, 0, 0];
    assert!(parse_dictzip_header(&mut reader(&plain_gzip, 64)).is_err());
}

#[test]
fn definition_text_by_type() {
    // sametypesequence with html
    let t = definition_text(
        b"<p>First &amp; <i>second</i></p><p>Third&nbsp;line<br/>fourth &#233;</p>",
        "h",
    );
    assert_eq!(t, "First & second\nThird line\nfourth é");
    // style bodies are dropped
    let t = definition_text(b"<style>.a{color:red}</style>word <b>bold</b>", "h");
    assert_eq!(t, "word bold");
    // two fields: phonetic then meaning
    let t = definition_text(b"ha-loh\0a greeting", "tm");
    assert_eq!(t, "/ha-loh/\na greeting");
    // no sametypesequence: each field has its type
    let mut raw = Vec::new();
    raw.extend_from_slice(b"mplain  text\0");
    raw.push(b'W');
    raw.extend_from_slice(&3u32.to_be_bytes());
    raw.extend_from_slice(&[1, 2, 3]);
    raw.extend_from_slice(b"x<k>word</k><dtrn>meaning</dtrn>\0");
    let t = definition_text(&raw, "");
    assert_eq!(t, "plain text\nword\nmeaning");
    // pango markup
    assert_eq!(
        definition_text(b"<span foreground=\"red\">red</span> word", "g"),
        "red word"
    );
    // a stray & stays
    assert_eq!(
        definition_text(b"A & B &unknown; C", "m"),
        "A & B &unknown; C"
    );
    // lists
    assert_eq!(
        definition_text(b"<ul><li>one</li><li>two</li></ul>", "h"),
        "• one\n• two"
    );
}

#[test]
fn wrap_by_width() {
    let w = |s: &str| s.chars().count() as u32;
    let lines = wrap_text("the quick brown fox jumps\n\nover", 10, w);
    assert_eq!(lines, vec!["the quick", "brown fox", "jumps", "", "over"]);
    let lines = wrap_text("abcdefghijklmnop", 6, w);
    assert_eq!(lines, vec!["abcdef", "ghijkl", "mnop"]);
}

#[test]
fn picks_dictionary_files() {
    let names = [
        "readme.txt",
        "WordNet.IFO",
        "wordnet.idx",
        "wordnet.dict.dz",
    ];
    assert_eq!(pick_dictionary_files(&names), Some((Some(1), 2, 3, true)));
    let names = ["a.idx", "a.dict", "a.dict.dz"];
    assert_eq!(pick_dictionary_files(&names), Some((None, 0, 1, false)));
    assert_eq!(pick_dictionary_files(&["a.ifo", "a.dict"]), None);
}
