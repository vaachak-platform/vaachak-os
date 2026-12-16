// static facts about the board the firmware was built for, shown in
// Settings > About and the boot console and used by board-neutral code

#[cfg(feature = "board-x4")]
mod values {
    pub const DEVICE_NAME: &str = "Xteink X4";
    pub const BOARD_ID: &str = "x4";
    pub const MCU: &str = "esp32c3 rv32imc 160mhz";
    pub const BUILD_LABEL: &str = "riscv32 release";
}

#[cfg(not(feature = "board-x4"))]
mod values {
    pub const DEVICE_NAME: &str = "host";
    pub const BOARD_ID: &str = "host";
    pub const MCU: &str = "host";
    pub const BUILD_LABEL: &str = "host";
}

pub use values::*;
