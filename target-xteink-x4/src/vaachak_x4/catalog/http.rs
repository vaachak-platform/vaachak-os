// HTTP/1.1 pieces for the catalog client that do not touch the network:
// building a GET request, reading the response head, and undoing chunked
// transfer encoding as bytes arrive. Kept pure so host tests cover them.

use alloc::string::String;
use core::fmt::Write as _;

use super::url::UrlParts;

pub const USER_AGENT: &str = "VaachakOS/0.1 (e-reader; +https://vaachak.org)";

/// Standard base64 with padding, for HTTP Basic sign-in.
pub fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// GET request with the headers catalogs need. `accept` lists the types we
/// can read; `authorization` is a full header value ("Basic ..."); the
/// connection is closed after one response.
pub fn build_get_request(url: &UrlParts<'_>, accept: &str, authorization: Option<&str>) -> String {
    let mut req = String::new();
    let _ = write!(req, "GET {} HTTP/1.1\r\nHost: {}", url.path, url.host);
    if !url.default_port() {
        let _ = write!(req, ":{}", url.port);
    }
    let _ = write!(
        req,
        "\r\nUser-Agent: {}\r\nAccept: {}\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        USER_AGENT, accept
    );
    if let Some(auth) = authorization {
        // Insert before the blank line that ends the head.
        req.truncate(req.len() - 2);
        let _ = write!(req, "Authorization: {}\r\n\r\n", auth);
    }
    req
}

/// Index just past the blank line that ends the response head.
pub fn find_head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResponseHead {
    pub status: u16,
    pub content_length: Option<u32>,
    pub chunked: bool,
    pub location: Option<String>,
    pub content_type: String,
}

impl ResponseHead {
    pub fn is_redirect(&self) -> bool {
        matches!(self.status, 301 | 302 | 303 | 307 | 308) && self.location.is_some()
    }

    /// The body is JSON (OPDS 2) rather than XML (OPDS 1 / Atom).
    pub fn is_json(&self) -> bool {
        self.content_type.contains("json")
    }
}

/// Parses the status line and the headers the client uses.
pub fn parse_head(head: &[u8]) -> Option<ResponseHead> {
    let text = core::str::from_utf8(head).ok()?;
    let mut lines = text.split("\r\n");
    let status_line = lines.next()?;
    let mut parts = status_line.split(' ');
    let version = parts.next()?;
    if !version.starts_with("HTTP/1.") {
        return None;
    }
    let status: u16 = parts.next()?.parse().ok()?;
    let mut out = ResponseHead {
        status,
        ..ResponseHead::default()
    };
    for line in lines {
        let Some(colon) = line.find(':') else {
            continue;
        };
        let name = line[..colon].trim();
        let value = line[colon + 1..].trim();
        if name.eq_ignore_ascii_case("content-length") {
            out.content_length = value.parse().ok();
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            out.chunked = value.to_ascii_lowercase().contains("chunked");
        } else if name.eq_ignore_ascii_case("location") {
            out.location = Some(String::from(value));
        } else if name.eq_ignore_ascii_case("content-type") {
            out.content_type = value.to_ascii_lowercase();
        }
    }
    Some(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ChunkState {
    Size,
    Extension,
    SizeLf,
    Data(u32),
    DataCr,
    DataLf,
    Trailer { line_empty: bool },
    Done,
}

/// Undoes `Transfer-Encoding: chunked` as bytes arrive, in pieces of any
/// size. Decoded body bytes go to the sink in order.
#[derive(Clone, Debug)]
pub struct ChunkedDecoder {
    state: ChunkState,
    size: u32,
    size_digits: u8,
}

impl Default for ChunkedDecoder {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkedDecoder {
    pub const fn new() -> Self {
        Self {
            state: ChunkState::Size,
            size: 0,
            size_digits: 0,
        }
    }

    pub fn is_done(&self) -> bool {
        self.state == ChunkState::Done
    }

    /// Feeds raw bytes. Returns false when the framing is broken.
    pub fn feed(&mut self, mut input: &[u8], sink: &mut dyn FnMut(&[u8])) -> bool {
        while !input.is_empty() {
            match self.state {
                ChunkState::Done => return true,
                ChunkState::Data(left) => {
                    let n = (left as usize).min(input.len());
                    sink(&input[..n]);
                    input = &input[n..];
                    let left = left - n as u32;
                    self.state = if left == 0 {
                        ChunkState::DataCr
                    } else {
                        ChunkState::Data(left)
                    };
                    continue;
                }
                _ => {}
            }
            let b = input[0];
            input = &input[1..];
            self.state = match self.state {
                ChunkState::Size => match b {
                    b'0'..=b'9' | b'a'..=b'f' | b'A'..=b'F' => {
                        if self.size_digits >= 7 {
                            return false;
                        }
                        let v = (b as char).to_digit(16).unwrap_or(0);
                        self.size = self.size * 16 + v;
                        self.size_digits += 1;
                        ChunkState::Size
                    }
                    b';' | b' ' | b'\t' => ChunkState::Extension,
                    b'\r' => ChunkState::SizeLf,
                    b'\n' => self.after_size(),
                    _ => return false,
                },
                ChunkState::Extension => match b {
                    b'\r' => ChunkState::SizeLf,
                    b'\n' => self.after_size(),
                    _ => ChunkState::Extension,
                },
                ChunkState::SizeLf => {
                    if b != b'\n' {
                        return false;
                    }
                    self.after_size()
                }
                ChunkState::DataCr => match b {
                    b'\r' => ChunkState::DataLf,
                    b'\n' => self.next_size(),
                    _ => return false,
                },
                ChunkState::DataLf => {
                    if b != b'\n' {
                        return false;
                    }
                    self.next_size()
                }
                ChunkState::Trailer { line_empty } => match b {
                    b'\r' => ChunkState::Trailer { line_empty },
                    b'\n' if line_empty => ChunkState::Done,
                    b'\n' => ChunkState::Trailer { line_empty: true },
                    _ => ChunkState::Trailer { line_empty: false },
                },
                ChunkState::Data(_) | ChunkState::Done => unreachable!(),
            };
        }
        true
    }

    fn after_size(&mut self) -> ChunkState {
        if self.size_digits == 0 {
            // Missing size: treat as broken by never finishing.
            return ChunkState::Trailer { line_empty: false };
        }
        if self.size == 0 {
            ChunkState::Trailer { line_empty: true }
        } else {
            ChunkState::Data(self.size)
        }
    }

    fn next_size(&mut self) -> ChunkState {
        self.size = 0;
        self.size_digits = 0;
        ChunkState::Size
    }
}

/// The address in an HTML `<meta http-equiv="refresh" content="0; url=...">`
/// tag, if `html` has one. Some sites (Standard Ebooks) answer a feed's
/// download link with a thank-you page that starts the real download this
/// way, as a browser would follow it.
pub fn meta_refresh_url(html: &[u8]) -> Option<String> {
    let text = core::str::from_utf8(html).unwrap_or_else(|e| {
        // A cut in the middle of a character at the end of the buffer.
        core::str::from_utf8(&html[..e.valid_up_to()]).unwrap_or("")
    });
    let lower = text.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("<meta") {
        let start = from + at;
        let end = start + lower[start..].find('>')?;
        let tag = &lower[start..end];
        from = end;
        if !tag.contains("http-equiv") || !tag.contains("refresh") {
            continue;
        }
        let Some(u) = tag.find("url=") else {
            continue;
        };
        let value_start = start + u + 4;
        let raw = &text[value_start..end];
        let raw = raw.trim_start_matches(['\'', '"', ' ']);
        let stop = raw
            .find(['"', '\''])
            .unwrap_or_else(|| raw.find(char::is_whitespace).unwrap_or(raw.len()));
        let url = raw[..stop].trim();
        if url.is_empty() {
            return None;
        }
        return Some(
            url.replace("&amp;", "&")
                .replace("&#38;", "&")
                .replace("&quot;", "\""),
        );
    }
    None
}
