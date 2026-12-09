//! Plain C-ABI wrapper around `prepared_txt_real_vfnt::prepare_cache` for the browser.
//!
//! The page copies inputs into memory from `vx_alloc`, calls `vx_prepare`, then reads
//! `vx_result_ptr`/`vx_result_len`. On success the result is a small archive:
//!
//! ```text
//! "VXC1" u32 file_count
//!   repeat: u16 name_len, name bytes, u32 data_len, data bytes
//! u32 summary_len, summary bytes (book_id=... and key=value build stats)
//! ```
//!
//! On failure `vx_prepare` returns 1 and the result is a UTF-8 error message.
//! All integers are little-endian. No wasm-bindgen is needed.

use prepared_txt_real_vfnt::{prepare_cache, FontData, Options};
use std::cell::RefCell;

thread_local! {
    static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Allocate `len` bytes for the page to fill. Free with `vx_free`.
#[no_mangle]
pub extern "C" fn vx_alloc(len: usize) -> *mut u8 {
    let mut buf = Vec::<u8>::with_capacity(len.max(1));
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must come from one `vx_alloc` call.
#[no_mangle]
pub unsafe extern "C" fn vx_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        drop(Vec::from_raw_parts(ptr, 0, len.max(1)));
    }
}

#[no_mangle]
pub extern "C" fn vx_result_ptr() -> *const u8 {
    RESULT.with(|r| r.borrow().as_ptr())
}

#[no_mangle]
pub extern "C" fn vx_result_len() -> usize {
    RESULT.with(|r| r.borrow().len())
}

/// Release the last result buffer.
#[no_mangle]
pub extern "C" fn vx_result_clear() {
    RESULT.with(|r| *r.borrow_mut() = Vec::new());
}

/// Build a cache. `opts` is UTF-8 `key=value` lines using the CLI option names
/// without dashes (`device-path`, `title`, `latin-size`, ...). Pass `guj_len = 0`
/// when there is no Gujarati font. Returns 0 on success, 1 on error.
///
/// # Safety
/// Every pointer must reference `len` initialized bytes in this module's memory.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn vx_prepare(
    text_ptr: *const u8,
    text_len: usize,
    latin_ptr: *const u8,
    latin_len: usize,
    deva_ptr: *const u8,
    deva_len: usize,
    guj_ptr: *const u8,
    guj_len: usize,
    opts_ptr: *const u8,
    opts_len: usize,
) -> u32 {
    let text = std::slice::from_raw_parts(text_ptr, text_len);
    let latin = std::slice::from_raw_parts(latin_ptr, latin_len);
    let deva = std::slice::from_raw_parts(deva_ptr, deva_len);
    let guj = if guj_len == 0 {
        None
    } else {
        Some(std::slice::from_raw_parts(guj_ptr, guj_len))
    };
    let opts = std::slice::from_raw_parts(opts_ptr, opts_len);
    let (status, out) = match run(text, latin, deva, guj, opts) {
        Ok(out) => (0, out),
        Err(err) => (1, err.into_bytes()),
    };
    RESULT.with(|r| *r.borrow_mut() = out);
    status
}

fn run(
    text: &[u8],
    latin: &[u8],
    devanagari: &[u8],
    gujarati: Option<&[u8]>,
    opts: &[u8],
) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(text).map_err(|err| format!("read book as UTF-8: {err}"))?;
    let opts = std::str::from_utf8(opts).map_err(|_| "options are not UTF-8".to_string())?;
    let options = parse_options(opts)?;
    let prepared = prepare_cache(
        text,
        &FontData {
            latin,
            devanagari,
            gujarati,
        },
        &options,
    )?;

    let mut out = Vec::new();
    out.extend_from_slice(b"VXC1");
    out.extend_from_slice(&(prepared.files.len() as u32).to_le_bytes());
    for (name, data) in &prepared.files {
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
    }
    let summary = format!("book_id={}\n{}", prepared.book_id, prepared.summary_lines());
    out.extend_from_slice(&(summary.len() as u32).to_le_bytes());
    out.extend_from_slice(summary.as_bytes());
    Ok(out)
}

fn parse_options(opts: &str) -> Result<Options, String> {
    let mut options = Options {
        device_path: String::new(),
        title: "Prepared TXT Smoke".to_string(),
        latin_size: 18.0,
        devanagari_size: 22.0,
        gujarati_size: 22.0,
        line_height: None,
        page_width: 464,
        page_height: 730,
        margin_x: 0,
        margin_y: 4,
    };
    for line in opts.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let bad = || format!("invalid --{key}: {value}");
        match key {
            "device-path" => options.device_path = value.to_string(),
            "title" => options.title = value.to_string(),
            "latin-size" => options.latin_size = value.parse().map_err(|_| bad())?,
            "devanagari-size" => options.devanagari_size = value.parse().map_err(|_| bad())?,
            "gujarati-size" => options.gujarati_size = value.parse().map_err(|_| bad())?,
            "line-height" => options.line_height = Some(value.parse().map_err(|_| bad())?),
            "page-width" => options.page_width = value.parse().map_err(|_| bad())?,
            "page-height" => options.page_height = value.parse().map_err(|_| bad())?,
            "margin-x" => options.margin_x = value.parse().map_err(|_| bad())?,
            "margin-y" => options.margin_y = value.parse().map_err(|_| bad())?,
            _ => return Err(format!("unknown option: {key}")),
        }
    }
    if options.device_path.is_empty() {
        return Err("missing required argument --device-path".to_string());
    }
    Ok(options)
}
