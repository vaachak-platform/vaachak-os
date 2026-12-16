// touch input, board-neutral: gestures from raw touch samples
//
// A board with a touch panel (the reTerminal Sticky's GT911) reports one
// finger as panel-RAM coordinates, the 800x480 frame the SSD1677 is
// addressed in. This module turns those samples into logical screen
// coordinates for the current display rotation and recognises three
// gestures: tap, long tap and swipe, plus CrossPoint's edge swipes for
// Back, Home and Menu. Boards without touch never produce a
// sample, so none of this runs on the X4.
//
// Pure logic with no hardware access; tests/touch_host_tests.rs includes
// this file and checks it on the host.

use core::sync::atomic::{AtomicU8, Ordering};

/// Panel RAM size, as the SSD1677 driver addresses it.
pub const PANEL_W: u16 = 800;
pub const PANEL_H: u16 = 480;

/// A finger closer than this to where it went down is still a tap.
pub const TAP_SLOP_PX: u16 = 28;
/// A finger that travels at least this far is a swipe.
pub const SWIPE_MIN_PX: u16 = 70;
/// Held this long without moving, a touch becomes a long tap.
pub const LONG_TAP_MS: u64 = 700;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TouchPoint {
    pub x: u16,
    pub y: u16,
}

impl TouchPoint {
    pub const fn new(x: u16, y: u16) -> Self {
        Self { x, y }
    }
}

/// The direction the finger moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SwipeDir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// Down and up again in about the same place, in logical coordinates.
    Tap(TouchPoint),
    /// Held still for LONG_TAP_MS; fires while the finger is still down.
    LongTap(TouchPoint),
    /// The finger travelled; `from` is where it went down, so edge
    /// swipes (Back, Home, Menu) can be told from ordinary ones.
    Swipe { dir: SwipeDir, from: TouchPoint },
}

/// What a swipe means at the system level, the way CrossPoint reads edge
/// gestures on its touch boards: a rightward swipe that starts in the left
/// quarter goes back, an upward swipe from the bottom 14% goes home and a
/// downward swipe from the top 14% opens the menu. Anything else is an
/// ordinary swipe the screen interprets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeGesture {
    Back,
    Home,
    Menu,
}

pub fn edge_gesture(g: Gesture, w: u16, h: u16) -> Option<EdgeGesture> {
    let Gesture::Swipe { dir, from } = g else {
        return None;
    };
    let edge_x = w / 4;
    let edge_y = (h as u32 * 14 / 100) as u16;
    match dir {
        SwipeDir::Right if from.x < edge_x => Some(EdgeGesture::Back),
        SwipeDir::Up if from.y >= h.saturating_sub(edge_y) => Some(EdgeGesture::Home),
        SwipeDir::Down if from.y < edge_y => Some(EdgeGesture::Menu),
        _ => None,
    }
}

/// One reading of the touch panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchSample {
    /// Nothing new since the last reading (finger state unchanged).
    NoChange,
    /// No finger on the panel.
    Up,
    /// A finger at this panel-RAM point.
    Down(TouchPoint),
}

// ---------------------------------------------------------------- rotation

// Quarter turns of the panel as last addressed by the display driver
// (ssd1677::DisplayDriver::panel_rotation): 0 = Deg0 .. 3 = Deg270.
// Kept here so the input task can map touches without the display.
static PANEL_QUARTER_TURNS: AtomicU8 = AtomicU8::new(3);

pub fn set_panel_quarter_turns(turns: u8) {
    PANEL_QUARTER_TURNS.store(turns & 3, Ordering::Relaxed);
}

pub fn panel_quarter_turns() -> u8 {
    PANEL_QUARTER_TURNS.load(Ordering::Relaxed)
}

/// Panel-RAM point to logical point: the inverse of the display driver's
/// transform_region for the same rotation.
pub fn panel_to_logical(p: TouchPoint, quarter_turns: u8) -> TouchPoint {
    let px = p.x.min(PANEL_W - 1);
    let py = p.y.min(PANEL_H - 1);
    match quarter_turns & 3 {
        0 => TouchPoint::new(px, py),
        1 => TouchPoint::new(py, PANEL_W - 1 - px),
        2 => TouchPoint::new(PANEL_W - 1 - px, PANEL_H - 1 - py),
        _ => TouchPoint::new(PANEL_H - 1 - py, px),
    }
}

/// Logical screen size for a rotation.
pub fn logical_size(quarter_turns: u8) -> (u16, u16) {
    if quarter_turns & 1 == 0 {
        (PANEL_W, PANEL_H)
    } else {
        (PANEL_H, PANEL_W)
    }
}

// ---------------------------------------------------------------- gestures

struct Contact {
    start: TouchPoint,
    last: TouchPoint,
    since_ms: u64,
    long_fired: bool,
}

#[derive(Default)]
pub struct GestureRecognizer {
    contact: Option<Contact>,
}

fn distance(a: TouchPoint, b: TouchPoint) -> (u16, u16) {
    (a.x.abs_diff(b.x), a.y.abs_diff(b.y))
}

impl GestureRecognizer {
    pub const fn new() -> Self {
        Self { contact: None }
    }

    pub fn is_down(&self) -> bool {
        self.contact.is_some()
    }

    /// Feeds one sample, already in logical coordinates; returns a gesture
    /// when one completes.
    pub fn update(&mut self, sample: TouchSample, now_ms: u64) -> Option<Gesture> {
        match sample {
            TouchSample::Down(p) => match self.contact.as_mut() {
                None => {
                    self.contact = Some(Contact {
                        start: p,
                        last: p,
                        since_ms: now_ms,
                        long_fired: false,
                    });
                    None
                }
                Some(c) => {
                    c.last = p;
                    self.check_long(now_ms)
                }
            },
            TouchSample::NoChange => self.check_long(now_ms),
            TouchSample::Up => {
                let c = self.contact.take()?;
                if c.long_fired {
                    return None;
                }
                let (dx, dy) = distance(c.start, c.last);
                if dx.max(dy) >= SWIPE_MIN_PX {
                    let dir = if dx >= dy {
                        if c.last.x < c.start.x {
                            SwipeDir::Left
                        } else {
                            SwipeDir::Right
                        }
                    } else if c.last.y < c.start.y {
                        SwipeDir::Up
                    } else {
                        SwipeDir::Down
                    };
                    Some(Gesture::Swipe { dir, from: c.start })
                } else if dx.max(dy) <= TAP_SLOP_PX {
                    Some(Gesture::Tap(c.start))
                } else {
                    // moved too far for a tap, not far enough for a swipe
                    None
                }
            }
        }
    }

    fn check_long(&mut self, now_ms: u64) -> Option<Gesture> {
        let c = self.contact.as_mut()?;
        if c.long_fired || now_ms.saturating_sub(c.since_ms) < LONG_TAP_MS {
            return None;
        }
        let (dx, dy) = distance(c.start, c.last);
        if dx.max(dy) > TAP_SLOP_PX {
            return None;
        }
        c.long_fired = true;
        Some(Gesture::LongTap(c.start))
    }
}
