// HTTP(S) GET for the catalog screens, on top of embassy-net and
// embedded-tls (TLS 1.3, pure Rust, no allocator inside the handshake).
//
// One request at a time, one connection per request ("Connection: close"),
// redirects followed, bodies streamed to a callback in small pieces so a
// catalog page or a book never has to fit in RAM.
//
// Certificates are not checked: the X4 has no room for a root store and no
// trusted clock before the first sync. Traffic is still encrypted, and what
// is fetched is public-domain books and their listings.

use alloc::string::String;
use alloc::vec::Vec;

use embassy_futures::select::{Either, select};
use embassy_net::Stack;
use embassy_net::dns::DnsQueryType;
use embassy_net::tcp::TcpSocket;
use embassy_time::{Duration, Timer};
use embedded_io_async::{Read, Write};
use embedded_tls::{Aes128GcmSha256, TlsConfig, TlsConnection, TlsContext, UnsecureProvider};
use log::info;

use super::http::{self, ChunkedDecoder, ResponseHead};
use super::url::{self, Scheme};

const TCP_RX: usize = 4096;
const TCP_TX: usize = 1024;
/// Largest TLS record (16 KiB of data plus overhead).
const TLS_RX: usize = 16_640;
const TLS_TX: usize = 4096;
const HEAD_MAX: usize = 4096;
const MAX_REDIRECTS: u8 = 6;
const DNS_TIMEOUT_SECS: u64 = 10;
const CONNECT_TIMEOUT_SECS: u64 = 15;
const IO_TIMEOUT_SECS: u64 = 30;
/// The whole TLS handshake, including the key exchange maths.
const TLS_TIMEOUT_SECS: u64 = 25;

/// Where the current request is, for the progress screen. Only one request
/// runs at a time.
pub static PHASE: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
pub const PHASE_LOOKUP: u8 = 1;
pub const PHASE_CONNECT: u8 = 2;
pub const PHASE_SECURE: u8 = 3;
pub const PHASE_WAIT: u8 = 4;
pub const PHASE_BODY: u8 = 5;

fn set_phase(p: u8) {
    PHASE.store(p, core::sync::atomic::Ordering::Relaxed);
}

/// Plain words for the progress screen before the first byte arrives.
pub fn phase_text(p: u8) -> &'static str {
    match p {
        PHASE_LOOKUP => "Finding the server",
        PHASE_CONNECT => "Connecting",
        PHASE_SECURE => "Making a secure connection",
        PHASE_WAIT => "Waiting for the server",
        _ => "Starting",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    Memory,
    BadAddress,
    NoInternet,
    Unreachable,
    Secure,
    Timeout,
    Status(u16),
    TooManyRedirects,
    /// 401 with no sign-in saved for this catalog.
    NeedsLogin,
    /// 401 although a sign-in was sent.
    LoginRejected,
    BadReply,
    /// The body callback stopped the transfer (card full, cancelled).
    Stopped,
}

impl NetError {
    /// What went wrong and what to do, in plain words.
    pub fn message(self) -> &'static str {
        match self {
            Self::Memory => "Not enough memory. Go back to Home and try again.",
            Self::BadAddress => "This catalog address is not valid. Check it in CATALOGS.TXT.",
            Self::NoInternet => {
                "The internet could not be reached. Check that your Wi-Fi has internet."
            }
            Self::Unreachable => "The catalog did not answer. It may be down; try again later.",
            Self::Secure => {
                "A secure connection could not be made. The catalog may need a newer connection than the reader supports."
            }
            Self::Timeout => "The catalog took too long to answer. Try again.",
            Self::Status(401) | Self::Status(403) => {
                "The catalog refused the request. It may need an account or block e-readers."
            }
            Self::Status(404) | Self::Status(410) => {
                "The catalog page was not found. It may have moved."
            }
            Self::Status(429) | Self::Status(503) => {
                "The catalog is busy. Wait a minute and try again."
            }
            Self::Status(_) => "The catalog had a problem. Try again later.",
            Self::NeedsLogin => {
                "This catalog needs a sign-in. Add your user name and password on the Catalogs tab of Wi-Fi Transfer."
            }
            Self::LoginRejected => {
                "The catalog did not accept the saved user name or password. Check them on the Catalogs tab of Wi-Fi Transfer."
            }
            Self::TooManyRedirects => {
                "The catalog kept sending the reader elsewhere. Try again later."
            }
            Self::BadReply => "The catalog sent something the reader could not understand.",
            Self::Stopped => "Stopped.",
        }
    }
}

/// Network buffers, allocated once while a catalog is open (about 26 KB).
pub struct NetBuffers {
    tcp_rx: Vec<u8>,
    tcp_tx: Vec<u8>,
    tls_rx: Vec<u8>,
    tls_tx: Vec<u8>,
    head: Vec<u8>,
}

fn zeroed(len: usize) -> Option<Vec<u8>> {
    let mut v = Vec::new();
    v.try_reserve_exact(len).ok()?;
    v.resize(len, 0);
    Some(v)
}

impl NetBuffers {
    pub fn try_new() -> Option<Self> {
        Some(Self {
            tls_rx: zeroed(TLS_RX)?,
            tls_tx: zeroed(TLS_TX)?,
            tcp_rx: zeroed(TCP_RX)?,
            tcp_tx: zeroed(TCP_TX)?,
            head: zeroed(HEAD_MAX)?,
        })
    }
}

/// Hardware RNG. With the radio running it is fed by RF noise, which is
/// what the ESP32 documents as a true random source.
struct HwRng(esp_hal::rng::Rng);

impl rand_core::RngCore for HwRng {
    fn next_u32(&mut self) -> u32 {
        self.0.random()
    }
    fn next_u64(&mut self) -> u64 {
        (u64::from(self.0.random()) << 32) | u64::from(self.0.random())
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        self.0.read(dest);
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand_core::Error> {
        self.0.read(dest);
        Ok(())
    }
}

impl rand_core::CryptoRng for HwRng {}

enum Outcome {
    Done,
    Redirect(String),
}

/// GETs `url`, following redirects, and streams the body to `on_body`.
/// `on_head` sees the final response head first. `on_body` returns false
/// to stop.
pub async fn get(
    stack: Stack<'_>,
    bufs: &mut NetBuffers,
    creds: &[(String, String)],
    url: &str,
    accept: &str,
    on_head: &mut dyn FnMut(&ResponseHead),
    on_body: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(), NetError> {
    let mut current = String::from(url);
    for _ in 0..MAX_REDIRECTS {
        match get_once(stack, bufs, creds, &current, accept, on_head, on_body).await? {
            Outcome::Done => return Ok(()),
            Outcome::Redirect(location) => {
                let next = url::resolve(&current, &location).ok_or(NetError::BadReply)?;
                info!("catalog: redirect -> {}", next);
                current = next;
            }
        }
    }
    Err(NetError::TooManyRedirects)
}

async fn resolve_host(stack: Stack<'_>, host: &str) -> Result<embassy_net::IpAddress, NetError> {
    if let Ok(v4) = host.parse::<core::net::Ipv4Addr>() {
        return Ok(embassy_net::IpAddress::Ipv4(v4));
    }
    match select(
        stack.dns_query(host, DnsQueryType::A),
        Timer::after(Duration::from_secs(DNS_TIMEOUT_SECS)),
    )
    .await
    {
        Either::First(Ok(addrs)) => addrs.first().copied().ok_or(NetError::NoInternet),
        Either::First(Err(e)) => {
            info!("catalog: dns {} failed: {:?}", host, e);
            Err(NetError::NoInternet)
        }
        Either::Second(_) => Err(NetError::NoInternet),
    }
}

async fn get_once(
    stack: Stack<'_>,
    bufs: &mut NetBuffers,
    creds: &[(String, String)],
    url: &str,
    accept: &str,
    on_head: &mut dyn FnMut(&ResponseHead),
    on_body: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<Outcome, NetError> {
    let parts = url::parse(url).ok_or(NetError::BadAddress)?;
    set_phase(PHASE_LOOKUP);
    let ip = resolve_host(stack, parts.host).await?;
    // A sign-in goes only to the host it was saved for, also after a
    // redirect elsewhere.
    let auth = creds
        .iter()
        .find(|(host, _)| host.eq_ignore_ascii_case(parts.host))
        .map(|(_, value)| value.as_str());
    let request = http::build_get_request(&parts, accept, auth);
    info!("catalog: GET {}", url);

    let NetBuffers {
        tcp_rx,
        tcp_tx,
        tls_rx,
        tls_tx,
        head,
    } = bufs;
    let mut socket = TcpSocket::new(stack, tcp_rx, tcp_tx);
    socket.set_timeout(Some(Duration::from_secs(IO_TIMEOUT_SECS)));
    set_phase(PHASE_CONNECT);
    match select(
        socket.connect((ip, parts.port)),
        Timer::after(Duration::from_secs(CONNECT_TIMEOUT_SECS)),
    )
    .await
    {
        Either::First(Ok(())) => {}
        Either::First(Err(e)) => {
            info!("catalog: connect failed: {:?}", e);
            return Err(NetError::Unreachable);
        }
        Either::Second(_) => return Err(NetError::Timeout),
    }

    match parts.scheme {
        Scheme::Http => {
            let result = exchange(&mut socket, request.as_bytes(), head, on_head, on_body).await;
            socket.close();
            let _ = socket.flush().await;
            login_error(result, auth.is_some())
        }
        Scheme::Https => {
            // With the "alloc" feature TlsConfig already offers RSA
            // signatures, which most catalog certificates use.
            let config = TlsConfig::new().with_server_name(parts.host);
            let mut tls: TlsConnection<'_, _, Aes128GcmSha256> =
                TlsConnection::new(socket, tls_rx, tls_tx);
            let provider =
                UnsecureProvider::new::<Aes128GcmSha256>(HwRng(esp_hal::rng::Rng::new()));
            set_phase(PHASE_SECURE);
            info!(
                "catalog: TLS handshake with {}, stack hwm {}K",
                parts.host,
                crate::vaachak_x4::x4_kernel::ui::stack_high_water_mark() / 1024
            );
            match select(
                tls.open(TlsContext::new(&config, provider)),
                Timer::after(Duration::from_secs(TLS_TIMEOUT_SECS)),
            )
            .await
            {
                Either::First(Ok(())) => info!(
                    "catalog: TLS ready, stack hwm {}K, heap {}",
                    crate::vaachak_x4::x4_kernel::ui::stack_high_water_mark() / 1024,
                    esp_alloc::HEAP.stats()
                ),
                Either::First(Err(e)) => {
                    info!("catalog: TLS handshake failed: {:?}", e);
                    return Err(NetError::Secure);
                }
                Either::Second(_) => {
                    info!("catalog: TLS handshake timed out");
                    return Err(NetError::Timeout);
                }
            }
            let result = exchange(&mut tls, request.as_bytes(), head, on_head, on_body).await;
            if let Ok(mut socket) = tls.close().await.map_err(|(s, _)| s) {
                socket.close();
            }
            login_error(result, auth.is_some())
        }
    }
}

fn login_error(result: Result<Outcome, NetError>, sent_auth: bool) -> Result<Outcome, NetError> {
    match result {
        Err(NetError::Status(401)) if sent_auth => Err(NetError::LoginRejected),
        Err(NetError::Status(401)) => Err(NetError::NeedsLogin),
        other => other,
    }
}

async fn exchange<C: Read + Write>(
    conn: &mut C,
    request: &[u8],
    head_buf: &mut [u8],
    on_head: &mut dyn FnMut(&ResponseHead),
    on_body: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<Outcome, NetError> {
    conn.write_all(request)
        .await
        .map_err(|_| NetError::Unreachable)?;
    conn.flush().await.map_err(|_| NetError::Unreachable)?;
    set_phase(PHASE_WAIT);

    // Read until the blank line after the headers.
    let mut filled = 0usize;
    let head_end = loop {
        if filled >= head_buf.len() {
            return Err(NetError::BadReply);
        }
        let n = conn
            .read(&mut head_buf[filled..])
            .await
            .map_err(|_| NetError::Timeout)?;
        if n == 0 {
            return Err(NetError::BadReply);
        }
        let scan_from = filled.saturating_sub(3);
        filled += n;
        if let Some(end) = http::find_head_end(&head_buf[scan_from..filled]) {
            break scan_from + end;
        }
    };
    let head = http::parse_head(&head_buf[..head_end]).ok_or(NetError::BadReply)?;
    info!(
        "catalog: HTTP {} type={} len={:?} chunked={}",
        head.status, head.content_type, head.content_length, head.chunked
    );
    if head.is_redirect() {
        return Ok(Outcome::Redirect(head.location.clone().unwrap_or_default()));
    }
    if head.status != 200 {
        return Err(NetError::Status(head.status));
    }
    on_head(&head);
    set_phase(PHASE_BODY);

    let mut chunked = if head.chunked {
        Some(ChunkedDecoder::new())
    } else {
        None
    };
    let mut remaining = if head.chunked {
        None
    } else {
        head.content_length
    };
    let mut stopped = false;
    let mut deliver = |bytes: &[u8],
                       chunked: &mut Option<ChunkedDecoder>,
                       stopped: &mut bool|
     -> Result<bool, NetError> {
        if *stopped || bytes.is_empty() {
            return Ok(true);
        }
        match chunked {
            Some(dec) => {
                let ok = dec.feed(bytes, &mut |piece| {
                    if !*stopped && !on_body(piece) {
                        *stopped = true;
                    }
                });
                if !ok {
                    return Err(NetError::BadReply);
                }
                Ok(!dec.is_done())
            }
            None => {
                if !on_body(bytes) {
                    *stopped = true;
                }
                Ok(true)
            }
        }
    };

    // Body bytes that arrived with the head. They live in head_buf, so
    // copy them out of the way of the next read first.
    let mut piece = [0u8; 1024];
    let mut leftover_start = head_end;
    while leftover_start < filled {
        let n = (filled - leftover_start).min(piece.len());
        let n = match remaining {
            Some(r) => n.min(r as usize),
            None => n,
        };
        if n == 0 {
            break;
        }
        piece[..n].copy_from_slice(&head_buf[leftover_start..leftover_start + n]);
        leftover_start += n;
        if let Some(r) = remaining.as_mut() {
            *r -= n as u32;
        }
        if !deliver(&piece[..n], &mut chunked, &mut stopped)? {
            return Ok(Outcome::Done);
        }
        if stopped {
            return Err(NetError::Stopped);
        }
    }

    loop {
        if remaining == Some(0) {
            break;
        }
        let want = match remaining {
            Some(r) => (r as usize).min(piece.len()),
            None => piece.len(),
        };
        let n = conn
            .read(&mut piece[..want])
            .await
            .map_err(|_| NetError::Timeout)?;
        if n == 0 {
            // Closed. Fine for "read to end" bodies, short otherwise.
            if remaining.is_some() || chunked.as_ref().is_some_and(|d| !d.is_done()) {
                return Err(NetError::Unreachable);
            }
            break;
        }
        if let Some(r) = remaining.as_mut() {
            *r -= n as u32;
        }
        if !deliver(&piece[..n], &mut chunked, &mut stopped)? {
            break;
        }
        if stopped {
            return Err(NetError::Stopped);
        }
    }
    Ok(Outcome::Done)
}
