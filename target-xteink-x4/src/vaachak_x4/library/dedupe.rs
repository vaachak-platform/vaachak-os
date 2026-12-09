// Duplicate-book detection shared by every way a book reaches the card.
//
// Two copies are the same book when
//   * both carry an identifier (ISBN, UUID, catalog URN) and the
//     identifiers match once case, prefixes and punctuation are ignored, or
//   * their title and author match once case, punctuation, a leading
//     article ("The", "A", "An") and author word order are ignored.
//
// Wi-Fi Transfer, which only sees files, treats an upload as a copy when a
// file in the target folder has the same name and size, or the same size
// and the same bytes.

use alloc::string::String;
use alloc::vec::Vec;

/// What the library knows about one book, reduced to comparable keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookKey {
    pub identifier: Option<String>,
    pub title: String,
}

impl BookKey {
    pub fn new(identifier: Option<&str>, title: &str, author: &str) -> Self {
        Self {
            identifier: identifier.and_then(normalize_identifier),
            title: title_key(title, author),
        }
    }

    /// True when `other` is another copy of this book.
    pub fn matches(&self, other: &BookKey) -> bool {
        if let (Some(a), Some(b)) = (&self.identifier, &other.identifier)
            && a == b
        {
            return true;
        }
        !self.title.is_empty() && self.title == other.title
    }
}

/// Index of the first book in `library` that `candidate` duplicates.
pub fn find_duplicate<'a, I>(candidate: &BookKey, library: I) -> Option<usize>
where
    I: IntoIterator<Item = &'a BookKey>,
{
    library.into_iter().position(|book| candidate.matches(book))
}

/// "urn:ISBN:978-0-14-143951-8" and "9780141439518" give the same key.
pub fn normalize_identifier(raw: &str) -> Option<String> {
    let mut rest = raw.trim();
    loop {
        let lower_prefix =
            |p: &str| rest.len() >= p.len() && rest[..p.len()].eq_ignore_ascii_case(p);
        if lower_prefix("urn:") {
            rest = &rest[4..];
        } else if lower_prefix("isbn:") {
            rest = &rest[5..];
        } else if lower_prefix("uuid:") {
            rest = &rest[5..];
        } else {
            break;
        }
    }
    let key: String = rest
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect();
    if key.len() < 4 { None } else { Some(key) }
}

/// Title and author reduced to a comparison key. Author words are sorted so
/// "Doyle, Arthur Conan" and "Arthur Conan Doyle" agree. Works for any
/// script: only letters and digits are kept.
pub fn title_key(title: &str, author: &str) -> String {
    let title = title.split([':', ';']).next().unwrap_or(title);
    let mut title_words = words(title);
    if title_words.len() > 1 && matches!(title_words[0].as_str(), "the" | "a" | "an") {
        title_words.remove(0);
    }
    if title_words.is_empty() {
        return String::new();
    }
    let mut author_words = words(author);
    author_words.sort();

    let mut key = title_words.join(" ");
    key.push('|');
    key.push_str(&author_words.join(" "));
    key
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().flat_map(|c| c.to_lowercase()).collect())
        .collect()
}

/// Wi-Fi Transfer: a file with the same name (any case) and size is a copy.
pub fn same_file_name_and_size(a_name: &str, a_size: u32, b_name: &str, b_size: u32) -> bool {
    a_size == b_size && a_name.eq_ignore_ascii_case(b_name)
}
