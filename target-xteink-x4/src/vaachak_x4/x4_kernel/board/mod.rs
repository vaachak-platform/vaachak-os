// board support for the Xteink X4 (ESP32-C3, SSD1677 800x480, ADC button
// ladders), behind the board-x4 cargo feature
//
// The microSD card shares the panel's SPI bus. The board file exports:
// Board, InputHw, Epd, SdSpiDevice, SPI_BUS_REF, SD_CS_SLEEP,
// power_button_is_low, read_buttons, read_battery_adc_mv, speed_up_spi and
// enter_deep_sleep.

pub mod action;
pub mod battery;
pub mod button;
pub mod layout;
pub mod profile;

#[cfg(not(feature = "board-x4"))]
compile_error!("enable the board-x4 feature");

#[cfg(feature = "board-x4")]
pub mod raw_gpio;
#[cfg(feature = "board-x4")]
mod x4;
#[cfg(feature = "board-x4")]
pub use x4::*;

pub use crate::vaachak_x4::x4_kernel::drivers::sdcard::{SdStorage, SyncSdCard};
pub use crate::vaachak_x4::x4_kernel::drivers::ssd1677::{
    DisplayDriver, HEIGHT, SPI_FREQ_MHZ, WIDTH,
};

// logical screen size (portrait mode via a 90/270-degree rotation of the 800x480 panel)
pub const SCREEN_W: u16 = HEIGHT; // 480
pub const SCREEN_H: u16 = WIDTH; // 800
