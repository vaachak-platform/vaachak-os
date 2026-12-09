// USB serial commands, for scripted documentation screenshots
//
// The X4's USB-C port is the chip's USB Serial/JTAG. esp-println already
// writes the log there; this task only reads. It polls the receive FIFO
// (no interrupt is bound, so the log output is untouched) and runs one
// command per line:
//
//   key <button>    press and release: right, left, ok, back, up, down, power
//   long <button>   long press (Power long press is sleep)
//   shot            save /VAACHAK/SHOTS/SHOTnnnn.BMP
//   shot usb        send the BMP over USB as SHOT: lines (tools/x4_screenshot.py)
//   help
//
// Every reply line starts with "cmd:" so a host script can pick it out
// of the log.

use embassy_time::{Duration, Timer};
use esp_hal::usb_serial_jtag::UsbSerialJtagRx;

use super::screenshot::{self, ShotTarget};
use super::tasks::INPUT_EVENTS;
use crate::vaachak_x4::x4_kernel::board::button::Button;
use crate::vaachak_x4::x4_kernel::drivers::input::Event;

const LINE_CAP: usize = 48;
const POLL_MS: u64 = 25;

#[embassy_executor::task]
pub async fn usb_command_task(mut rx: UsbSerialJtagRx<'static, esp_hal::Blocking>) -> ! {
    let mut line = [0u8; LINE_CAP];
    let mut len = 0usize;
    let mut overflow = false;
    let mut fifo = [0u8; 64];

    loop {
        Timer::after(Duration::from_millis(POLL_MS)).await;

        let n = rx.drain_rx_fifo(&mut fifo);
        for &b in &fifo[..n] {
            match b {
                b'\r' | b'\n' => {
                    if overflow {
                        esp_println::println!("cmd: error line too long");
                    } else if len > 0 {
                        run(&line[..len]).await;
                    }
                    len = 0;
                    overflow = false;
                }
                _ if len < LINE_CAP => {
                    line[len] = b;
                    len += 1;
                }
                _ => overflow = true,
            }
        }
    }
}

fn parse_button(word: &str) -> Option<Button> {
    let w = word.trim();
    let eq = |s: &str| w.eq_ignore_ascii_case(s);
    if eq("right") {
        Some(Button::Right)
    } else if eq("left") {
        Some(Button::Left)
    } else if eq("ok") || eq("confirm") || eq("select") {
        Some(Button::Confirm)
    } else if eq("back") {
        Some(Button::Back)
    } else if eq("up") || eq("volup") {
        Some(Button::VolUp)
    } else if eq("down") || eq("voldown") {
        Some(Button::VolDown)
    } else if eq("power") || eq("menu") {
        Some(Button::Power)
    } else {
        None
    }
}

async fn run(raw: &[u8]) {
    let Ok(text) = core::str::from_utf8(raw) else {
        esp_println::println!("cmd: error not text");
        return;
    };
    let text = text.trim();
    let (verb, arg) = match text.split_once(' ') {
        Some((v, a)) => (v, a.trim()),
        None => (text, ""),
    };

    if verb.eq_ignore_ascii_case("key") || verb.eq_ignore_ascii_case("long") {
        let Some(btn) = parse_button(arg) else {
            esp_println::println!("cmd: error unknown button '{}'", arg);
            return;
        };
        let long = verb.eq_ignore_ascii_case("long");
        INPUT_EVENTS.send(Event::Press(btn)).await;
        if long {
            INPUT_EVENTS.send(Event::LongPress(btn)).await;
        }
        // a real press lasts ~100 ms; keep injected presses apart the same way
        Timer::after(Duration::from_millis(80)).await;
        INPUT_EVENTS.send(Event::Release(btn)).await;
        esp_println::println!("cmd: ok {} {}", verb, btn.name());
    } else if verb.eq_ignore_ascii_case("shot") {
        let target = if arg.eq_ignore_ascii_case("usb") {
            ShotTarget::Usb
        } else if arg.is_empty() || arg.eq_ignore_ascii_case("sd") {
            ShotTarget::Sd
        } else {
            esp_println::println!("cmd: error shot takes 'usb' or 'sd'");
            return;
        };
        screenshot::request(target);
        // the scheduler answers with "cmd: shot ..." once it is written
    } else if verb.eq_ignore_ascii_case("help") {
        esp_println::println!("cmd: key|long <right|left|ok|back|up|down|power>, shot, shot usb");
    } else {
        esp_println::println!("cmd: error unknown command '{}'", verb);
    }
}
