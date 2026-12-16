// Host tests for the board-neutral touch logic: gestures and the mapping
// from panel-RAM points to logical screen points.

#![allow(dead_code)]

mod touch {
    include!("../src/vaachak_x4/x4_kernel/drivers/touch.rs");
}

use touch::*;

fn dir_of(g: Option<Gesture>) -> Option<SwipeDir> {
    match g {
        Some(Gesture::Swipe { dir, .. }) => Some(dir),
        _ => None,
    }
}

fn down(x: u16, y: u16) -> TouchSample {
    TouchSample::Down(TouchPoint::new(x, y))
}

#[test]
fn quick_touch_in_place_is_a_tap() {
    let mut g = GestureRecognizer::new();
    assert_eq!(g.update(down(100, 200), 0), None);
    assert_eq!(g.update(down(105, 204), 40), None);
    assert_eq!(
        g.update(TouchSample::Up, 90),
        Some(Gesture::Tap(TouchPoint::new(100, 200)))
    );
    assert!(!g.is_down());
}

#[test]
fn travel_past_the_threshold_is_a_swipe() {
    let mut g = GestureRecognizer::new();
    g.update(down(300, 400), 0);
    g.update(down(200, 410), 50);
    assert_eq!(dir_of(g.update(TouchSample::Up, 100)), Some(SwipeDir::Left));

    g.update(down(240, 600), 0);
    g.update(down(250, 450), 50);
    assert_eq!(dir_of(g.update(TouchSample::Up, 100)), Some(SwipeDir::Up));

    g.update(down(240, 300), 0);
    g.update(down(240, 400), 50);
    assert_eq!(dir_of(g.update(TouchSample::Up, 100)), Some(SwipeDir::Down));

    g.update(down(100, 300), 0);
    g.update(down(260, 320), 50);
    assert_eq!(
        dir_of(g.update(TouchSample::Up, 100)),
        Some(SwipeDir::Right)
    );
}

#[test]
fn a_short_drag_is_nothing() {
    let mut g = GestureRecognizer::new();
    g.update(down(100, 100), 0);
    g.update(down(150, 100), 50);
    assert_eq!(g.update(TouchSample::Up, 100), None);
}

#[test]
fn holding_still_fires_one_long_tap_and_no_tap() {
    let mut g = GestureRecognizer::new();
    g.update(down(50, 60), 0);
    assert_eq!(g.update(TouchSample::NoChange, LONG_TAP_MS - 1), None);
    assert_eq!(
        g.update(TouchSample::NoChange, LONG_TAP_MS),
        Some(Gesture::LongTap(TouchPoint::new(50, 60)))
    );
    assert_eq!(g.update(TouchSample::NoChange, LONG_TAP_MS + 500), None);
    assert_eq!(g.update(TouchSample::Up, LONG_TAP_MS + 600), None);
}

#[test]
fn up_without_down_is_ignored() {
    let mut g = GestureRecognizer::new();
    assert_eq!(g.update(TouchSample::Up, 10), None);
    assert_eq!(g.update(TouchSample::NoChange, 10_000), None);
}

#[test]
fn panel_to_logical_inverts_each_rotation() {
    // Deg270 (portrait, the default): the display driver maps logical
    // (x, y) to panel (y, 479 - x).
    let lx = 30;
    let ly = 700;
    let panel = TouchPoint::new(ly, PANEL_H - 1 - lx);
    assert_eq!(panel_to_logical(panel, 3), TouchPoint::new(lx, ly));

    // Deg90: logical (x, y) -> panel (799 - y, x)
    let panel = TouchPoint::new(PANEL_W - 1 - ly, lx);
    assert_eq!(panel_to_logical(panel, 1), TouchPoint::new(lx, ly));

    // Deg180: logical (x, y) -> panel (799 - x, 479 - y)
    let p = TouchPoint::new(10, 20);
    let panel = TouchPoint::new(PANEL_W - 1 - p.x, PANEL_H - 1 - p.y);
    assert_eq!(panel_to_logical(panel, 2), p);

    assert_eq!(panel_to_logical(p, 0), p);
}

#[test]
fn logical_size_follows_rotation() {
    assert_eq!(logical_size(3), (480, 800));
    assert_eq!(logical_size(1), (480, 800));
    assert_eq!(logical_size(0), (800, 480));
}

#[test]
fn rotation_is_shared_through_the_atomic() {
    set_panel_quarter_turns(1);
    assert_eq!(panel_quarter_turns(), 1);
    set_panel_quarter_turns(7);
    assert_eq!(panel_quarter_turns(), 3);
}

fn swipe(dir: SwipeDir, x: u16, y: u16) -> Gesture {
    Gesture::Swipe {
        dir,
        from: TouchPoint::new(x, y),
    }
}

#[test]
fn edge_swipes_follow_crosspoint() {
    let (w, h) = (480, 800);
    // right swipe from the left quarter: back
    assert_eq!(
        edge_gesture(swipe(SwipeDir::Right, 40, 400), w, h),
        Some(EdgeGesture::Back)
    );
    assert_eq!(edge_gesture(swipe(SwipeDir::Right, 200, 400), w, h), None);
    // up swipe from the bottom 14%: home
    assert_eq!(
        edge_gesture(swipe(SwipeDir::Up, 240, 780), w, h),
        Some(EdgeGesture::Home)
    );
    assert_eq!(edge_gesture(swipe(SwipeDir::Up, 240, 500), w, h), None);
    // down swipe from the top 14%: menu
    assert_eq!(
        edge_gesture(swipe(SwipeDir::Down, 240, 30), w, h),
        Some(EdgeGesture::Menu)
    );
    assert_eq!(edge_gesture(swipe(SwipeDir::Down, 240, 300), w, h), None);
    // taps are never edge gestures
    assert_eq!(
        edge_gesture(Gesture::Tap(TouchPoint::new(5, 5)), w, h),
        None
    );
}
