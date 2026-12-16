// Goodix GT911 capacitive touch controller, polled over I2C
//
// Only the first touch point is read: the UI is one finger (tap, long tap,
// swipe). Registers are 16-bit, big endian on the wire:
//
//   0x8048/0x804A  X/Y output max (config, little endian)
//   0x8140         product id, ASCII "911"
//   0x814E         status: bit 7 = new data, bits 0..3 = touch count
//   0x8150         first point: x (LE u16), y (LE u16), size (LE u16)
//
// The host must write 0 to the status register after each read, or the
// chip stops updating it.

use esp_hal::{Blocking, i2c::master::I2c};

use super::touch::{TouchPoint, TouchSample};

pub const ADDR_PRIMARY: u8 = 0x5D;
pub const ADDR_SECONDARY: u8 = 0x14;

const REG_CONFIG_X_MAX: u16 = 0x8048;
const REG_PRODUCT_ID: u16 = 0x8140;
const REG_STATUS: u16 = 0x814E;
const REG_POINT1: u16 = 0x8150;

pub struct Gt911 {
    i2c: I2c<'static, Blocking>,
    addr: u8,
    /// Output range as configured in the chip (0 if it could not be read).
    pub x_max: u16,
    pub y_max: u16,
}

fn reg(r: u16) -> [u8; 2] {
    r.to_be_bytes()
}

impl Gt911 {
    /// Finds the chip at either address; returns the bus back if it does
    /// not answer.
    pub fn probe(mut i2c: I2c<'static, Blocking>) -> Result<Self, I2c<'static, Blocking>> {
        for addr in [ADDR_PRIMARY, ADDR_SECONDARY] {
            let mut id = [0u8; 4];
            if i2c.write_read(addr, &reg(REG_PRODUCT_ID), &mut id).is_ok() {
                let mut dev = Self {
                    i2c,
                    addr,
                    x_max: 0,
                    y_max: 0,
                };
                let mut cfg = [0u8; 4];
                if dev
                    .i2c
                    .write_read(addr, &reg(REG_CONFIG_X_MAX), &mut cfg)
                    .is_ok()
                {
                    dev.x_max = u16::from_le_bytes([cfg[0], cfg[1]]);
                    dev.y_max = u16::from_le_bytes([cfg[2], cfg[3]]);
                }
                log::info!(
                    "gt911: product {:?} at 0x{:02x}, range {}x{}",
                    core::str::from_utf8(&id[..3]).unwrap_or("?"),
                    addr,
                    dev.x_max,
                    dev.y_max
                );
                // drop anything latched during power-up
                dev.clear_status();
                return Ok(dev);
            }
        }
        Err(i2c)
    }

    fn clear_status(&mut self) {
        let r = reg(REG_STATUS);
        let _ = self.i2c.write(self.addr, &[r[0], r[1], 0]);
    }

    /// One poll: the first finger in the chip's own coordinates.
    pub fn read(&mut self) -> TouchSample {
        let mut status = [0u8; 1];
        if self
            .i2c
            .write_read(self.addr, &reg(REG_STATUS), &mut status)
            .is_err()
        {
            return TouchSample::NoChange;
        }
        if status[0] & 0x80 == 0 {
            return TouchSample::NoChange;
        }
        let count = status[0] & 0x0F;
        let sample = if count == 0 || count > 5 {
            TouchSample::Up
        } else {
            let mut p = [0u8; 4];
            if self
                .i2c
                .write_read(self.addr, &reg(REG_POINT1), &mut p)
                .is_ok()
            {
                TouchSample::Down(TouchPoint::new(
                    u16::from_le_bytes([p[0], p[1]]),
                    u16::from_le_bytes([p[2], p[3]]),
                ))
            } else {
                TouchSample::NoChange
            }
        };
        self.clear_status();
        sample
    }
}
