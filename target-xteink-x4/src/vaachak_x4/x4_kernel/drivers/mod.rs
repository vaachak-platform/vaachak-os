// hardware drivers: chip-level and protocol-level, board-independent

pub mod battery;
#[cfg(feature = "board-sticky")]
pub mod gt911;
pub mod input;
pub mod sdcard;
pub mod ssd1677;
pub mod storage;
pub mod strip;
pub mod touch;
