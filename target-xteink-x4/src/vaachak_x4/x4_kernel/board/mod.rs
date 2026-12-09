// board support: one firmware, two boards, picked by cargo feature
//
//   board-x4      Xteink X4                (ESP32-C3, SSD1677 800x480, ADC button ladders)
//   board-sticky  Seeed reTerminal Sticky  (ESP32-S3, SSD1677 800x480, 3 buttons, touch)
//
// Both boards drive the same SSD1677 panel size and keep the microSD card
// on the panel's SPI bus, so everything above this module (kernel, apps,
// reader, Wi-Fi, Lua) is shared. Each board file exports the same names:
// Board, InputHw, Epd, SdSpiDevice, SPI_BUS_REF, SD_CS_SLEEP,
// power_button_is_low, read_buttons, read_battery_adc_mv, speed_up_spi,
// early_init and enter_deep_sleep.

pub mod action;
pub mod battery;
pub mod button;
pub mod layout;
pub mod profile;

#[cfg(all(feature = "board-x4", feature = "board-sticky"))]
compile_error!("enable only one of the board-x4 and board-sticky features");

#[cfg(not(any(feature = "board-x4", feature = "board-sticky")))]
compile_error!("enable one of the board-x4 or board-sticky features");

#[cfg(feature = "board-x4")]
pub mod raw_gpio;
#[cfg(feature = "board-x4")]
mod x4;
#[cfg(feature = "board-x4")]
pub use x4::*;

#[cfg(feature = "board-sticky")]
mod sticky;
#[cfg(feature = "board-sticky")]
pub use sticky::*;

pub use crate::vaachak_x4::x4_kernel::drivers::sdcard::{SdStorage, SyncSdCard};
pub use crate::vaachak_x4::x4_kernel::drivers::ssd1677::{
    DisplayDriver, HEIGHT, SPI_FREQ_MHZ, WIDTH,
};

// logical screen size (portrait mode via a 90/270-degree rotation of the 800x480 panel)
pub const SCREEN_W: u16 = HEIGHT; // 480
pub const SCREEN_H: u16 = WIDTH; // 800
