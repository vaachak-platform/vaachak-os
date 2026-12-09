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
