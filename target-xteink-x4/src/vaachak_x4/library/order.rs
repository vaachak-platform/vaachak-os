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
