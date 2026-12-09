// Small URL helper for catalog feeds: split an absolute http(s) URL into
// its parts, resolve the relative links feeds are full of, and fill in
// OpenSearch templates. No allocation beyond the returned strings.

use alloc::string::String;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    Http,
    Https,
}

/// Parts of an absolute URL, borrowed from the original string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UrlParts<'a> {
    pub scheme: Scheme,
    pub host: &'a str,
    pub port: u16,
    /// Path plus query, always starting with '/'. The fragment is dropped.
    pub path: &'a str,
}

impl UrlParts<'_> {
    /// True when the port is the scheme's default, so the Host header can
    /// leave it out.
    pub fn default_port(&self) -> bool {
        matches!(
            (self.scheme, self.port),
            (Scheme::Http, 80) | (Scheme::Https, 443)
        )
    }
}

pub fn parse(url: &str) -> Option<UrlParts<'_>> {
    let url = url.trim();
    let (scheme, rest) = match strip_prefix_icase(url, "https://") {
        Some(rest) => (Scheme::Https, rest),
        None => (Scheme::Http, strip_prefix_icase(url, "http://")?),
    };
    let rest = rest.split('#').next().unwrap_or(rest);
    let auth_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    let mut path = &rest[auth_end..];
    if path.is_empty() {
        path = "/";
    }
    if !path.starts_with('/') {
        // "host?query" has no path; not used by catalogs.
        return None;
    }
    // Credentials in the URL are not supported.
    if authority.contains('@') || authority.is_empty() {
        return None;
    }
    let (host, port) = match authority.rfind(':') {
        Some(i) => (&authority[..i], authority[i + 1..].parse::<u16>().ok()?),
        None => (
            authority,
            match scheme {
                Scheme::Http => 80,
                Scheme::Https => 443,
            },
        ),
    };
    if host.is_empty() {
        return None;
    }
    Some(UrlParts {
        scheme,
        host,
        port,
        path,
    })
}

fn strip_prefix_icase<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

/// Resolves `href` against the absolute `base` URL, the way a browser
/// would for the cases feeds use: absolute, scheme-relative, host-relative
/// ("/ebooks/1.opds"), query-only ("?page=2") and path-relative ("next.xml").
pub fn resolve(base: &str, href: &str) -> Option<String> {
    let href = href.trim();
    if parse(href).is_some() {
        return Some(String::from(href));
    }
    let b = parse(base)?;
    let mut origin = String::new();
    origin.push_str(match b.scheme {
        Scheme::Http => "http://",
        Scheme::Https => "https://",
    });
    origin.push_str(b.host);
    if !b.default_port() {
        let _ = core::fmt::Write::write_fmt(&mut origin, format_args!(":{}", b.port));
    }
    if let Some(rest) = href.strip_prefix("//") {
        let mut out = String::from(match b.scheme {
            Scheme::Http => "http://",
            Scheme::Https => "https://",
        });
        out.push_str(rest);
        return if parse(&out).is_some() {
            Some(out)
        } else {
            None
        };
    }
    if href.is_empty() {
        let mut out = origin;
        out.push_str(b.path);
        return Some(out);
    }
    let base_path = b.path.split('?').next().unwrap_or("/");
    let joined: String = if href.starts_with('/') {
        String::from(href)
    } else if href.starts_with('?') {
        let mut p = String::from(base_path);
        p.push_str(href);
        p
    } else {
        let dir_end = base_path.rfind('/').map(|i| i + 1).unwrap_or(1);
        let mut p = String::from(&base_path[..dir_end]);
        p.push_str(href);
        p
    };
    let mut out = origin;
    out.push_str(&normalize_dots(&joined));
    Some(out)
}

/// Removes "." and ".." segments from the path part (the query is kept).
fn normalize_dots(path_and_query: &str) -> String {
    let (path, query) = match path_and_query.find('?') {
        Some(i) => (&path_and_query[..i], &path_and_query[i..]),
        None => (path_and_query, ""),
    };
    let mut parts: alloc::vec::Vec<&str> = alloc::vec::Vec::new();
    let trailing = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let mut out = String::from("/");
    out.push_str(&parts.join("/"));
    if trailing && !parts.is_empty() {
        out.push('/');
    }
    out.push_str(query);
    out
}

/// Percent-encodes a search phrase for a query string.
pub fn encode_query(text: &str) -> String {
    let mut out = String::new();
    for b in text.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => {
                const HEX: &[u8; 16] = b"0123456789ABCDEF";
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 15) as usize] as char);
            }
        }
    }
    out
}

/// Fills an OpenSearch / OPDS 2 search template. `{searchTerms}` gets the
/// encoded phrase; other optional parameters ("{startPage?}") are emptied.
pub fn fill_search_template(template: &str, terms: &str) -> String {
    let encoded = encode_query(terms);
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let name = &rest[open + 1..open + close];
        let name = name.trim_start_matches(['?', '&']).trim_end_matches('?');
        // RFC 6570 "{?query}" form used by OPDS 2 templates.
        let form_query = rest[open + 1..].starts_with('?');
        if name == "searchTerms" || name == "query" || name == "q" {
            if form_query {
                out.push('?');
                out.push_str(name);
                out.push('=');
            }
            out.push_str(&encoded);
        }
        rest = &rest[open + close + 1..];
    }
    out.push_str(rest);
    out
}
