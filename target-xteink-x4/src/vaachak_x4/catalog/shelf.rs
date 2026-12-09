// Where catalog downloads go on the card and how they are remembered.
//
// Books are saved in the card's root, where the library lists them, under an
// 8.3 name made from the title ("PRIDEAND.EPU"). The real title goes into
// TITLES.BIN like any other book. Each download is also recorded in
// /VAACHAK/CATALOG.TSV (identifier, title, author, file) so the catalog can
// show "On card" next to books that are already there.

use alloc::string::String;
use alloc::vec::Vec;

use super::super::library::dedupe::{BookKey, title_key};

pub const LEDGER_FILE: &str = "CATALOG.TSV";
/// TITLES.BIN keeps at most this many bytes of a title.
pub const TITLE_BYTES: usize = 64;

/// One book the catalogs already put on the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShelfBook {
    pub key: BookKey,
    pub file: String,
}

pub fn ledger_line(id: &str, title: &str, author: &str, file: &str) -> String {
    let clean = |s: &str| -> String {
        s.chars()
            .map(|c| {
                if c == '\t' || c == '\n' || c == '\r' {
                    ' '
                } else {
                    c
                }
            })
            .collect()
    };
    let mut line = String::new();
    line.push_str(&clean(id));
    line.push('\t');
    line.push_str(&clean(title));
    line.push('\t');
    line.push_str(&clean(author));
    line.push('\t');
    line.push_str(&clean(file));
    line.push('\n');
    line
}

pub fn parse_ledger(text: &str) -> Vec<ShelfBook> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut cols = line.split('\t');
        let (Some(id), Some(title), Some(author), Some(file)) =
            (cols.next(), cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        let file = file.trim();
        if file.is_empty() {
            continue;
        }
        let id = id.trim();
        out.push(ShelfBook {
            key: BookKey::new(if id.is_empty() { None } else { Some(id) }, title, author),
            file: String::from(file),
        });
    }
    out
}

/// Titles from TITLES.BIN ("FILE\tTitle" per line) as (file, title).
pub fn parse_titles(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let (file, title) = line.split_once('\t')?;
            let (file, title) = (file.trim(), title.trim());
            if file.is_empty() || title.is_empty() {
                None
            } else {
                Some((String::from(file), String::from(title)))
            }
        })
        .collect()
}

/// TITLES.BIN has no authors, so a title alone counts only when it is
/// distinctive: two or more words after the article is dropped.
pub fn same_title_only(catalog_title: &str, card_title: &str) -> bool {
    let a = title_key(catalog_title, "");
    let b = title_key(card_title, "");
    !a.is_empty() && a == b && a.trim_end_matches('|').contains(' ')
}

/// Cuts `title` to at most `max` bytes on a character boundary.
pub fn clip_title(title: &str, max: usize) -> &str {
    if title.len() <= max {
        return title;
    }
    let mut end = max;
    while end > 0 && !title.is_char_boundary(end) {
        end -= 1;
    }
    title[..end].trim_end()
}

/// 8.3 name for a download: up to eight letters and digits from the title,
/// upper case, with a number at the end when the name is taken.
/// `ext` is "EPUB" or "TXT"; 8.3 keeps three letters ("EPU").
pub fn short_name(title: &str, ext: &str, taken: &dyn Fn(&str) -> bool) -> Option<String> {
    let mut stem: String = title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .take(8)
        .collect();
    if stem.is_empty() {
        stem.push_str("BOOK");
    }
    let ext: String = ext.chars().take(3).collect();
    let candidate = |stem: &str| -> String {
        let mut s = String::from(stem);
        s.push('.');
        s.push_str(&ext);
        s
    };
    let first = candidate(&stem);
    if !taken(&first) {
        return Some(first);
    }
    for n in 1..1000u32 {
        let digits = alloc::format!("{}", n);
        let keep = 8 - digits.len();
        let mut s: String = stem.chars().take(keep).collect();
        s.push_str(&digits);
        let name = candidate(&s);
        if !taken(&name) {
            return Some(name);
        }
    }
    None
}
