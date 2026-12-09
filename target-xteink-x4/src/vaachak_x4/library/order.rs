// Library order: the Recent list (last opened first) and the "recently
// added" key used to sort the books on the card.

use alloc::string::String;

/// Books kept on the Recent tab.
pub const RECENT_MAX: usize = 12;

/// Puts `new_line` at the top of a Recent list (one record per line) and
/// drops older lines for the same book, as `same_book` says, keeping at
/// most `max` lines.
pub fn push_recent(
    existing: &str,
    new_line: &str,
    same_book: &dyn Fn(&str) -> bool,
    max: usize,
) -> String {
    let mut out = String::with_capacity(existing.len() + new_line.len() + 1);
    out.push_str(new_line.trim());
    out.push('\n');
    let mut kept = 1usize;
    for line in existing.lines() {
        if kept >= max {
            break;
        }
        let line = line.trim();
        if line.is_empty() || same_book(line) {
            continue;
        }
        out.push_str(line);
        out.push('\n');
        kept += 1;
    }
    out
}

/// A file date and time packed so that a later moment is a larger number.
/// `year` counts from any fixed epoch; month and day may be zero-based. A
/// file written without a clock gets the earliest date and sorts last.
pub fn fat_time_key(year: u8, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> u32 {
    (u32::from(year.min(127)) << 25)
        | (u32::from(month.min(15)) << 21)
        | (u32::from(day.min(31)) << 16)
        | (u32::from(hour.min(31)) << 11)
        | (u32::from(minute.min(63)) << 5)
        | u32::from((second / 2).min(31))
}

/// Books added to the card by the X4 itself (Get books, Wi-Fi Transfer),
/// one file name per line, oldest first, in the VAACHAK folder.
pub const ADDED_FILE: &str = "ADDED.TXT";
/// The added list is cut back to about this many bytes (newest kept).
pub const ADDED_KEEP_BYTES: usize = 2048;

/// The file names in a Get books ledger (CATALOG.TSV: id, title, author,
/// file), oldest first. Seeds the added list on cards from before it.
pub fn ledger_files(tsv: &str) -> String {
    let mut out = String::new();
    for line in tsv.lines() {
        if let Some(file) = line.split('\t').nth(3) {
            let file = file.trim();
            if !file.is_empty() {
                out.push_str(file);
                out.push('\n');
            }
        }
    }
    out
}

/// The newest part of an added list that has grown past twice
/// `ADDED_KEEP_BYTES`, starting at a whole line; None while it is small.
pub fn trimmed_added(list: &str) -> Option<&str> {
    if list.len() <= ADDED_KEEP_BYTES * 2 {
        return None;
    }
    let mut cut = list.len() - ADDED_KEEP_BYTES;
    while !list.is_char_boundary(cut) {
        cut += 1;
    }
    let rest = &list[cut..];
    Some(match rest.find('\n') {
        Some(nl) => &rest[nl + 1..],
        None => "",
    })
}

/// Sort key for a book on the added list: above every dated file, later
/// lines higher. `line` counts from 0.
pub fn added_rank(line: usize) -> u32 {
    0x8000_0000 | (line as u32 + 1).min(0x7FFF_FFFF)
}

/// Sort key for a file not on the added list: its card date, kept below
/// every added-list key.
pub fn dated_rank(fat_key: u32) -> u32 {
    fat_key >> 1
}
