// The catalogs on the Get books screen, and the ones a reader adds on the
// SD card in /VAACHAK/CATALOGS.TXT (one per line: "Name | https://...").

use alloc::string::String;
use alloc::vec::Vec;

use super::opds::{Entry, Feed};

pub const USER_CATALOGS_FILE: &str = "CATALOGS.TXT";
pub const MAX_USER_CATALOGS: usize = 12;

pub const GUTENBERG_SEARCH: &str =
    "https://www.gutenberg.org/ebooks/search.opds/?query={searchTerms}";
const GUTENBERG_POPULAR: &str =
    "https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads";
const GUTENBERG_NEWEST: &str =
    "https://www.gutenberg.org/ebooks/search.opds/?sort_order=release_date";
pub const STANDARD_EBOOKS_NEW: &str = "https://standardebooks.org/feeds/atom/new-releases";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Gutenberg,
    StandardEbooks,
    /// Catalogs listed in CATALOGS.TXT.
    Mine,
}

impl Source {
    pub const fn from_index(i: u8) -> Self {
        match i {
            0 => Self::Gutenberg,
            1 => Self::StandardEbooks,
            _ => Self::Mine,
        }
    }

    pub const fn index(self) -> u8 {
        match self {
            Self::Gutenberg => 0,
            Self::StandardEbooks => 1,
            Self::Mine => 2,
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Gutenberg => "Project Gutenberg",
            Self::StandardEbooks => "Standard Ebooks",
            Self::Mine => "My catalogs",
        }
    }
}

fn nav(title: &str, href: &str) -> Entry {
    Entry::section(title, href)
}

/// First page of a source. Gutenberg and My catalogs start from a short
/// built-in menu (no download needed); Standard Ebooks opens its feed.
pub enum StartPage {
    Menu(Feed),
    Url(&'static str),
}

pub fn start_page(source: Source, user_catalogs: &[(String, String)]) -> StartPage {
    match source {
        Source::Gutenberg => StartPage::Menu(Feed {
            title: String::from("Project Gutenberg"),
            entries: alloc::vec![
                nav("Most popular", GUTENBERG_POPULAR),
                nav("Newest", GUTENBERG_NEWEST),
            ],
            search_template: Some(String::from(GUTENBERG_SEARCH)),
            ..Feed::default()
        }),
        Source::StandardEbooks => StartPage::Url(STANDARD_EBOOKS_NEW),
        Source::Mine => StartPage::Menu(Feed {
            title: String::from("My catalogs"),
            entries: user_catalogs
                .iter()
                .map(|(name, url)| nav(name, url))
                .collect(),
            ..Feed::default()
        }),
    }
}

/// Reads CATALOGS.TXT. Blank lines and lines starting with '#' are skipped.
/// "Name | URL", "Name = URL" or a bare URL are accepted; only http(s).
pub fn parse_user_catalogs(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (name, url) = match line
            .find(['|', '='])
            .filter(|&i| !line[..i].contains("://"))
        {
            Some(i) => (line[..i].trim(), line[i + 1..].trim()),
            None => ("", line),
        };
        let Some(parts) = super::url::parse(url) else {
            continue;
        };
        let name = if name.is_empty() { parts.host } else { name };
        out.push((String::from(name), String::from(url)));
        if out.len() >= MAX_USER_CATALOGS {
            break;
        }
    }
    out
}

/// Written to the card the first time My catalogs is opened without a file.
pub const USER_CATALOGS_TEMPLATE: &str = "# Catalogs for Get books > My catalogs.\n\
# One per line: Name | address of an OPDS catalog (OPDS 1 or 2).\n\
# Lines starting with # are ignored. Examples:\n\
# Calibre at home | http://192.168.1.20:8080/opds\n\
# Wolne Lektury | https://wolnelektury.pl/opds/\n";
