// static facts about the board the firmware was built for, shown in
// Settings > About and the boot console and used by board-neutral code

#[cfg(feature = "board-x4")]
mod values {
    pub const DEVICE_NAME: &str = "Xteink X4";
    pub const BOARD_ID: &str = "x4";
    pub const MCU: &str = "esp32c3 rv32imc 160mhz";
    pub const BUILD_LABEL: &str = "riscv32 release";
    pub const HAS_TOUCH: bool = false;
    // The X4 panel is the reference orientation for the SSD1677 driver.
    pub const PANEL_ROTATE_180: bool = false;
}

#[cfg(feature = "board-sticky")]
mod values {
    pub const DEVICE_NAME: &str = "reTerminal Sticky";
    pub const BOARD_ID: &str = "sticky";
    pub const MCU: &str = "esp32s3 xtensa 240mhz";
    pub const BUILD_LABEL: &str = "xtensa release";
    pub const HAS_TOUCH: bool = true;
    // Sticky's SSD1677 is wired with the source (X) direction mirrored and
    // the gates (Y) not reversed, the opposite of the X4: an X4-addressed
    // frame shows rotated by 180 degrees, so the driver adds a half turn.
    pub const PANEL_ROTATE_180: bool = true;
}

#[cfg(not(any(feature = "board-x4", feature = "board-sticky")))]
mod values {
    pub const DEVICE_NAME: &str = "host";
    pub const BOARD_ID: &str = "host";
    pub const MCU: &str = "host";
    pub const BUILD_LABEL: &str = "host";
    pub const HAS_TOUCH: bool = false;
    pub const PANEL_ROTATE_180: bool = false;
}

pub use values::*;
