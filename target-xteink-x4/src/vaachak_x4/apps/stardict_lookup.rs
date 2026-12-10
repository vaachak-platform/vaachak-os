//! StarDict dictionaries for the Dictionary app: finds them under
//! `/dictionaries/` (or `/.dictionaries/`) on the SD card and looks words up
//! through `lua::stardict`.
//!
//! FAT keeps long names beside 8.3 aliases and the SD layer opens files by
//! their 8.3 names, so the folder is listed with long names to find the
//! `.ifo`, `.idx`, `.dict` and `.dict.dz` files, then each is opened by its
//! alias.

use alloc::string::String;
use alloc::vec::Vec;

use crate::vaachak_x4::lua::stardict::{
    self, DictZip, IfoInfo, QuickIndex, STARDICT_MAX_DEFINITION_BYTES, STARDICT_MAX_DICTIONARIES,
    STARDICT_MAX_IFO_BYTES, STARDICT_QUICK_INDEX_FILE, STARDICT_ROOT_DIRS,
};
use crate::vaachak_x4::x4_apps::fonts::bitmap::BitmapFont;
use crate::vaachak_x4::x4_kernel::kernel::KernelHandle;

/// StarDict reading is built for the X4. The reTerminal Sticky build is at
/// the edge of its 4 MB flash code window, so there the Dictionary app
/// keeps to the Vaachak pack and this code is left out of the image.
pub const STARDICT_ENABLED: bool = cfg!(not(feature = "board-sticky"));

const MAX_ROOT_ENTRIES: usize = 128;
const MAX_FOLDER_ENTRIES: usize = 32;
/// Largest saved quick index read back (1025 blocks of 53 bytes fit).
const MAX_QUICK_INDEX_FILE: u32 = 64 * 1024;

#[derive(Clone, Debug)]
pub struct StarDictBook {
    pub name: String,
    /// 8.3 path of the dictionary's folder, such as `DICTIO~1/WORDNE~1`.
    pub path: String,
    pub idx: String,
    pub dict: String,
    pub dict_is_dz: bool,
    pub same_type_sequence: String,
    pub idx_size: u32,
    pub wordcount: u32,
}

#[derive(Clone, Debug, Default)]
pub struct StarDictView {
    pub word: String,
    pub exact: bool,
    pub lines: Vec<String>,
    pub page: usize,
    next_idx_offset: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StarDictAction {
    #[default]
    Lookup,
    NextWord,
}

#[derive(Default)]
pub struct StarDictSession {
    scanned: bool,
    books: Vec<StarDictBook>,
    active: usize,
    quick: Option<(usize, QuickIndex)>,
    dz: Option<(usize, DictZip)>,
    pub view: Option<StarDictView>,
    pub status: String,
    pub pending: StarDictAction,
}

impl StarDictSession {
    /// Forgets what was found, so the card is searched again next time.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn active(&self) -> bool {
        STARDICT_ENABLED && !self.books.is_empty()
    }

    pub fn book_name(&self) -> &str {
        self.books
            .get(self.active)
            .map(|b| b.name.as_str())
            .unwrap_or("")
    }

    pub fn book_count(&self) -> usize {
        self.books.len()
    }

    pub fn book_number(&self) -> usize {
        self.active + 1
    }

    pub fn next_book(&mut self) {
        if self.books.len() > 1 {
            self.active = (self.active + 1) % self.books.len();
            self.quick = None;
            self.dz = None;
        }
        self.pending = StarDictAction::Lookup;
    }

    /// Turns to the definition's next page. Returns false on the last page.
    pub fn next_page(&mut self, lines_per_page: usize) -> bool {
        let Some(view) = self.view.as_mut() else {
            return false;
        };
        let pages = view.lines.len().div_ceil(lines_per_page.max(1));
        if view.page + 1 < pages {
            view.page += 1;
            true
        } else {
            false
        }
    }

    pub fn page_count(&self, lines_per_page: usize) -> usize {
        self.view
            .as_ref()
            .map(|v| v.lines.len().div_ceil(lines_per_page.max(1)).max(1))
            .unwrap_or(0)
    }

    /// Looks for dictionaries once per opening of the app.
    pub fn scan(&mut self, k: &mut KernelHandle<'_>) {
        if self.scanned || !STARDICT_ENABLED {
            return;
        }
        self.scanned = true;
        let root = match k.list_dir_long_names("", MAX_ROOT_ENTRIES) {
            Ok(list) => list,
            Err(_) => return,
        };
        let mut folders: Vec<String> = Vec::new();
        for want in STARDICT_ROOT_DIRS {
            if let Some(e) = root
                .iter()
                .find(|e| e.is_dir && e.long.eq_ignore_ascii_case(want))
            {
                folders.push(e.short.clone());
            }
        }
        for folder in folders {
            let Ok(subdirs) = k.list_dir_long_names(folder.as_str(), MAX_FOLDER_ENTRIES) else {
                continue;
            };
            for sub in subdirs.iter().filter(|e| e.is_dir) {
                if self.books.len() >= STARDICT_MAX_DICTIONARIES {
                    break;
                }
                let mut path = folder.clone();
                path.push('/');
                path.push_str(&sub.short);
                if let Some(book) = read_book(k, path, &sub.long) {
                    self.books.push(book);
                }
            }
        }
        self.books.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    }

    /// Runs the pending lookup for `query`, then lays the definition out in
    /// lines no wider than `width` pixels of `font`.
    pub fn run(&mut self, k: &mut KernelHandle<'_>, query: &str, font: &BitmapFont, width: u32) {
        let action = core::mem::take(&mut self.pending);
        if self.books.is_empty() {
            return;
        }
        if action == StarDictAction::Lookup && query.is_empty() {
            self.view = None;
            self.status = String::from("Type a word, then it shows here");
            return;
        }
        if let Err(e) = self.ensure_quick_index(k) {
            self.view = None;
            self.status = String::from(e);
            return;
        }
        let book = self.books[self.active].clone();
        let Some((_, quick)) = self.quick.as_ref() else {
            return;
        };
        let path = book.path.as_str();
        let idx = book.idx.as_str();
        let mut read_idx = |offset: u32, buf: &mut [u8]| {
            k.read_path_chunk(path, idx, offset, buf)
                .map_err(|_| "Could not read the .idx file")
        };
        let found = match action {
            StarDictAction::Lookup => stardict::lookup(quick, &mut read_idx, query),
            StarDictAction::NextWord => match self.view.as_ref() {
                Some(view) => {
                    stardict::entry_at(book.idx_size, &mut read_idx, view.next_idx_offset)
                }
                None => stardict::lookup(quick, &mut read_idx, query),
            },
        };
        let hit = match found {
            Ok(Some(hit)) => hit,
            Ok(None) => {
                self.view = None;
                self.status = String::from(if action == StarDictAction::NextWord {
                    "That was the last word"
                } else {
                    "No word at or after that"
                });
                return;
            }
            Err(e) => {
                self.view = None;
                self.status = String::from(e);
                return;
            }
        };

        let size = hit.entry.size.min(STARDICT_MAX_DEFINITION_BYTES as u32);
        let mut raw = Vec::new();
        let dict = book.dict.as_str();
        let read_result = if book.dict_is_dz {
            if self.dz.as_ref().map(|(i, _)| *i) != Some(self.active) {
                let mut read_dict = |offset: u32, buf: &mut [u8]| {
                    k.read_path_chunk(path, dict, offset, buf)
                        .map_err(|_| "Could not read the .dict.dz file")
                };
                match stardict::parse_dictzip_header(&mut read_dict) {
                    Ok(dz) => self.dz = Some((self.active, dz)),
                    Err(e) => {
                        self.view = None;
                        self.status = String::from(e);
                        return;
                    }
                }
            }
            let Some((_, dz)) = self.dz.as_ref() else {
                return;
            };
            let mut read_dict = |offset: u32, buf: &mut [u8]| {
                k.read_path_chunk(path, dict, offset, buf)
                    .map_err(|_| "Could not read the .dict.dz file")
            };
            stardict::read_dictzip_range(dz, &mut read_dict, hit.entry.offset, size, &mut raw)
        } else {
            let mut read_dict = |offset: u32, buf: &mut [u8]| {
                k.read_path_chunk(path, dict, offset, buf)
                    .map_err(|_| "Could not read the .dict file")
            };
            stardict::read_plain_range(&mut read_dict, hit.entry.offset, size, &mut raw)
        };
        if let Err(e) = read_result {
            self.view = None;
            self.status = String::from(e);
            return;
        }

        let text = stardict::definition_text(&raw, &book.same_type_sequence);
        let lines = stardict::wrap_text(&text, width, |s| font.measure_str(s) as u32);
        self.status = if hit.exact {
            String::new()
        } else {
            String::from("Nearest word")
        };
        self.view = Some(StarDictView {
            word: hit.entry.word,
            exact: hit.exact,
            lines,
            page: 0,
            next_idx_offset: hit.next_idx_offset,
        });
    }

    fn ensure_quick_index(&mut self, k: &mut KernelHandle<'_>) -> Result<(), &'static str> {
        if self.quick.as_ref().map(|(i, _)| *i) == Some(self.active) {
            return Ok(());
        }
        self.quick = None;
        let book = &self.books[self.active];
        let path = book.path.as_str();

        // saved next to the dictionary
        let mut head = [0u8; 32];
        if let Ok((size, _)) = k.read_path_start(path, STARDICT_QUICK_INDEX_FILE, &mut head)
            && size <= MAX_QUICK_INDEX_FILE
        {
            let mut bytes = alloc::vec![0u8; size as usize];
            let mut done = 0usize;
            while done < bytes.len() {
                match k.read_path_chunk(
                    path,
                    STARDICT_QUICK_INDEX_FILE,
                    done as u32,
                    &mut bytes[done..],
                ) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => done += n,
                }
            }
            if done == bytes.len()
                && let Some(index) = QuickIndex::from_bytes(&bytes, book.idx_size)
            {
                self.quick = Some((self.active, index));
                return Ok(());
            }
        }

        // first use: read the whole idx once and save the result
        let idx = book.idx.as_str();
        let mut read_idx = |offset: u32, buf: &mut [u8]| {
            k.read_path_chunk(path, idx, offset, buf)
                .map_err(|_| "Could not read the .idx file")
        };
        let index = stardict::build_quick_index(&mut read_idx, book.idx_size, book.wordcount)?;
        let _ = k.write_path_file(path, STARDICT_QUICK_INDEX_FILE, &index.to_bytes());
        self.quick = Some((self.active, index));
        Ok(())
    }
}

fn read_book(k: &mut KernelHandle<'_>, path: String, folder_name: &str) -> Option<StarDictBook> {
    let files = k
        .list_dir_long_names(path.as_str(), MAX_FOLDER_ENTRIES)
        .ok()?;
    let files: Vec<_> = files.into_iter().filter(|e| !e.is_dir).collect();
    let names: Vec<&str> = files.iter().map(|e| e.long.as_str()).collect();
    let (ifo, idx, dict, dict_is_dz) = stardict::pick_dictionary_files(&names)?;

    let mut info = IfoInfo::default();
    if let Some(i) = ifo {
        let mut buf = alloc::vec![0u8; STARDICT_MAX_IFO_BYTES];
        if let Ok((_, len)) = k.read_path_start(path.as_str(), &files[i].short, &mut buf)
            && let Ok(text) = core::str::from_utf8(&buf[..len])
            && let Ok(parsed) = stardict::parse_ifo(text)
        {
            info = parsed;
        }
    }
    // 64-bit offsets are for dictionaries over 4 GB; the card reads 32-bit
    if info.offset_bits_64 {
        return None;
    }
    let idx_size = files[idx].size;
    let wordcount = if info.wordcount > 0 {
        info.wordcount
    } else {
        // a guess from the size, only to pick the quick index's spacing
        idx_size / 12
    };
    let name = if info.bookname.is_empty() {
        String::from(folder_name)
    } else {
        info.bookname
    };
    Some(StarDictBook {
        name,
        path,
        idx: files[idx].short.clone(),
        dict: files[dict].short.clone(),
        dict_is_dz,
        same_type_sequence: info.same_type_sequence,
        idx_size,
        wordcount,
    })
}
