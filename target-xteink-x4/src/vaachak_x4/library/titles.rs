// Book titles for the UI.

use alloc::string::{String, ToString};

/// A title fit for the UI. Real titles pass through unchanged. A bare file
/// name loses its folder and book extension, underscores become spaces, and
/// an all-capitals 8.3 name is set in title case: "/BOOKS/POIROTIN.TXT"
/// becomes "Poirotin".
pub fn friendly_title(raw: &str) -> String {
    let raw = raw.trim();
    let base = raw.rsplit('/').next().unwrap_or(raw);
    let stem = match base.rsplit_once('.') {
        Some((stem, ext))
            if !stem.is_empty()
                && ["txt", "epub", "epu", "md"]
                    .iter()
                    .any(|e| ext.eq_ignore_ascii_case(e)) =>
        {
            stem
        }
        _ => base,
    };
    let all_caps = stem.chars().any(|c| c.is_ascii_uppercase())
        && !stem.chars().any(|c| c.is_ascii_lowercase());
    let mut out = String::with_capacity(stem.len());
    let mut word_start = true;
    for ch in stem.chars() {
        let ch = if ch == '_' { ' ' } else { ch };
        if all_caps && ch.is_ascii_alphabetic() && !word_start {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
        word_start = ch == ' ' || ch == '-';
    }
    if out.trim().is_empty() {
        raw.to_string()
    } else {
        out
    }
}

/// The book type shown beside a title in every list: "EPUB", "TXT", or
/// "File" for anything the reader can't open. Folders are labelled by the
/// caller, which knows whether an entry is a directory.
pub fn book_type_label(path: &str) -> &'static str {
    let base = path.trim().rsplit('/').next().unwrap_or("");
    match base.rsplit_once('.').map(|(_, ext)| ext) {
        Some(ext) if ext.eq_ignore_ascii_case("epub") || ext.eq_ignore_ascii_case("epu") => "EPUB",
        Some(ext) if ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("md") => "TXT",
        _ => "File",
    }
}

/// Picks the title to show for a book, so Home, Recent, Books, Files and
/// Bookmarks all agree: the title read from the book itself (`scanned`)
/// wins, then a title saved with the reading state, then the file name
/// made readable.
pub fn choose_title(source_path: &str, scanned: Option<&str>, stored: &str) -> String {
    let base = source_path.trim().rsplit('/').next().unwrap_or("");
    if let Some(t) = scanned.map(str::trim).filter(|t| !t.is_empty()) {
        return friendly_title(t);
    }
    let stored = stored.trim();
    let stored_is_name = stored.is_empty()
        || stored.eq_ignore_ascii_case(base)
        || stored.eq_ignore_ascii_case(source_path.trim());
    if !stored_is_name {
        return friendly_title(stored);
    }
    friendly_title(if base.is_empty() { source_path } else { base })
}
