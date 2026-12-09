// screenshots: redraw the current screen window by window into a 1-bit BMP
//
// There is no framebuffer to copy, so the screen is drawn again, one
// 40-row band at a time, into the shared strip buffer and each band is
// copied out as BMP rows. BMP stores rows bottom-up, so the bands are
// drawn from the bottom of the screen to the top and the file is
// written strictly front to back (no seeking).
//
// Two destinations:
//   Sd   /VAACHAK/SHOTS/SHOTnnnn.BMP (Power + Down, or `shot` over USB)
//   Usb  base64 lines on the USB serial port (`shot usb`), read by
//        tools/x4_screenshot.py so documentation shots never touch the card
//
// Requests arrive through SCREENSHOT_REQUEST from the input path or the
// USB command task; the scheduler takes them between renders, while the
// EPD is idle and the SPI bus is free for SD writes.

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;

use crate::vaachak_x4::x4_kernel::drivers::sdcard::SdStorage;
use crate::vaachak_x4::x4_kernel::drivers::ssd1677::Rotation;
use crate::vaachak_x4::x4_kernel::drivers::storage;
use crate::vaachak_x4::x4_kernel::drivers::strip::StripBuffer;

pub const SHOTS_PARENT_DIR: &str = "VAACHAK";
pub const SHOTS_DIR: &str = "SHOTS";

// logical rows drawn per pass; divides both 480 and 800, and a band of
// the 800-wide landscape screen exactly fills the 4000-byte strip buffer
const BAND_ROWS: u16 = 40;
// BMP rows buffered before each write (8 x 100 bytes at most)
const ROWS_PER_WRITE: usize = 8;
const MAX_ROW_BYTES: usize = 100;
const BMP_HEADER_LEN: usize = 62;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotTarget {
    Sd,
    Usb,
}

pub static SCREENSHOT_REQUEST: Signal<CriticalSectionRawMutex, ShotTarget> = Signal::new();

pub fn request(target: ShotTarget) {
    SCREENSHOT_REQUEST.signal(target);
}

pub const fn logical_size(rotation: Rotation) -> (u16, u16) {
    use crate::vaachak_x4::x4_kernel::drivers::ssd1677::{HEIGHT, WIDTH};
    match rotation {
        Rotation::Deg0 | Rotation::Deg180 => (WIDTH, HEIGHT),
        Rotation::Deg90 | Rotation::Deg270 => (HEIGHT, WIDTH),
    }
}

const fn row_bytes(width: u16) -> usize {
    // 1 bpp, each row padded to 4 bytes
    (width as usize).div_ceil(32) * 4
}

pub const fn bmp_file_len(width: u16, height: u16) -> u32 {
    (BMP_HEADER_LEN + row_bytes(width) * height as usize) as u32
}

fn bmp_header(width: u16, height: u16) -> [u8; BMP_HEADER_LEN] {
    let mut h = [0u8; BMP_HEADER_LEN];
    let image_len = (row_bytes(width) * height as usize) as u32;
    let file_len = bmp_file_len(width, height);

    h[0] = b'B';
    h[1] = b'M';
    h[2..6].copy_from_slice(&file_len.to_le_bytes());
    h[10..14].copy_from_slice(&(BMP_HEADER_LEN as u32).to_le_bytes());
    // BITMAPINFOHEADER
    h[14..18].copy_from_slice(&40u32.to_le_bytes());
    h[18..22].copy_from_slice(&(width as i32).to_le_bytes());
    h[22..26].copy_from_slice(&(height as i32).to_le_bytes()); // bottom-up
    h[26..28].copy_from_slice(&1u16.to_le_bytes()); // planes
    h[28..30].copy_from_slice(&1u16.to_le_bytes()); // bits per pixel
    h[34..38].copy_from_slice(&image_len.to_le_bytes());
    h[38..42].copy_from_slice(&2835u32.to_le_bytes()); // 72 dpi
    h[42..46].copy_from_slice(&2835u32.to_le_bytes());
    h[46..50].copy_from_slice(&2u32.to_le_bytes()); // colours used
    // palette: index 0 black, index 1 white (matches the strip: 1 = white)
    h[54..58].copy_from_slice(&[0, 0, 0, 0]);
    h[58..62].copy_from_slice(&[0xFF, 0xFF, 0xFF, 0]);
    h
}

// Draw the screen band by band and hand the BMP bytes to `sink` in order.
// `panel_rotation` is what the strip draws with; `transform` maps a logical
// rect to the panel-RAM window for it (DisplayDriver::transform_region).
pub fn capture<D, T, S, E>(
    strip: &mut StripBuffer,
    logical_rotation: Rotation,
    panel_rotation: Rotation,
    transform: T,
    draw: &D,
    sink: &mut S,
) -> Result<(), E>
where
    D: Fn(&mut StripBuffer),
    T: Fn(u16, u16, u16, u16) -> (u16, u16, u16, u16),
    S: FnMut(&[u8]) -> Result<(), E>,
{
    let (width, height) = logical_size(logical_rotation);
    let rb = row_bytes(width);

    sink(&bmp_header(width, height))?;

    let mut out = [0u8; MAX_ROW_BYTES * ROWS_PER_WRITE];
    let mut filled = 0usize;
    let bands = height / BAND_ROWS;

    for band in (0..bands).rev() {
        let y0 = band * BAND_ROWS;
        let (px, py, pw, ph) = transform(0, y0, width, BAND_ROWS);
        strip.begin_window(panel_rotation, px, py, pw, ph);
        draw(strip);

        for ly in (y0..y0 + BAND_ROWS).rev() {
            let row = &mut out[filled..filled + rb];
            row.fill(0xFF);
            for lx in 0..width {
                if strip.logical_pixel_is_black(lx, ly) {
                    row[(lx / 8) as usize] &= !(0x80 >> (lx % 8));
                }
            }
            filled += rb;
            if filled + rb > out.len() {
                sink(&out[..filled])?;
                filled = 0;
            }
        }
    }

    if filled > 0 {
        sink(&out[..filled])?;
    }
    Ok(())
}

// first free SHOTnnnn.BMP at or after `start`
pub fn next_free_name(sd: &SdStorage, start: u16) -> Option<(u16, [u8; 12])> {
    let mut n = start.max(1);
    while n <= 9999 {
        let name = shot_name(n);
        let s = core::str::from_utf8(&name).unwrap_or("SHOT0000.BMP");
        if storage::file_size_in_subdir(sd, SHOTS_PARENT_DIR, SHOTS_DIR, s).is_err() {
            return Some((n, name));
        }
        n += 1;
    }
    None
}

pub fn shot_name(n: u16) -> [u8; 12] {
    let mut name = *b"SHOT0000.BMP";
    let mut v = n;
    for i in (4..8).rev() {
        name[i] = b'0' + (v % 10) as u8;
        v /= 10;
    }
    name
}

// ---------------------------------------------------------------- USB sink

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
// input bytes per printed line (76 base64 chars)
pub const USB_LINE_BYTES: usize = 57;

pub fn base64_encode(input: &[u8], out: &mut [u8]) -> usize {
    let mut o = 0;
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let v = (b0 << 16) | (b1 << 8) | b2;
        out[o] = B64[(v >> 18) as usize & 63];
        out[o + 1] = B64[(v >> 12) as usize & 63];
        out[o + 2] = if chunk.len() > 1 {
            B64[(v >> 6) as usize & 63]
        } else {
            b'='
        };
        out[o + 3] = if chunk.len() > 2 {
            B64[v as usize & 63]
        } else {
            b'='
        };
        o += 4;
    }
    o
}

// Collects bytes into 57-byte lines and prints each as `SHOT:<base64>`,
// one println per line so log output can't split a line. A running sum
// lets the host check it got every byte.
pub struct UsbShotWriter {
    line: [u8; USB_LINE_BYTES],
    len: usize,
    pub total: u32,
    pub sum: u32,
}

impl UsbShotWriter {
    pub const fn new() -> Self {
        Self {
            line: [0; USB_LINE_BYTES],
            len: 0,
            total: 0,
            sum: 0,
        }
    }

    pub fn write(&mut self, mut data: &[u8]) {
        for &b in data {
            self.sum = self.sum.wrapping_add(b as u32);
        }
        self.total = self.total.wrapping_add(data.len() as u32);
        while !data.is_empty() {
            let take = (USB_LINE_BYTES - self.len).min(data.len());
            self.line[self.len..self.len + take].copy_from_slice(&data[..take]);
            self.len += take;
            data = &data[take..];
            if self.len == USB_LINE_BYTES {
                self.flush_line();
            }
        }
    }

    pub fn finish(&mut self) {
        if self.len > 0 {
            self.flush_line();
        }
    }

    fn flush_line(&mut self) {
        let mut enc = [0u8; USB_LINE_BYTES / 3 * 4];
        let n = base64_encode(&self.line[..self.len], &mut enc);
        let s = core::str::from_utf8(&enc[..n]).unwrap_or("");
        esp_println::println!("SHOT:{}", s);
        self.len = 0;
    }
}

impl Default for UsbShotWriter {
    fn default() -> Self {
        Self::new()
    }
}
