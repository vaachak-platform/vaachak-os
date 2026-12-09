// Streaming readers for OPDS catalog pages.
//
// * OPDS 1 / Atom (XML): Project Gutenberg today, Standard Ebooks' free
//   New Releases feed, Calibre and most self-hosted servers.
// * OPDS 2 (JSON): Gutenberg's next feed and newer servers.
//
// Both readers take the body in pieces of any size, as it arrives from the
// network, and keep only what the screens show: titles, authors, ids, the
// link to open a section and the best link to download a book. A page never
// needs to fit in memory, which matters on the X4's small heap.

use alloc::string::String;
use alloc::vec::Vec;

/// Most rows kept from one page. Longer pages are cut; "More" pages on.
pub const MAX_ENTRIES: usize = 40;
const MAX_TITLE: usize = 160;
const MAX_AUTHOR: usize = 96;
const MAX_ID: usize = 160;
const MAX_HREF: usize = 512;
const MAX_TAG: usize = 2048;
const MAX_TEXT: usize = 512;
const MAX_DEPTH: usize = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookFormat {
    Epub,
    Text,
}

impl BookFormat {
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Epub => "EPUB",
            Self::Text => "TXT",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub author: String,
    pub id: String,
    /// Link to another catalog page (a section, or a book's own page).
    pub nav_href: String,
    /// Best download link, when the entry is a book we can read.
    pub book_href: String,
    pub book_format: Option<BookFormat>,
    pub book_size: Option<u32>,
    book_score: i8,
    nav_score: i8,
}

impl Entry {
    /// A row that opens another catalog page.
    pub fn section(title: &str, href: &str) -> Self {
        Self {
            title: String::from(title),
            nav_href: String::from(href),
            nav_score: 5,
            ..Self::default()
        }
    }

    pub fn is_book(&self) -> bool {
        self.book_format.is_some() && !self.book_href.is_empty()
    }

    pub fn is_section(&self) -> bool {
        !self.is_book() && !self.nav_href.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Feed {
    pub title: String,
    pub entries: Vec<Entry>,
    pub next_href: Option<String>,
    /// Search: either a URL template with `{searchTerms}` ...
    pub search_template: Option<String>,
    /// ... or an OpenSearch description to fetch for the template.
    pub search_description: Option<String>,
    /// More rows were on the page than we keep.
    pub truncated: bool,
}

impl Feed {
    fn push_entry(&mut self, mut entry: Entry) {
        if !entry.is_book() && entry.nav_href.is_empty() {
            return;
        }
        if entry.title.trim().is_empty() {
            return;
        }
        if self.entries.len() >= MAX_ENTRIES {
            self.truncated = true;
            return;
        }
        trim_in_place(&mut entry.title);
        trim_in_place(&mut entry.author);
        trim_in_place(&mut entry.id);
        self.entries.push(entry);
    }
}

fn trim_in_place(s: &mut String) {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    *s = t;
}

/// One link as both formats describe it.
#[derive(Clone, Debug, Default)]
struct Link {
    rel: String,
    href: String,
    kind: String,
    title: String,
    length: Option<u32>,
    templated: bool,
}

fn is_feed_type(kind: &str) -> bool {
    kind.contains("atom+xml") || kind.contains("opds+json") || kind.contains("opds-catalog")
}

fn book_format(kind: &str) -> Option<BookFormat> {
    let kind = kind.split(';').next().unwrap_or("").trim();
    match kind {
        "application/epub+zip" => Some(BookFormat::Epub),
        "text/plain" => Some(BookFormat::Text),
        _ => None,
    }
}

/// Paid, borrowed or sample links need an account; they are not offered.
fn is_free_acquisition(rel: &str) -> bool {
    if rel == "enclosure" {
        return true;
    }
    if !rel.contains("opds-spec.org/acquisition") {
        return false;
    }
    !(rel.contains("buy")
        || rel.contains("borrow")
        || rel.contains("subscribe")
        || rel.contains("sample")
        || rel.contains("preview"))
}

/// Higher is better. Gutenberg's "no images" EPUB is smaller and made for
/// simple readers; Standard Ebooks' "advanced" EPUB needs a newer reader.
fn book_score(link: &Link, format: BookFormat) -> i8 {
    let mut score = match format {
        BookFormat::Epub => 10,
        BookFormat::Text => 4,
    };
    let href = link.href.as_str();
    let title = link.title.to_ascii_lowercase();
    if href.contains("noimages") || title.contains("no images") {
        score += 2;
    }
    if href.contains("advanced") || title.contains("advanced") {
        score -= 5;
    }
    if href.contains("kepub") {
        score -= 6;
    }
    score
}

fn nav_score(rel: &str) -> i8 {
    match rel {
        "subsection" | "" | "http://opds-spec.org/subsection" => 5,
        "collection" | "http://opds-spec.org/group" => 4,
        "start" => 1,
        r if r.starts_with("http://opds-spec.org/sort/")
            || r.starts_with("http://opds-spec.org/featured")
            || r.starts_with("http://opds-spec.org/recommended")
            || r.starts_with("http://opds-spec.org/crawlable") =>
        {
            4
        }
        "related" | "alternate" => 2,
        "self" | "up" | "search" | "next" | "previous" | "prev" | "first" | "last" => -1,
        r if r.contains("thumbnail") || r.contains("image") || r.contains("cover") => -1,
        _ => 1,
    }
}

impl Entry {
    fn consider(&mut self, link: &Link) {
        if link.href.is_empty() {
            return;
        }
        if let Some(format) = book_format(&link.kind)
            && is_free_acquisition(&link.rel)
        {
            let score = book_score(link, format);
            if self.book_format.is_none() || score > self.book_score {
                self.book_format = Some(format);
                self.book_href = link.href.clone();
                self.book_size = link.length;
                self.book_score = score;
            }
            return;
        }
        if is_feed_type(&link.kind) {
            let score = nav_score(&link.rel);
            if score > 0 && (self.nav_href.is_empty() || score > self.nav_score) {
                self.nav_href = link.href.clone();
                self.nav_score = score;
            }
        }
    }
}

impl Feed {
    fn consider_feed_link(&mut self, link: &Link) {
        if link.href.is_empty() {
            return;
        }
        let rel = link.rel.as_str();
        if rel == "next" && self.next_href.is_none() {
            self.next_href = Some(link.href.clone());
        } else if rel == "search" {
            if link.href.contains('{') || link.templated {
                if self.search_template.is_none()
                    && (link.kind.is_empty() || is_feed_type(&link.kind))
                {
                    self.search_template = Some(link.href.clone());
                }
            } else if link.kind.contains("opensearchdescription")
                && self.search_description.is_none()
            {
                self.search_description = Some(link.href.clone());
            }
        }
    }
}

fn push_capped(s: &mut String, text: &str, cap: usize) {
    for c in text.chars() {
        if s.len() + c.len_utf8() > cap {
            return;
        }
        s.push(c);
    }
}

// ---------------------------------------------------------------------------
// OPDS 1 / Atom / OpenSearch (XML)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum XmlState {
    Text,
    /// Saw '<'; collecting the tag up to '>'. Holds the open quote, if any.
    Tag(u8),
    /// Inside <!-- ... -->; counts trailing dashes.
    Comment(u8),
    /// Inside <![CDATA[ ... ]]>; counts trailing ']'.
    Cdata(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum El {
    Feed,
    Entry,
    Author,
    Name,
    Title,
    Id,
    Identifier,
    Other,
}

/// Push parser for Atom based catalogs and OpenSearch descriptions.
pub struct XmlFeedReader {
    state: XmlState,
    tag: Vec<u8>,
    text: Vec<u8>,
    stack: Vec<El>,
    overflow_depth: usize,
    entry: Option<Entry>,
    in_author: bool,
    pub feed: Feed,
}

impl Default for XmlFeedReader {
    fn default() -> Self {
        Self::new()
    }
}

impl XmlFeedReader {
    pub fn new() -> Self {
        Self {
            state: XmlState::Text,
            tag: Vec::new(),
            text: Vec::new(),
            stack: Vec::new(),
            overflow_depth: 0,
            entry: None,
            in_author: false,
            feed: Feed::default(),
        }
    }

    pub fn finish(mut self) -> Feed {
        if let Some(entry) = self.entry.take() {
            self.feed.push_entry(entry);
        }
        self.feed
    }

    pub fn feed_bytes(&mut self, input: &[u8]) {
        for &b in input {
            match self.state {
                XmlState::Text => {
                    if b == b'<' {
                        self.state = XmlState::Tag(0);
                        self.tag.clear();
                    } else if self.capturing() && self.text.len() < MAX_TEXT {
                        self.text.push(b);
                    }
                }
                XmlState::Tag(quote) => {
                    if quote == 0 && b == b'>' {
                        self.state = XmlState::Text;
                        self.end_tag_token();
                        continue;
                    }
                    if quote == 0 && (b == b'"' || b == b'\'') {
                        self.state = XmlState::Tag(b);
                    } else if quote != 0 && b == quote {
                        self.state = XmlState::Tag(0);
                    }
                    if self.tag.len() < MAX_TAG {
                        self.tag.push(b);
                        if self.tag.as_slice() == b"!--" {
                            self.state = XmlState::Comment(0);
                        } else if self.tag.as_slice() == b"![CDATA[" {
                            self.state = XmlState::Cdata(0);
                        }
                    }
                }
                XmlState::Comment(dashes) => {
                    self.state = match b {
                        b'-' => XmlState::Comment(dashes.saturating_add(1)),
                        b'>' if dashes >= 2 => XmlState::Text,
                        _ => XmlState::Comment(0),
                    }
                }
                XmlState::Cdata(brackets) => {
                    self.state = match b {
                        b']' => XmlState::Cdata(brackets.saturating_add(1)),
                        b'>' if brackets >= 2 => XmlState::Text,
                        _ => {
                            if self.capturing() && self.text.len() < MAX_TEXT {
                                for _ in 0..brackets {
                                    self.text.push(b']');
                                }
                                self.text.push(b);
                            }
                            XmlState::Cdata(0)
                        }
                    }
                }
            }
        }
    }

    fn top(&self) -> Option<El> {
        if self.overflow_depth > 0 {
            return Some(El::Other);
        }
        self.stack.last().copied()
    }

    fn capturing(&self) -> bool {
        matches!(
            self.top(),
            Some(El::Title | El::Name | El::Id | El::Identifier)
        )
    }

    fn end_tag_token(&mut self) {
        let tag = core::mem::take(&mut self.tag);
        let first = tag.first().copied().unwrap_or(b' ');
        if first == b'?' || first == b'!' {
            self.tag = tag;
            return;
        }
        if first == b'/' {
            let name = local_name(&tag[1..]);
            self.close_element(name);
        } else {
            let self_closing = tag.last() == Some(&b'/');
            let body = if self_closing {
                &tag[..tag.len() - 1]
            } else {
                &tag[..]
            };
            self.open_element(body, self_closing);
        }
        self.tag = tag;
        self.tag.clear();
    }

    fn open_element(&mut self, tag: &[u8], self_closing: bool) {
        let name_end = tag
            .iter()
            .position(|b| b.is_ascii_whitespace())
            .unwrap_or(tag.len());
        let name = local_name(&tag[..name_end]);
        let attrs = &tag[name_end..];
        let parent = self.top();
        let el = match name {
            b"feed" if parent.is_none() => El::Feed,
            b"entry" if parent == Some(El::Feed) => El::Entry,
            b"author" if parent == Some(El::Entry) => El::Author,
            b"name" if parent == Some(El::Author) => El::Name,
            b"title" if matches!(parent, Some(El::Entry | El::Feed)) => El::Title,
            b"id" if parent == Some(El::Entry) => El::Id,
            b"identifier" if parent == Some(El::Entry) => El::Identifier,
            _ => El::Other,
        };

        match name {
            b"link" if matches!(parent, Some(El::Entry | El::Feed)) => {
                let link = link_from_attrs(attrs);
                if parent == Some(El::Entry) {
                    if let Some(entry) = self.entry.as_mut() {
                        entry.consider(&link);
                    }
                } else {
                    self.feed.consider_feed_link(&link);
                }
            }
            // OpenSearch description: <Url type="application/atom+xml" template="...">
            b"Url" => {
                let kind = attr(attrs, b"type").unwrap_or_default();
                if let Some(template) = attr(attrs, b"template")
                    && (kind.is_empty() || is_feed_type(&kind))
                    && self.feed.search_template.is_none()
                {
                    self.feed.search_template = Some(template);
                }
            }
            _ => {}
        }

        if el == El::Entry {
            if let Some(prev) = self.entry.take() {
                self.feed.push_entry(prev);
            }
            self.entry = Some(Entry::default());
        }
        if el == El::Author {
            self.in_author = true;
        }

        if self_closing {
            if el == El::Entry
                && let Some(entry) = self.entry.take()
            {
                self.feed.push_entry(entry);
            }
            return;
        }
        if self.overflow_depth > 0 || self.stack.len() >= MAX_DEPTH {
            self.overflow_depth += 1;
            return;
        }
        self.stack.push(el);
        self.text.clear();
    }

    fn close_element(&mut self, _name: &[u8]) {
        if self.overflow_depth > 0 {
            self.overflow_depth -= 1;
            return;
        }
        let Some(el) = self.stack.pop() else {
            return;
        };
        let parent = self.stack.last().copied();
        match el {
            El::Title | El::Name | El::Id | El::Identifier => {
                let text = decode_entities(&self.text);
                self.text.clear();
                match (el, parent) {
                    (El::Title, Some(El::Feed)) => {
                        if self.feed.title.is_empty() {
                            push_capped(&mut self.feed.title, text.trim(), MAX_TITLE);
                        }
                    }
                    (El::Title, Some(El::Entry)) => {
                        if let Some(e) = self.entry.as_mut()
                            && e.title.is_empty()
                        {
                            push_capped(&mut e.title, text.trim(), MAX_TITLE);
                        }
                    }
                    (El::Name, _) => {
                        if let Some(e) = self.entry.as_mut()
                            && e.author.is_empty()
                        {
                            push_capped(&mut e.author, text.trim(), MAX_AUTHOR);
                        }
                    }
                    (El::Id | El::Identifier, _) => {
                        if let Some(e) = self.entry.as_mut() {
                            // dc:identifier (ISBN, URN) beats the Atom id.
                            if e.id.is_empty() || el == El::Identifier {
                                e.id.clear();
                                push_capped(&mut e.id, text.trim(), MAX_ID);
                            }
                        }
                    }
                    _ => {}
                }
            }
            El::Author => self.in_author = false,
            El::Entry => {
                if let Some(entry) = self.entry.take() {
                    self.feed.push_entry(entry);
                }
            }
            _ => {}
        }
    }
}

fn local_name(name: &[u8]) -> &[u8] {
    let name = trim_bytes(name);
    match name.iter().rposition(|&b| b == b':') {
        Some(i) => &name[i + 1..],
        None => name,
    }
}

fn trim_bytes(mut b: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = b {
        if first.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    while let [rest @ .., last] = b {
        if last.is_ascii_whitespace() {
            b = rest;
        } else {
            break;
        }
    }
    b
}

fn link_from_attrs(attrs: &[u8]) -> Link {
    let mut link = Link {
        rel: attr(attrs, b"rel").unwrap_or_default(),
        href: attr(attrs, b"href").unwrap_or_default(),
        kind: attr(attrs, b"type")
            .unwrap_or_default()
            .to_ascii_lowercase(),
        title: attr(attrs, b"title").unwrap_or_default(),
        length: attr(attrs, b"length").and_then(|l| l.trim().parse().ok()),
        templated: false,
    };
    if link.href.len() > MAX_HREF {
        link.href.clear();
    }
    link
}

/// Value of attribute `key` (local name, any prefix), entities decoded.
fn attr(attrs: &[u8], key: &[u8]) -> Option<String> {
    let mut i = 0;
    while i < attrs.len() {
        while i < attrs.len() && attrs[i].is_ascii_whitespace() {
            i += 1;
        }
        let name_start = i;
        while i < attrs.len() && attrs[i] != b'=' && !attrs[i].is_ascii_whitespace() {
            i += 1;
        }
        let name = &attrs[name_start..i];
        while i < attrs.len() && attrs[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= attrs.len() || attrs[i] != b'=' {
            if name.is_empty() {
                i += 1;
            }
            continue;
        }
        i += 1;
        while i < attrs.len() && attrs[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= attrs.len() {
            return None;
        }
        let quote = attrs[i];
        let (value, next) = if quote == b'"' || quote == b'\'' {
            let start = i + 1;
            let end = attrs[start..]
                .iter()
                .position(|&b| b == quote)
                .map(|p| start + p)
                .unwrap_or(attrs.len());
            (&attrs[start..end], end + 1)
        } else {
            let start = i;
            let end = attrs[start..]
                .iter()
                .position(|b| b.is_ascii_whitespace())
                .map(|p| start + p)
                .unwrap_or(attrs.len());
            (&attrs[start..end], end)
        };
        if local_name(name) == key {
            return Some(decode_entities(value));
        }
        i = next;
    }
    None
}

/// Decodes the five XML entities and numeric character references.
pub fn decode_entities(raw: &[u8]) -> String {
    let text = String::from_utf8_lossy(raw);
    if !text.contains('&') {
        return text.into_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest: &str = &text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let Some(semi) = after.find(';').filter(|&s| s <= 10) else {
            out.push('&');
            rest = after;
            continue;
        };
        let name = &after[..semi];
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16)
                .ok()
                .and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &after[semi + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------
// OPDS 2 (JSON)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Key {
    None,
    Metadata,
    Links,
    Navigation,
    Publications,
    Groups,
    Author,
    Title,
    Href,
    Rel,
    Type,
    Identifier,
    Name,
    Templated,
    Other,
}

fn key_of(s: &str) -> Key {
    match s {
        "metadata" => Key::Metadata,
        "links" => Key::Links,
        "navigation" => Key::Navigation,
        "publications" => Key::Publications,
        "groups" => Key::Groups,
        "author" => Key::Author,
        "title" => Key::Title,
        "href" => Key::Href,
        "rel" => Key::Rel,
        "type" => Key::Type,
        "identifier" => Key::Identifier,
        "name" => Key::Name,
        "templated" => Key::Templated,
        _ => Key::Other,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Plain,
    /// A link object: in "navigation", top-level "links" or a publication's "links".
    NavLink,
    FeedLink,
    PubLink,
    Publication,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    array: bool,
    /// Key this container was the value of (array elements inherit it).
    key: Key,
    /// Key waiting for its value (objects only).
    pending: Key,
    role: Role,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JsonState {
    Value,
    Str { escape: bool, unicode: u8 },
    Literal,
}

/// Push parser for OPDS 2 feeds.
pub struct JsonFeedReader {
    stack: Vec<Frame>,
    state: JsonState,
    buf: Vec<u8>,
    uni: u32,
    high_surrogate: Option<u32>,
    /// The string just read is an object key, not a value.
    reading_key: bool,
    expect_key: bool,
    link: Link,
    entry: Entry,
    pub_authors_done: bool,
    pub feed: Feed,
}

impl Default for JsonFeedReader {
    fn default() -> Self {
        Self::new()
    }
}

impl JsonFeedReader {
    pub fn new() -> Self {
        Self {
            stack: Vec::new(),
            state: JsonState::Value,
            buf: Vec::new(),
            uni: 0,
            high_surrogate: None,
            reading_key: false,
            expect_key: false,
            link: Link::default(),
            entry: Entry::default(),
            pub_authors_done: false,
            feed: Feed::default(),
        }
    }

    pub fn finish(self) -> Feed {
        self.feed
    }

    pub fn feed_bytes(&mut self, input: &[u8]) {
        for &b in input {
            self.byte(b);
        }
    }

    fn byte(&mut self, b: u8) {
        match self.state {
            JsonState::Str { escape, unicode } => self.string_byte(b, escape, unicode),
            JsonState::Literal => {
                if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+') {
                    if self.buf.len() < 32 {
                        self.buf.push(b);
                    }
                } else {
                    self.state = JsonState::Value;
                    let lit = core::mem::take(&mut self.buf);
                    self.scalar(&lit, false);
                    self.buf = lit;
                    self.buf.clear();
                    self.byte(b);
                }
            }
            JsonState::Value => match b {
                b'{' => self.open(false),
                b'[' => self.open(true),
                b'}' | b']' => self.close(),
                b'"' => {
                    self.reading_key = self.expect_key;
                    self.buf.clear();
                    self.state = JsonState::Str {
                        escape: false,
                        unicode: 0,
                    };
                }
                b',' => {
                    if let Some(top) = self.stack.last_mut()
                        && !top.array
                    {
                        top.pending = Key::None;
                        self.expect_key = true;
                    }
                }
                b':' => self.expect_key = false,
                b if b.is_ascii_whitespace() => {}
                _ => {
                    self.state = JsonState::Literal;
                    self.buf.clear();
                    self.buf.push(b);
                }
            },
        }
    }

    fn string_byte(&mut self, b: u8, escape: bool, unicode: u8) {
        let cap = if self.reading_key { 32 } else { MAX_HREF };
        if unicode > 0 {
            let digit = (b as char).to_digit(16).unwrap_or(0);
            self.uni = self.uni * 16 + digit;
            if unicode == 1 {
                let code = self.uni;
                if (0xD800..0xDC00).contains(&code) {
                    self.high_surrogate = Some(code);
                } else {
                    let c = if let (Some(high), true) =
                        (self.high_surrogate.take(), (0xDC00..0xE000).contains(&code))
                    {
                        char::from_u32(0x10000 + ((high - 0xD800) << 10) + (code - 0xDC00))
                    } else {
                        char::from_u32(code)
                    };
                    let mut tmp = [0u8; 4];
                    if let Some(c) = c
                        && self.buf.len() + c.len_utf8() <= cap
                    {
                        self.buf
                            .extend_from_slice(c.encode_utf8(&mut tmp).as_bytes());
                    }
                }
            }
            self.state = JsonState::Str {
                escape: false,
                unicode: unicode - 1,
            };
            return;
        }
        if escape {
            let c = match b {
                b'n' | b'r' | b't' => Some(b' '),
                b'b' | b'f' => None,
                b'u' => {
                    self.uni = 0;
                    self.state = JsonState::Str {
                        escape: false,
                        unicode: 4,
                    };
                    return;
                }
                other => Some(other),
            };
            if let Some(c) = c
                && self.buf.len() < cap
            {
                self.buf.push(c);
            }
            self.state = JsonState::Str {
                escape: false,
                unicode: 0,
            };
            return;
        }
        match b {
            b'\\' => {
                self.state = JsonState::Str {
                    escape: true,
                    unicode: 0,
                }
            }
            b'"' => {
                self.state = JsonState::Value;
                let raw = core::mem::take(&mut self.buf);
                if self.reading_key {
                    let key = key_of(core::str::from_utf8(&raw).unwrap_or(""));
                    if let Some(top) = self.stack.last_mut() {
                        top.pending = key;
                    }
                    self.reading_key = false;
                } else {
                    self.scalar(&raw, true);
                }
                self.buf = raw;
                self.buf.clear();
            }
            _ => {
                if self.buf.len() < cap {
                    self.buf.push(b);
                }
            }
        }
    }

    /// Key the next value belongs to, as seen from the innermost container.
    fn value_key(&self) -> Key {
        match self.stack.last() {
            Some(f) if f.array => f.key,
            Some(f) => f.pending,
            None => Key::None,
        }
    }

    fn in_role(&self, role: Role) -> bool {
        self.stack.iter().any(|f| f.role == role)
    }

    fn open(&mut self, array: bool) {
        let key = self.value_key();
        let parent_role = self.stack.last().map(|f| f.role).unwrap_or(Role::Plain);
        let mut role = Role::Plain;
        if !array {
            let in_pub = self.in_role(Role::Publication);
            let in_link = matches!(parent_role, Role::NavLink | Role::FeedLink | Role::PubLink)
                || self.in_role(Role::NavLink)
                || self.in_role(Role::PubLink)
                || self.in_role(Role::FeedLink);
            if !in_link {
                role = match key {
                    Key::Navigation if !in_pub => Role::NavLink,
                    Key::Publications if !in_pub => Role::Publication,
                    Key::Links if in_pub => {
                        // Only the publication's own links, not nested ones.
                        if self.stack.last().map(|f| f.array && f.key == Key::Links) == Some(true)
                            && self.stack.len() >= 2
                            && self.stack[self.stack.len() - 2].role == Role::Publication
                        {
                            Role::PubLink
                        } else {
                            Role::Plain
                        }
                    }
                    Key::Links if !in_pub && self.stack.len() == 2 => Role::FeedLink,
                    _ => Role::Plain,
                };
            }
            match role {
                Role::NavLink | Role::FeedLink | Role::PubLink => self.link = Link::default(),
                Role::Publication => {
                    self.entry = Entry::default();
                    self.pub_authors_done = false;
                }
                Role::Plain => {}
            }
        }
        self.stack.push(Frame {
            array,
            key,
            pending: Key::None,
            role,
        });
        self.expect_key = !array;
        if self.stack.len() > MAX_DEPTH * 2 {
            // Absurd nesting: stop tracking.
            self.stack.truncate(MAX_DEPTH * 2);
        }
    }

    fn close(&mut self) {
        let Some(frame) = self.stack.pop() else {
            return;
        };
        match frame.role {
            Role::NavLink => {
                let link = core::mem::take(&mut self.link);
                if !link.href.is_empty() {
                    let mut entry = Entry::default();
                    push_capped(&mut entry.title, &link.title, MAX_TITLE);
                    let link = Link {
                        rel: if link.rel.is_empty() {
                            String::from("subsection")
                        } else {
                            link.rel
                        },
                        kind: if link.kind.is_empty() {
                            String::from("application/opds+json")
                        } else {
                            link.kind
                        },
                        ..link
                    };
                    entry.consider(&link);
                    self.feed.push_entry(entry);
                }
            }
            Role::FeedLink => {
                let link = core::mem::take(&mut self.link);
                self.feed.consider_feed_link(&link);
            }
            Role::PubLink => {
                let link = core::mem::take(&mut self.link);
                self.entry.consider(&link);
            }
            Role::Publication => {
                let entry = core::mem::take(&mut self.entry);
                self.feed.push_entry(entry);
            }
            Role::Plain => {
                if frame.key == Key::Author && !frame.array {
                    // One author object done.
                    if !self.entry.author.is_empty() {
                        self.pub_authors_done = true;
                    }
                }
            }
        }
        self.expect_key = false;
        if let Some(top) = self.stack.last_mut()
            && !top.array
        {
            top.pending = Key::None;
        }
    }

    fn scalar(&mut self, raw: &[u8], is_string: bool) {
        let key = self.value_key();
        let depth = self.stack.len();
        let Some(top) = self.stack.last().copied() else {
            return;
        };
        let text = core::str::from_utf8(raw).unwrap_or("");

        // Inside a link object (or the "rel" array of one).
        let link_frame = if matches!(top.role, Role::NavLink | Role::FeedLink | Role::PubLink) {
            Some(depth - 1)
        } else if top.array
            && top.key == Key::Rel
            && depth >= 2
            && matches!(
                self.stack[depth - 2].role,
                Role::NavLink | Role::FeedLink | Role::PubLink
            )
        {
            Some(depth - 2)
        } else {
            None
        };
        if link_frame.is_some() {
            match key {
                Key::Href if is_string => self.link.href = String::from(text),
                Key::Type if is_string => self.link.kind = text.to_ascii_lowercase(),
                Key::Title if is_string => {
                    self.link.title.clear();
                    push_capped(&mut self.link.title, text, MAX_TITLE);
                }
                Key::Rel if is_string => {
                    // Several rels: keep the most useful one.
                    if self.link.rel.is_empty()
                        || text.contains("acquisition")
                        || text == "next"
                        || text == "search"
                    {
                        self.link.rel = String::from(text);
                    }
                }
                Key::Templated => self.link.templated = text == "true",
                _ => {}
            }
            if self.link.href.len() > MAX_HREF {
                self.link.href.clear();
            }
            return;
        }

        if !is_string {
            return;
        }

        // Feed title: {"metadata": {"title": ...}} at the top.
        if depth == 2 && top.key == Key::Metadata && key == Key::Title {
            if self.feed.title.is_empty() {
                push_capped(&mut self.feed.title, text, MAX_TITLE);
            }
            return;
        }

        if !self.in_role(Role::Publication) {
            return;
        }
        // Publication metadata.
        if !top.array && top.key == Key::Metadata && self.parent_role(depth) == Role::Publication {
            match key {
                Key::Title => {
                    if self.entry.title.is_empty() {
                        push_capped(&mut self.entry.title, text, MAX_TITLE);
                    }
                }
                Key::Identifier => {
                    self.entry.id.clear();
                    push_capped(&mut self.entry.id, text, MAX_ID);
                }
                Key::Author => self.add_author(text),
                _ => {}
            }
            return;
        }
        // "author": ["Name", ...] or "author": {"name": ...} or [{"name": ...}]
        if (top.array && top.key == Key::Author)
            || (!top.array && top.key == Key::Author && key == Key::Name)
        {
            self.add_author(text);
        }
    }

    fn parent_role(&self, depth: usize) -> Role {
        if depth >= 2 {
            self.stack[depth - 2].role
        } else {
            Role::Plain
        }
    }

    fn add_author(&mut self, name: &str) {
        if self.pub_authors_done || !self.entry.author.is_empty() {
            return;
        }
        push_capped(&mut self.entry.author, name, MAX_AUTHOR);
    }
}

/// Picks the reader from the response type, or from the first byte.
pub enum FeedReader {
    Xml(XmlFeedReader),
    Json(JsonFeedReader),
}

impl FeedReader {
    pub fn for_content(content_type: &str, first_bytes: &[u8]) -> Self {
        let json = if content_type.contains("json") {
            true
        } else if content_type.contains("xml") {
            false
        } else {
            first_bytes
                .iter()
                .find(|b| !b.is_ascii_whitespace())
                .map(|&b| b == b'{')
                .unwrap_or(false)
        };
        if json {
            Self::Json(JsonFeedReader::new())
        } else {
            Self::Xml(XmlFeedReader::new())
        }
    }

    pub fn feed_bytes(&mut self, input: &[u8]) {
        match self {
            Self::Xml(r) => r.feed_bytes(input),
            Self::Json(r) => r.feed_bytes(input),
        }
    }

    pub fn finish(self) -> Feed {
        match self {
            Self::Xml(r) => r.finish(),
            Self::Json(r) => r.finish(),
        }
    }
}
