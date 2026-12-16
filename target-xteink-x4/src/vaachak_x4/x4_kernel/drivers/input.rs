// debounced button input, board-neutral
// the board decides which Button (if any) is down right now:
//   X4:     ADC ladders + power button, one button at a time
//   Sticky: three GPIO buttons, two-button chords for Back and Power
// this driver turns that into Press / Release / LongPress / Repeat
//
// boards with a touch panel (Sticky) also report touch samples; those go
// through touch::GestureRecognizer and come out as Event::Touch

use esp_hal::time::{Duration, Instant};

use crate::vaachak_x4::x4_kernel::board::button::Button;
use crate::vaachak_x4::x4_kernel::board::{self, InputHw};
use crate::vaachak_x4::x4_kernel::drivers::touch::{self, Gesture, GestureRecognizer, TouchSample};
use crate::vaachak_x4::x4_kernel::kernel::timing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Press(Button),
    Release(Button),
    LongPress(Button),
    Repeat(Button),
    // a second button pressed while Power is held (Power + Down takes a
    // screenshot); the kernel consumes it, apps never see it
    PowerChord(Button),
    // a tap, long tap or swipe on the touch panel, in logical screen
    // coordinates for the rotation on screen when it happened
    Touch(Gesture),
}

struct EventQueue {
    buf: [Option<Event>; 4],
}

impl EventQueue {
    const fn new() -> Self {
        Self { buf: [None; 4] }
    }

    fn push(&mut self, ev: Event) {
        for slot in self.buf.iter_mut() {
            if slot.is_none() {
                *slot = Some(ev);
                return;
            }
        }
    }

    fn pop(&mut self) -> Option<Event> {
        for slot in self.buf.iter_mut() {
            if let Some(ev) = slot.take() {
                return Some(ev);
            }
        }
        None
    }

    fn is_empty(&self) -> bool {
        self.buf.iter().all(|s| s.is_none())
    }
}

pub struct InputDriver {
    hw: InputHw,
    stable: Option<Button>,
    candidate: Option<Button>,
    candidate_since: Instant,
    press_since: Instant,
    long_press_fired: bool,
    last_repeat: Instant,
    hold_consumed: bool,
    chord_candidate: Option<Button>,
    chord_since: Instant,
    chord_fired: bool,
    gestures: GestureRecognizer,
    queue: EventQueue,
}

impl InputDriver {
    pub fn new(hw: InputHw) -> Self {
        let now = Instant::now();
        Self {
            hw,
            stable: None,
            candidate: None,
            candidate_since: now,
            press_since: now,
            long_press_fired: false,
            last_repeat: now,
            hold_consumed: false,
            chord_candidate: None,
            chord_since: now,
            chord_fired: false,
            gestures: GestureRecognizer::new(),
            queue: EventQueue::new(),
        }
    }

    pub fn reset_hold_state(&mut self) {
        self.hold_consumed = true;
    }

    pub fn poll(&mut self) -> Option<Event> {
        if !self.queue.is_empty() {
            return self.queue.pop();
        }

        let now = Instant::now();
        if let Some(gesture) = self.poll_touch(now) {
            return Some(Event::Touch(gesture));
        }

        let raw = self.read_raw();

        if raw != self.candidate {
            // raw deviated from stable; restart hold timer so
            // sub-debounce releases don't accumulate into LongPress
            if self.stable.is_some() && raw != self.stable {
                self.press_since = now;
                self.long_press_fired = false;
                self.last_repeat = now;
            }
            self.candidate = raw;
            self.candidate_since = now;
        }

        let debounced =
            if now - self.candidate_since >= Duration::from_millis(board::INPUT_DEBOUNCE_MS) {
                self.candidate
            } else {
                self.stable
            };

        if debounced != self.stable {
            self.chord_candidate = None;
            self.chord_fired = false;
            if let Some(old) = self.stable {
                self.queue.push(Event::Release(old));
                self.hold_consumed = false;
            }
            if let Some(new) = debounced {
                self.queue.push(Event::Press(new));
                self.press_since = now;
                self.long_press_fired = false;
                self.last_repeat = now;
            }
            self.stable = debounced;
            return self.queue.pop();
        }

        if self.stable == Some(Button::Power)
            && !self.chord_fired
            && let Some(ev) = self.poll_power_chord(now)
        {
            return Some(ev);
        }

        if let Some(btn) = self.stable
            && !self.hold_consumed
        {
            let held = now - self.press_since;

            if !self.long_press_fired && held >= Duration::from_millis(timing::LONG_PRESS_MS) {
                self.long_press_fired = true;
                self.last_repeat = now;
                log::info!("input: LongPress({:?}) after {}ms", btn, held.as_millis());
                return Some(Event::LongPress(btn));
            }

            if self.long_press_fired
                && (now - self.last_repeat) >= Duration::from_millis(timing::REPEAT_MS)
            {
                self.last_repeat = now;
                return Some(Event::Repeat(btn));
            }
        }

        None
    }

    // second button while Power is held; fires once per Power hold and
    // stops the hold from turning into LongPress (sleep)
    fn poll_power_chord(&mut self, now: Instant) -> Option<Event> {
        let other = board::read_power_chord(&mut self.hw);
        if other != self.chord_candidate {
            self.chord_candidate = other;
            self.chord_since = now;
            return None;
        }
        let btn = other?;
        if now - self.chord_since < Duration::from_millis(board::INPUT_DEBOUNCE_MS) {
            return None;
        }
        self.chord_fired = true;
        self.hold_consumed = true;
        log::info!("input: PowerChord({:?})", btn);
        Some(Event::PowerChord(btn))
    }

    fn poll_touch(&mut self, now: Instant) -> Option<Gesture> {
        let sample = match board::read_touch(&mut self.hw) {
            TouchSample::Down(p) => {
                TouchSample::Down(touch::panel_to_logical(p, touch::panel_quarter_turns()))
            }
            other => {
                // nothing pending and no finger down: skip the timer check
                if other == TouchSample::NoChange && !self.gestures.is_down() {
                    return None;
                }
                other
            }
        };
        let now_ms = now.duration_since_epoch().as_millis();
        let gesture = self.gestures.update(sample, now_ms)?;
        log::info!("input: touch {:?}", gesture);
        Some(gesture)
    }

    /// True while a finger is on the panel: the input task keeps its fast
    /// poll rate so a swipe is sampled finely.
    pub fn touch_active(&self) -> bool {
        self.gestures.is_down()
    }

    fn read_raw(&mut self) -> Option<Button> {
        board::read_buttons(&mut self.hw)
    }

    pub fn read_battery_mv(&mut self) -> u16 {
        board::read_battery_adc_mv(&mut self.hw)
    }
}
