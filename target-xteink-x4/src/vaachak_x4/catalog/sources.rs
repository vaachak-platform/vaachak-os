// The catalogs on the Get books screen, and the ones a reader adds on the
// SD card in /VAACHAK/CATALOGS.TXT (one per line: "Name | https://...").

use alloc::string::String;
use alloc::vec::Vec;

use super::opds::{Entry, Feed};

pub const USER_CATALOGS_FILE: &str = "CATALOGS.TXT";
pub const MAX_USER_CATALOGS: usize = 12;
/// Largest CATALOGS.TXT read or accepted from the Wi-Fi Transfer page.
pub const USER_CATALOGS_MAX_BYTES: usize = 4096;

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
    Url(String),
}

/// Full Standard Ebooks catalog, for Patrons Circle members.
pub const STANDARD_EBOOKS_FULL: &str = "https://standardebooks.org/feeds/opds";
const STANDARD_EBOOKS_HOST: &str = "standardebooks.org";

/// One line of CATALOGS.TXT.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserCatalog {
    pub name: String,
    pub url: String,
    /// HTTP Basic sign-in; empty when the catalog is open.
    pub user: String,
    pub password: String,
}

impl UserCatalog {
    pub fn host(&self) -> &str {
        super::url::parse(&self.url).map(|p| p.host).unwrap_or("")
    }

    /// The Standard Ebooks patron line ("Standard Ebooks | <feed> | email").
    pub fn is_standard_ebooks(&self) -> bool {
        self.host().eq_ignore_ascii_case(STANDARD_EBOOKS_HOST)
            || self.host().eq_ignore_ascii_case("www.standardebooks.org")
    }
}

/// Standard Ebooks: the full catalog when a patron sign-in is saved,
/// otherwise the free New Releases feed.
pub fn standard_ebooks_start(user_catalogs: &[UserCatalog]) -> String {
    match user_catalogs
        .iter()
        .find(|c| c.is_standard_ebooks() && !c.user.is_empty())
    {
        Some(c) => c.url.clone(),
        None => String::from(STANDARD_EBOOKS_NEW),
    }
}

pub fn start_page(source: Source, user_catalogs: &[UserCatalog]) -> StartPage {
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
        Source::StandardEbooks => StartPage::Url(standard_ebooks_start(user_catalogs)),
        Source::Mine => StartPage::Menu(Feed {
            title: String::from("My catalogs"),
            entries: user_catalogs
                .iter()
                .filter(|c| !c.is_standard_ebooks())
                .map(|c| nav(&c.name, &c.url))
                .collect(),
            ..Feed::default()
        }),
    }
}

/// Catalogs that "My catalogs" lists (the Standard Ebooks patron line has
/// its own row on Get books).
pub fn listed_catalogs(user_catalogs: &[UserCatalog]) -> usize {
    user_catalogs
        .iter()
        .filter(|c| !c.is_standard_ebooks())
        .count()
}

/// Sign-ins by host: (host, "Basic <base64>") for every catalog with a user.
pub fn credentials(user_catalogs: &[UserCatalog]) -> Vec<(String, String)> {
    user_catalogs
        .iter()
        .filter(|c| !c.user.is_empty())
        .filter_map(|c| {
            let host = c.host();
            if host.is_empty() {
                return None;
            }
            let mut pair = String::from(c.user.as_str());
            pair.push(':');
            pair.push_str(&c.password);
            let mut value = String::from("Basic ");
            value.push_str(&super::http::base64(pair.as_bytes()));
            Some((String::from(host), value))
        })
        .collect()
}

/// Reads CATALOGS.TXT. Blank lines and lines starting with '#' are skipped.
/// A line is `Name | URL`, optionally followed by `| user | password`
/// (the password may itself contain '|'). `Name = URL` and a bare URL are
/// also accepted. Only http(s) addresses are kept.
pub fn parse_user_catalogs(text: &str) -> Vec<UserCatalog> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut cat = UserCatalog::default();
        let (name, url) = if line.contains('|') {
            let mut cols = line.splitn(4, '|');
            let name = cols.next().unwrap_or("").trim();
            let url = cols.next().unwrap_or("").trim();
            cat.user = String::from(cols.next().unwrap_or("").trim());
            // Keep the password exactly as typed apart from the outer spaces.
            cat.password = String::from(cols.next().unwrap_or("").trim());
            (name, url)
        } else {
            match line.find('=').filter(|&i| !line[..i].contains("://")) {
                Some(i) => (line[..i].trim(), line[i + 1..].trim()),
                None => ("", line),
            }
        };
        let Some(parts) = super::url::parse(url) else {
            continue;
        };
        cat.name = String::from(if name.is_empty() { parts.host } else { name });
        cat.url = String::from(url);
        out.push(cat);
        if out.len() >= MAX_USER_CATALOGS {
            break;
        }
    }
    out
}

/// Shown instead of a saved password on the Wi-Fi Transfer page.
pub const SAVED_PASSWORD: &str = "(saved)";

fn clean_field(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == '|' { '/' } else { c })
        .collect::<String>()
        .trim()
        .into()
}

/// Writes CATALOGS.TXT: the explanatory header, then one line per catalog.
pub fn format_user_catalogs(list: &[UserCatalog]) -> String {
    let mut out = String::from(USER_CATALOGS_TEMPLATE);
    for c in list {
        out.push_str(&clean_field(&c.name));
        out.push_str(" | ");
        out.push_str(&clean_field(&c.url));
        if !c.user.is_empty() || !c.password.is_empty() {
            out.push_str(" | ");
            out.push_str(&clean_field(&c.user));
            out.push_str(" | ");
            // The password is last, so '|' inside it is kept.
            out.push_str(
                c.password
                    .chars()
                    .filter(|c| !c.is_control())
                    .collect::<String>()
                    .trim(),
            );
        }
        out.push('\n');
    }
    out
}

/// The list as the Wi-Fi Transfer page sees it: saved passwords replaced.
pub fn masked(list: &[UserCatalog]) -> Vec<UserCatalog> {
    list.iter()
        .map(|c| UserCatalog {
            password: if c.password.is_empty() {
                String::new()
            } else {
                String::from(SAVED_PASSWORD)
            },
            ..c.clone()
        })
        .collect()
}

/// After an edit on the page: a password left as "(saved)" keeps the one
/// stored for the same address and user.
pub fn merge_saved_passwords(edited: &mut [UserCatalog], stored: &[UserCatalog]) {
    for c in edited.iter_mut() {
        if c.password == SAVED_PASSWORD {
            c.password = stored
                .iter()
                .find(|s| s.url == c.url && s.user == c.user)
                .map(|s| s.password.clone())
                .unwrap_or_default();
        }
    }
}

/// Written to the card the first time My catalogs is opened without a file,
/// and at the top of the file whenever the Wi-Fi Transfer page saves it.
pub const USER_CATALOGS_TEMPLATE: &str = "# Catalogs for Get books > My catalogs.\n\
# One per line: Name | address of an OPDS catalog (OPDS 1 or 2).\n\
# Sign-in: Name | address | user | password\n\
# Standard Ebooks Patrons Circle: Standard Ebooks | https://standardebooks.org/feeds/opds | your email\n\
# You can also edit this list on the Catalogs tab of Wi-Fi Transfer.\n\
# Lines starting with # are ignored. Examples:\n\
# Calibre at home | http://192.168.1.20:8080/opds\n\
# Wolne Lektury | https://wolnelektury.pl/opds/\n";

fn json_escape(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = core::fmt::Write::write_fmt(out, format_args!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The Wi-Fi Transfer page's view of the list, passwords masked:
/// `[{"name":..,"url":..,"user":..,"password":"(saved)"}]`.
pub fn catalogs_json(list: &[UserCatalog]) -> String {
    let mut out = String::from("[");
    for (i, c) in masked(list).iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"name\":");
        json_escape(&mut out, &c.name);
        out.push_str(",\"url\":");
        json_escape(&mut out, &c.url);
        out.push_str(",\"user\":");
        json_escape(&mut out, &c.user);
        out.push_str(",\"password\":");
        json_escape(&mut out, &c.password);
        out.push('}');
    }
    out.push(']');
    out
}

/// Reads what the Wi-Fi Transfer page sends back: one catalog per line,
/// fields separated by tabs (name, address, user, password). Returns a
/// plain-language reason when a line cannot be used.
pub fn parse_catalog_form(text: &str) -> Result<Vec<UserCatalog>, String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut cols = line.split('\t');
        let name = cols.next().unwrap_or("").trim();
        let url = cols.next().unwrap_or("").trim();
        let user = cols.next().unwrap_or("").trim();
        let password = cols.next().unwrap_or("").trim();
        if super::url::parse(url).is_none() {
            let mut msg = String::from(
                "This address is not a web address starting with http:// or https://: ",
            );
            msg.push_str(if url.is_empty() { "(empty)" } else { url });
            return Err(msg);
        }
        if out.len() >= MAX_USER_CATALOGS {
            return Err(alloc::format!(
                "Up to {} catalogs can be saved. Remove one first.",
                MAX_USER_CATALOGS
            ));
        }
        let host = super::url::parse(url).map(|p| p.host).unwrap_or("");
        out.push(UserCatalog {
            name: String::from(if name.is_empty() { host } else { name }),
            url: String::from(url),
            user: String::from(user),
            password: String::from(password),
        });
    }
    Ok(out)
}
