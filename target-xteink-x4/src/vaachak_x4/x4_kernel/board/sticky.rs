// board support for the Seeed reTerminal Sticky
// (ESP32-S3R8, 8 MB octal PSRAM, 32 MB flash, 3.97" SSD1677 800x480)
//
// Pin map from Seeed's open-source examples, as collected by Sticky OS
// (github.com/Sticky-OS/sticky-os, firmware/sticky-os/pins.h, MIT).
//
// Differences from the X4 that this file absorbs:
//   * a power latch (GPIO45 + GPIO46) must be driven high at boot or the
//     board switches itself off on battery, and held through deep sleep
//   * the panel and the microSD card have their own power switches
//   * three active-low GPIO buttons instead of two ADC ladders
//   * battery voltage comes from a BQ27220 fuel gauge over I2C
//   * deep sleep wakes on the OK button through EXT1
//   * a GT911 touch panel (I2C0 on GPIO2/3, INT 21, RST 41, EN 42), polled
//     by the input task; deep sleep powers it off again

use core::cell::RefCell;

use critical_section::Mutex;
use embedded_hal_bus::spi::CriticalSectionDevice;
use esp_hal::{
    Blocking,
    delay::Delay,
    dma::{DmaRxBuf, DmaTxBuf},
    gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull},
    i2c::master::{Config as I2cConfig, I2c},
    peripherals::Peripherals,
    spi,
    time::Rate,
};
use log::{info, warn};
use static_cell::StaticCell;

use super::button::Button;
use super::{DisplayDriver, SPI_FREQ_MHZ, SdStorage, SyncSdCard};
use crate::vaachak_x4::x4_kernel::drivers::gt911::Gt911;
use crate::vaachak_x4::x4_kernel::drivers::touch::{PANEL_H, PANEL_W, TouchPoint, TouchSample};
use crate::vaachak_x4::x4_kernel::kernel::timing;

// GPIO numbers, for logs and the pad-hold masks
pub mod pins {
    pub const POWER_HOLD: u8 = 45;
    pub const POWER_LOCK: u8 = 46;
    pub const BTN_OK: u8 = 4;
    pub const BTN_UP: u8 = 5;
    pub const BTN_DOWN: u8 = 6;
    pub const BAT_CHG_EN: u8 = 39; // BQ25616 charge enable, active low
    pub const SENSOR_SCL: u8 = 0;
    pub const SENSOR_SDA: u8 = 1;
    pub const EPD_MOSI: u8 = 14;
    pub const EPD_CLK: u8 = 13;
    pub const SPI_MISO: u8 = 12; // only the SD card drives it
    pub const EPD_CS: u8 = 15;
    pub const EPD_DC: u8 = 16;
    pub const EPD_RST: u8 = 17;
    pub const EPD_BUSY: u8 = 18;
    pub const EPD_EN: u8 = 47;
    pub const SD_CS: u8 = 8;
    pub const SD_EN: u8 = 10;
    pub const TOUCH_SDA: u8 = 2;
    pub const TOUCH_SCL: u8 = 3;
    pub const TOUCH_INT: u8 = 21;
    pub const TOUCH_EN: u8 = 42;
    pub const TOUCH_RST: u8 = 41;
    pub const BUZZER: u8 = 48;
    pub const MIC_EN: u8 = 38;
}

// BQ27220 fuel gauge on the sensor bus
const BQ27220_ADDR: u8 = 0x55;
const BQ27220_VOLTAGE: u8 = 0x08; // mV, little endian

pub type SpiBus = spi::master::SpiDmaBus<'static, Blocking>;
pub type SharedSpiDevice = CriticalSectionDevice<'static, SpiBus, Output<'static>, Delay>;
pub type SdCsPin = Output<'static>;
pub type SdSpiDevice = CriticalSectionDevice<'static, SpiBus, SdCsPin, Delay>;
pub type Epd = DisplayDriver<SharedSpiDevice, Output<'static>, Output<'static>, Input<'static>>;

static SPI_BUS: StaticCell<Mutex<RefCell<SpiBus>>> = StaticCell::new();

// cached ref to the SPI bus mutex; the scheduler sends the SD card CMD0
// through it before deep sleep
pub(crate) static SPI_BUS_REF: Mutex<core::cell::Cell<Option<&'static Mutex<RefCell<SpiBus>>>>> =
    Mutex::new(core::cell::Cell::new(None));

// second handle to the SD chip select, used only by sd_card_sleep after
// all normal SD I/O has stopped
pub(crate) static SD_CS_SLEEP: Mutex<RefCell<Option<SdCsPin>>> = Mutex::new(RefCell::new(None));

// a second reader of the OK button, so the scheduler can wait for it to
// be let go before sleeping (it is the wake pin: held, it wakes at once)
static OK_BTN: Mutex<RefCell<Option<Input<'static>>>> = Mutex::new(RefCell::new(None));

// The Sticky has no power key. The OK button is the deep-sleep wake pin,
// so "power button" means OK for the sleep path.
pub fn power_button_is_low() -> bool {
    critical_section::with(|cs| {
        OK_BTN
            .borrow_ref_mut(cs)
            .as_mut()
            .map(|btn| btn.is_low())
            .unwrap_or(false)
    })
}

pub struct InputHw {
    pub ok: Input<'static>,
    pub up: Input<'static>,
    pub down: Input<'static>,
    pub gauge: Option<I2c<'static, Blocking>>,
    pub touch: Option<Gt911>,
}

pub struct DisplayHw {
    pub epd: Epd,
}

pub struct StorageHw {
    // sd card, initialised at 400 kHz before EPD touches the bus
    pub sd_card: Option<SyncSdCard>,
}

pub struct Board {
    pub input: InputHw,
    pub display: DisplayHw,
    pub storage: StorageHw,
}

// ---------------------------------------------------------------- pad hold

// ESP32-S3 pad hold: GPIO0..21 are RTC pads (RTC_CNTL_PAD_HOLD, bit =
// GPIO number); GPIO22..48 are digital pads (RTC_CNTL_DIG_PAD_HOLD, bit =
// GPIO - 21), per ESP-IDF's soc/esp32s3/gpio_periph.c GPIO_HOLD_MASK.
fn hold_masks(gpios: &[u8]) -> (u32, u32) {
    let mut rtc = 0u32;
    let mut dig = 0u32;
    for &g in gpios {
        if g <= 21 {
            rtc |= 1 << g;
        } else {
            dig |= 1 << (g - 21);
        }
    }
    (rtc, dig)
}

const HELD_PINS: &[u8] = &[
    pins::POWER_HOLD,
    pins::POWER_LOCK,
    pins::BAT_CHG_EN,
    pins::EPD_EN,
    pins::TOUCH_EN,
    pins::TOUCH_RST,
    pins::SD_EN,
    pins::BUZZER,
    pins::EPD_RST,
    pins::EPD_DC,
    pins::EPD_CS,
    pins::MIC_EN,
];

fn set_pad_hold(gpios: &[u8], enable: bool) {
    let (rtc, dig) = hold_masks(gpios);
    let rtc_cntl = esp_hal::peripherals::LPWR::regs();
    // safety: both registers are plain bitmasks with no reserved bits in
    // the positions written here
    rtc_cntl.pad_hold().modify(|r, w| unsafe {
        w.bits(if enable {
            r.bits() | rtc
        } else {
            r.bits() & !rtc
        })
    });
    rtc_cntl.dig_pad_hold().modify(|r, w| unsafe {
        w.bits(if enable {
            r.bits() | dig
        } else {
            r.bits() & !dig
        })
    });
}

fn drive(pin: impl esp_hal::gpio::OutputPin + 'static, level: Level) {
    // the driver has no Drop: the pin keeps its level after this returns
    let _ = Output::new(pin, level, OutputConfig::default());
}

// ---------------------------------------------------------------- boot

// Called right after esp_hal::init. Loads the power-latch levels first,
// then lets go of any pad holds left by deep sleep, as Sticky OS does.
pub fn early_init(p: &Peripherals) {
    use esp_hal::gpio::{RtcFunction, RtcPin};

    // safety: these pins are used only here and in enter_deep_sleep
    drive(unsafe { p.GPIO45.clone_unchecked() }, Level::High);
    drive(unsafe { p.GPIO46.clone_unchecked() }, Level::High);
    // charger enable is active low; nothing else drives it, and left
    // floating the board sees USB power but never charges
    drive(unsafe { p.GPIO39.clone_unchecked() }, Level::Low);

    set_pad_hold(HELD_PINS, false);
    let rtc_cntl = esp_hal::peripherals::LPWR::regs();
    rtc_cntl.dig_iso().modify(|_, w| {
        w.dg_pad_autohold_en().clear_bit();
        w.clr_dg_pad_autohold().set_bit()
    });

    // EXT1 wake leaves the OK pad routed to the RTC mux: give it back
    // to the digital GPIO matrix before Board::init reads it
    // safety: GPIO4 is configured again in Board::init
    unsafe { p.GPIO4.clone_unchecked() }.rtc_set_config(true, false, RtcFunction::Rtc);

    info!("sticky: power latched (GPIO45/46 high), pad holds released");
}

impl Board {
    pub fn init(p: Peripherals) -> Self {
        let input = Self::init_input(&p);
        let (display, storage) = Self::init_spi_peripherals(p);
        Board {
            input,
            display,
            storage,
        }
    }

    // gpio / peripheral ownership:
    //
    // init_input (clone_unchecked)     init_spi_peripherals (move)
    // ---                              ---
    // GPIO4   OK button                GPIO8   SD CS
    // GPIO5   UP button                GPIO10  SD power enable
    // GPIO6   DOWN button              GPIO12  SPI MISO
    // GPIO0   sensor I2C SCL           GPIO13  SPI SCK
    // GPIO1   sensor I2C SDA           GPIO14  SPI MOSI
    // I2C1                             GPIO15  EPD CS
    // GPIO2/3 touch I2C (I2C0)
    // GPIO21  touch INT
    // GPIO41  touch RST
    // GPIO42  touch power enable
    //                                  GPIO16  EPD DC
    // early_init: GPIO4/39/45/46       GPIO17  EPD RST
    //                                  GPIO18  EPD BUSY
    //                                  GPIO47  EPD power enable
    //                                  SPI2, DMA_CH0
    fn init_input(p: &Peripherals) -> InputHw {
        let cfg = InputConfig::default().with_pull(Pull::Up);

        // Safety: GPIO4/5/6 are used only for buttons (GPIO4 also by the
        // OK_BTN reader below and by enter_deep_sleep after all input stops).
        let ok = Input::new(unsafe { p.GPIO4.clone_unchecked() }, cfg);
        let up = Input::new(unsafe { p.GPIO5.clone_unchecked() }, cfg);
        let down = Input::new(unsafe { p.GPIO6.clone_unchecked() }, cfg);

        let ok_reader = Input::new(unsafe { p.GPIO4.clone_unchecked() }, cfg);
        critical_section::with(|cs| {
            OK_BTN.borrow_ref_mut(cs).replace(ok_reader);
        });

        // GPIO0 is a strapping pin: the bus is only set up now, after boot.
        // Safety: I2C1 and GPIO0/1 are used only for the sensor bus.
        let gauge = I2c::new(
            unsafe { p.I2C1.clone_unchecked() },
            I2cConfig::default().with_frequency(Rate::from_khz(100)),
        )
        .map(|i2c| {
            i2c.with_sda(unsafe { p.GPIO1.clone_unchecked() })
                .with_scl(unsafe { p.GPIO0.clone_unchecked() })
        })
        .ok();
        if gauge.is_none() {
            warn!("sticky: sensor I2C init failed; battery level unavailable");
        }

        info!("sticky: buttons OK=GPIO4 UP=GPIO5 DOWN=GPIO6, gauge BQ27220@0x55");

        let touch = Self::init_touch(p);

        InputHw {
            ok,
            up,
            down,
            gauge,
            touch,
        }
    }

    // Powers the GT911 and resets it with INT held low, which selects I2C
    // address 0x5D, then probes it. Seeed's pin list names GPIO2/3 without
    // saying which is SDA, so both ways round are tried.
    fn init_touch(p: &Peripherals) -> Option<Gt911> {
        let delay = Delay::new();
        // safety: GPIO21/41/42 are used only here and, after all input
        // stops, by enter_deep_sleep
        drive(unsafe { p.GPIO42.clone_unchecked() }, Level::High);
        let mut rst = Output::new(
            unsafe { p.GPIO41.clone_unchecked() },
            Level::Low,
            OutputConfig::default(),
        );
        let mut int = Output::new(
            unsafe { p.GPIO21.clone_unchecked() },
            Level::Low,
            OutputConfig::default(),
        );
        delay.delay_millis(10);
        rst.set_high();
        delay.delay_millis(55);
        int.set_low();
        // let INT float again: the chip drives it from now on
        let _int = Input::new(
            unsafe { p.GPIO21.clone_unchecked() },
            InputConfig::default().with_pull(Pull::None),
        );
        delay.delay_millis(50);

        let cfg = I2cConfig::default().with_frequency(Rate::from_khz(400));
        for swapped in [false, true] {
            // safety: I2C0 and GPIO2/3 are used only for the touch bus;
            // a failed probe drops its bus before the next is made
            let Ok(bus) = I2c::new(unsafe { p.I2C0.clone_unchecked() }, cfg) else {
                break;
            };
            let bus = if swapped {
                bus.with_sda(unsafe { p.GPIO3.clone_unchecked() })
                    .with_scl(unsafe { p.GPIO2.clone_unchecked() })
            } else {
                bus.with_sda(unsafe { p.GPIO2.clone_unchecked() })
                    .with_scl(unsafe { p.GPIO3.clone_unchecked() })
            };
            match Gt911::probe(bus) {
                Ok(dev) => {
                    info!(
                        "sticky: touch GT911 on SDA=GPIO{} SCL=GPIO{}",
                        if swapped {
                            pins::TOUCH_SCL
                        } else {
                            pins::TOUCH_SDA
                        },
                        if swapped {
                            pins::TOUCH_SDA
                        } else {
                            pins::TOUCH_SCL
                        },
                    );
                    return Some(dev);
                }
                Err(_bus) => {}
            }
        }
        warn!("sticky: GT911 touch panel did not answer; buttons only");
        None
    }

    // 400 kHz for SD probe, then 20 MHz; DMA-backed
    fn init_spi_peripherals(p: Peripherals) -> (DisplayHw, StorageHw) {
        // power the card and the panel; the panel needs ~100 ms to come up
        let sd_en = Output::new(p.GPIO10, Level::High, OutputConfig::default());
        let epd_en = Output::new(p.GPIO47, Level::High, OutputConfig::default());
        core::mem::forget(sd_en);
        core::mem::forget(epd_en);
        Delay::new().delay_millis(100);

        let epd_cs = Output::new(p.GPIO15, Level::High, OutputConfig::default());
        let dc = Output::new(p.GPIO16, Level::High, OutputConfig::default());
        let rst = Output::new(p.GPIO17, Level::High, OutputConfig::default());
        let busy = Input::new(p.GPIO18, InputConfig::default().with_pull(Pull::None));

        // safety: the second GPIO8 handle is used only by sd_card_sleep,
        // after all normal SD I/O has stopped
        let sd_cs_sleep = Output::new(
            unsafe { p.GPIO8.clone_unchecked() },
            Level::High,
            OutputConfig::default(),
        );
        critical_section::with(|cs| {
            SD_CS_SLEEP.borrow_ref_mut(cs).replace(sd_cs_sleep);
        });
        let sd_cs = Output::new(p.GPIO8, Level::High, OutputConfig::default());

        let slow_cfg = spi::master::Config::default().with_frequency(Rate::from_khz(400));

        // The panel only ever listens (MOSI); MISO is driven by the card.
        let mut spi_raw = spi::master::Spi::new(p.SPI2, slow_cfg)
            .unwrap()
            .with_sck(p.GPIO13)
            .with_mosi(p.GPIO14)
            .with_miso(p.GPIO12);

        // 80 clocks with CS high before DMA conversion (SD spec init)
        let _ = spi_raw.write(&[0xFF; 10]);

        // 4096B each direction: strip max ~4000B, SD sectors 512B
        let (rx_buffer, rx_descriptors, tx_buffer, tx_descriptors) = esp_hal::dma_buffers!(4096);
        let dma_rx_buf = DmaRxBuf::new(rx_descriptors, rx_buffer).unwrap();
        let dma_tx_buf = DmaTxBuf::new(tx_descriptors, tx_buffer).unwrap();

        let spi_dma_bus = spi_raw
            .with_dma(p.DMA_CH0)
            .with_buffers(dma_rx_buf, dma_tx_buf);

        let spi_ref: &'static Mutex<RefCell<SpiBus>> =
            SPI_BUS.init(Mutex::new(RefCell::new(spi_dma_bus)));
        info!("SPI bus: DMA enabled (CH0, 4096B TX+RX)");

        critical_section::with(|cs| SPI_BUS_REF.borrow(cs).set(Some(spi_ref)));

        let sd_spi = CriticalSectionDevice::new(spi_ref, sd_cs, Delay::new()).unwrap();

        // init SD card now, at 400 kHz on a pristine bus, before EPD
        // traffic -- SD spec requires CMD0 on a clean bus
        let sd_card = SdStorage::init_card(sd_spi);

        let epd_spi = CriticalSectionDevice::new(spi_ref, epd_cs, Delay::new()).unwrap();
        let epd = DisplayDriver::new(epd_spi, dc, rst, busy);

        (DisplayHw { epd }, StorageHw { sd_card })
    }
}

// switch SPI bus from 400 kHz to operational frequency (20 MHz, the
// SSD1677 write limit; FreeInk drives the Sticky panel at the same rate)
pub fn speed_up_spi() {
    let fast_cfg = spi::master::Config::default().with_frequency(Rate::from_mhz(SPI_FREQ_MHZ));
    critical_section::with(|cs| {
        if let Some(bus) = SPI_BUS_REF.borrow(cs).get() {
            bus.borrow(cs).borrow_mut().apply_config(&fast_cfg).unwrap();
            info!("SPI bus: 400kHz -> {}MHz", SPI_FREQ_MHZ);
        }
    });
}

// ---------------------------------------------------------------- input

// Long enough that two buttons pressed "together" by a person land in the
// same window, so a chord does not first fire its single-button action.
pub const INPUT_DEBOUNCE_MS: u64 = if timing::DEBOUNCE_MS > 60 {
    timing::DEBOUNCE_MS
} else {
    60
};

// Three buttons, mapped onto the X4's semantic buttons so every app works
// unchanged:
//
//   UP            Prev        (VolUp)
//   DOWN          Next        (VolDown)
//   OK            Select      (Confirm)
//   UP + DOWN     Back
//   OK + UP/DOWN  Menu; hold to sleep (Power)
pub fn read_buttons(hw: &mut InputHw) -> Option<Button> {
    let ok = hw.ok.is_low();
    let up = hw.up.is_low();
    let down = hw.down.is_low();

    match (ok, up, down) {
        (_, true, true) => Some(Button::Back),
        (true, true, false) | (true, false, true) => Some(Button::Power),
        (true, false, false) => Some(Button::Confirm),
        (false, true, false) => Some(Button::VolUp),
        (false, false, true) => Some(Button::VolDown),
        (false, false, false) => None,
    }
}

// Power is itself a chord on this board, so there is no Power + button
// combination left over; screenshots are X4-only for now
pub fn read_power_chord(_hw: &mut InputHw) -> Option<Button> {
    None
}

// ---------------------------------------------------------------- touch

// How the GT911's own frame sits on the panel. The controller reports in
// the range it was configured for: a landscape range is taken as the
// panel-RAM frame, a portrait range as the upright portrait screen. These
// switches correct a mirrored or swapped panel once it is checked on a
// device: tap a corner and compare the logged point.
const TOUCH_SWAP_XY: bool = false;
const TOUCH_FLIP_X: bool = false;
const TOUCH_FLIP_Y: bool = false;

fn scale(v: u16, from_max: u16, to: u16) -> u16 {
    if from_max == 0 {
        return v.min(to - 1);
    }
    ((v as u32 * (to as u32 - 1)) / from_max as u32).min(to as u32 - 1) as u16
}

// GT911 point to panel-RAM point
fn touch_to_panel(raw: TouchPoint, x_max: u16, y_max: u16) -> TouchPoint {
    let (mut x, mut y, mut xm, mut ym) = (raw.x, raw.y, x_max, y_max);
    if TOUCH_SWAP_XY {
        core::mem::swap(&mut x, &mut y);
        core::mem::swap(&mut xm, &mut ym);
    }
    let portrait = ym > xm;
    // frame size the range stands for
    let (fw, fh) = if portrait {
        (PANEL_H, PANEL_W)
    } else {
        (PANEL_W, PANEL_H)
    };
    let mut fx = scale(x, if xm == 0 { fw - 1 } else { xm }, fw);
    let mut fy = scale(y, if ym == 0 { fh - 1 } else { ym }, fh);
    if TOUCH_FLIP_X {
        fx = fw - 1 - fx;
    }
    if TOUCH_FLIP_Y {
        fy = fh - 1 - fy;
    }
    if portrait {
        // upright portrait (logical Deg270) back to panel RAM, as
        // ssd1677::transform_region does for Deg270
        TouchPoint::new(fy, PANEL_H - 1 - fx)
    } else {
        TouchPoint::new(fx, fy)
    }
}

pub fn read_touch(hw: &mut InputHw) -> TouchSample {
    let Some(dev) = hw.touch.as_mut() else {
        return TouchSample::NoChange;
    };
    match dev.read() {
        TouchSample::Down(raw) => TouchSample::Down(touch_to_panel(raw, dev.x_max, dev.y_max)),
        other => other,
    }
}

// cell voltage in mV from the BQ27220 (0 when the gauge does not answer;
// the UI treats 0 as unknown)
pub fn read_battery_adc_mv(hw: &mut InputHw) -> u16 {
    let Some(i2c) = hw.gauge.as_mut() else {
        return 0;
    };
    let mut raw = [0u8; 2];
    match i2c.write_read(BQ27220_ADDR, &[BQ27220_VOLTAGE], &mut raw) {
        Ok(()) => u16::from_le_bytes(raw),
        Err(_) => 0,
    }
}

// ---------------------------------------------------------------- sleep

// Deep sleep with OK (GPIO4) as the EXT1 wake pin. The power latch,
// charger enable and every power switch are held through sleep; the
// panel's control lines are held low so its protection diodes do not
// back-power it once its supply is off (FreeInk and Sticky OS both note
// this). RTC FAST memory stays powered for session restore.
pub fn enter_deep_sleep() -> ! {
    use esp_hal::gpio::RtcPinWithResistors;
    use esp_hal::peripherals as pp;
    use esp_hal::rtc_cntl::Rtc;
    use esp_hal::rtc_cntl::sleep::{Ext1WakeupSource, RtcSleepConfig, WakeupLevel};

    // safety: deep sleep never returns (wake is a full reset), so these
    // stolen pins cannot be used by their earlier owners again
    unsafe {
        drive(pp::GPIO45::steal(), Level::High);
        drive(pp::GPIO46::steal(), Level::High);
        drive(pp::GPIO39::steal(), Level::Low); // keep charging on USB
        drive(pp::GPIO47::steal(), Level::Low); // panel power off
        drive(pp::GPIO42::steal(), Level::Low); // touch power off
        drive(pp::GPIO41::steal(), Level::Low);
        drive(pp::GPIO10::steal(), Level::Low); // SD power off
        drive(pp::GPIO48::steal(), Level::Low); // buzzer quiet
        drive(pp::GPIO17::steal(), Level::Low); // EPD RST
        drive(pp::GPIO16::steal(), Level::Low); // EPD DC
        drive(pp::GPIO15::steal(), Level::Low); // EPD CS
        drive(pp::GPIO38::steal(), Level::Low); // mic switch off
    }
    set_pad_hold(HELD_PINS, true);

    // keep digital pad holds through deep sleep (gpio_deep_sleep_hold_en)
    let rtc_cntl = pp::LPWR::regs();
    rtc_cntl.dig_iso().modify(|_, w| {
        w.dg_pad_force_unhold().clear_bit();
        w.dg_pad_autohold_en().set_bit()
    });

    let mut rtc = Rtc::new(unsafe { pp::LPWR::steal() });
    let mut gpio4 = unsafe { pp::GPIO4::steal() };
    gpio4.rtcio_pullup(true);
    let wakeup_pins: &mut [&mut dyn esp_hal::gpio::RtcPin] = &mut [&mut gpio4];
    let ext1 = Ext1WakeupSource::new(wakeup_pins, WakeupLevel::Low);

    let mut sleep_config = RtcSleepConfig::deep();
    sleep_config.set_rtc_fastmem_pd_en(false); // keep RTC FAST powered

    esp_println::println!("mcu: entering deep sleep (OK to wake, power latch held)");
    rtc.sleep(&sleep_config, &[&ext1]);

    // deep sleep resets the MCU; backstop if sleep returns
    #[allow(clippy::empty_loop)]
    loop {
        core::hint::spin_loop();
    }
}
