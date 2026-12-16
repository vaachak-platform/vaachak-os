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

use prepared_txt_real_vfnt::{prepare_cache, FontData, Options, Script, SCRIPTS};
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

/// Build a cache. `fonts` packs one record per script font: `u8 font_id`
/// (1 Latin, 2 Devanagari, 3 Gujarati, 4 Bengali, 5 Gurmukhi, 6 Odia, 7 Tamil,
/// 8 Telugu, 9 Kannada, 10 Malayalam, 11 Ol Chiki, 12 Meetei Mayek), `u32 len`, bytes.
/// `opts` is UTF-8 `key=value` lines using the CLI option names without dashes
/// (`device-path`, `title`, `latin-size`, `tamil-size`, ...). Returns 0 on success, 1 on error.
///
/// # Safety
/// Every pointer must reference `len` initialized bytes in this module's memory.
#[no_mangle]
pub unsafe extern "C" fn vx_prepare(
    text_ptr: *const u8,
    text_len: usize,
    fonts_ptr: *const u8,
    fonts_len: usize,
    opts_ptr: *const u8,
    opts_len: usize,
) -> u32 {
    let text = std::slice::from_raw_parts(text_ptr, text_len);
    let fonts = std::slice::from_raw_parts(fonts_ptr, fonts_len);
    let opts = std::slice::from_raw_parts(opts_ptr, opts_len);
    let (status, out) = match run(text, fonts, opts) {
        Ok(out) => (0, out),
        Err(err) => (1, err.into_bytes()),
    };
    RESULT.with(|r| *r.borrow_mut() = out);
    status
}

fn parse_fonts(mut blob: &[u8]) -> Result<FontData<'_>, String> {
    let mut fonts = FontData::default();
    while !blob.is_empty() {
        if blob.len() < 5 {
            return Err("font list is truncated".to_string());
        }
        let font_id = u32::from(blob[0]);
        let len = u32::from_le_bytes([blob[1], blob[2], blob[3], blob[4]]) as usize;
        let data = blob
            .get(5..5 + len)
            .ok_or_else(|| "font list is truncated".to_string())?;
        let script =
            Script::from_font_id(font_id).ok_or_else(|| format!("unknown font id {font_id}"))?;
        fonts.set(script, data);
        blob = &blob[5 + len..];
    }
    Ok(fonts)
}

fn run(text: &[u8], fonts: &[u8], opts: &[u8]) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(text).map_err(|err| format!("read book as UTF-8: {err}"))?;
    let opts = std::str::from_utf8(opts).map_err(|_| "options are not UTF-8".to_string())?;
    let options = parse_options(opts)?;
    let fonts = parse_fonts(fonts)?;
    let prepared = prepare_cache(text, &fonts, &options)?;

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
    let mut options = Options::new(String::new());
    for line in opts.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let bad = || format!("invalid --{key}: {value}");
        match key {
            "device-path" => options.device_path = value.to_string(),
            "title" => options.title = value.to_string(),
            "line-height" => options.line_height = Some(value.parse().map_err(|_| bad())?),
            "page-width" => options.page_width = value.parse().map_err(|_| bad())?,
            "page-height" => options.page_height = value.parse().map_err(|_| bad())?,
            "margin-x" => options.margin_x = value.parse().map_err(|_| bad())?,
            "margin-y" => options.margin_y = value.parse().map_err(|_| bad())?,
            "word-wrap" => options.word_wrap = matches!(value, "1" | "true" | "yes"),
            _ => {
                let script = SCRIPTS
                    .into_iter()
                    .find(|s| key.strip_suffix("-size") == Some(s.key()))
                    .ok_or_else(|| format!("unknown option: {key}"))?;
                options.sizes[script.index()] = value.parse().map_err(|_| bad())?;
            }
        }
    }
    if options.device_path.is_empty() {
        return Err("missing required argument --device-path".to_string());
    }
    Ok(options)
}
