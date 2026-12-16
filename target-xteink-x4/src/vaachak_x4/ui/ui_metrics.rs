//! Board-dependent UI metrics.
//!
//! The X4 and the Sticky share an 800x480 SSD1677 panel, but the Sticky's
//! glass is 3.97 inch instead of 4.3 inch, so the same pixels look about
//! 8% smaller there. OS chrome fonts are one step larger on the Sticky
//! (see `x4_apps::fonts`), and the row strides below grow with them so
//! text stays inside its row and clear of the footer.

/// Picks the X4 or the Sticky value at compile time.
pub const fn by_board(x4: u16, sticky: u16) -> u16 {
    if cfg!(feature = "board-sticky") {
        sticky
    } else {
        x4
    }
}

/// True on boards with a touch panel, where every target must be at least
/// `TOUCH_TARGET_MIN` pixels (9 mm at the Sticky's 235 ppi).
pub const HAS_TOUCH_UI: bool = cfg!(feature = "board-sticky");
pub const TOUCH_TARGET_MIN: u16 = 84;

// Shared list geometry
pub const LIST_ROW_H: u16 = by_board(50, 58);
pub const LIST_SECTION_H: u16 = by_board(34, 40);
pub const VALUE_COLUMN_W: u16 = by_board(152, 172);
pub const SELECTED_VALUE_PILL_W: u16 = by_board(132, 150);
pub const HEADER_STATUS_W: u16 = by_board(150, 172);
pub const READER_LIST_ROW_H: u16 = by_board(62, 70);

// Two-line rows (name on top, description underneath)
pub const TWO_LINE_ROW_H: u16 = by_board(74, 86);

/// Picks the X4 or the Sticky wording of a hint at compile time: the X4
/// names its buttons, the Sticky is used by touch.
pub const fn by_board_str(x4: &'static str, sticky: &'static str) -> &'static str {
    if cfg!(feature = "board-sticky") {
        sticky
    } else {
        x4
    }
}
