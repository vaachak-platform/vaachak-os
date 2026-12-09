//! CrossInk-style internal page renderer for Vaachak-owned app screens.
//!
//! This renderer is intentionally separate from the Biscuit-inspired Home
//! dashboard.  It provides the shared visual language for internal pages:
//! header with a heavy inset rule, boxed tabs, list rows whose selected row
//! is filled dark, label/value info rows, section labels, note boxes and
//! empty states. See docs/UI_DESIGN.md for the design system.

#![allow(dead_code)]

use embedded_graphics::{pixelcolor::BinaryColor, prelude::*, primitives::PrimitiveStyle};

use crate::vaachak_x4::x4_apps::apps::widgets::bitmap_label::{
    BitmapDynLabel, BitmapLabel, BitmapTextWeight,
};
use crate::vaachak_x4::x4_apps::fonts;
use crate::vaachak_x4::x4_kernel::board::{SCREEN_H, SCREEN_W};
use crate::vaachak_x4::x4_kernel::drivers::strip::StripBuffer;
use crate::vaachak_x4::x4_kernel::ui::{Alignment, Region};

pub const CROSSINK_INTERNAL_UI_ROLLOUT_MARKER: &str = "crossink-internal-ui-rollout-vaachak-ok";
pub const CROSSINK_FILES_LIBRARY_VISUAL_PARITY_MARKER: &str =
    "crossink-files-library-visual-parity-vaachak-ok";
pub const CROSSINK_READER_UNIFIED_TABS_MARKER: &str = "crossink-reader-unified-tabs-vaachak-ok";

pub const HEADER_Y: u16 = 4;
pub const HEADER_H: u16 = 58;
pub const HEADER_TITLE_X: u16 = 24;
pub const HEADER_STATUS_W: u16 = crate::vaachak_x4::ui::ui_metrics::HEADER_STATUS_W;
pub const HEADER_RULE_Y: u16 = HEADER_Y + HEADER_H - 1;
/// Left/right inset of the header rule (matches Home's margin).
pub const HEADER_RULE_X: u16 = 16;

pub const TAB_Y: u16 = HEADER_Y + HEADER_H;
pub const TAB_H: u16 = 34;
pub const TAB_TEXT_PAD_X: u16 = 10;

pub const CONTENT_X: u16 = 24;
pub const CONTENT_W: u16 = SCREEN_W - CONTENT_X * 2;
pub const LIST_TOP_WITH_TABS: u16 = TAB_Y + TAB_H + 14;
pub const LIST_TOP_NO_TABS: u16 = HEADER_Y + HEADER_H + 16;
pub const ROW_H: u16 = crate::vaachak_x4::ui::ui_metrics::LIST_ROW_H;
pub const ROW_STRIDE: u16 = crate::vaachak_x4::ui::ui_metrics::LIST_ROW_H;
pub const VALUE_W: u16 = crate::vaachak_x4::ui::ui_metrics::VALUE_COLUMN_W;
pub const VALUE_PAD: u16 = 8;
pub const SELECTED_VALUE_PILL_W: u16 = crate::vaachak_x4::ui::ui_metrics::SELECTED_VALUE_PILL_W;
pub const FOOTER_RESERVED_H: u16 = 44;
pub const CONTENT_BOTTOM: u16 = SCREEN_H - FOOTER_RESERVED_H - 8;

// Reader/library lists are allowed to use more of the vertical page than
// settings/configuration screens. This keeps the CrossInk-style header and
// tab strip, but lets Files and Bookmarks fill the area down to the footer.
// Medium reader-list text uses a taller row stride for legibility.
pub const READER_LIST_TOP_WITH_TABS: u16 = TAB_Y + TAB_H + 10;
pub const READER_ROW_H: u16 = crate::vaachak_x4::ui::ui_metrics::READER_LIST_ROW_H;
pub const READER_ROW_STRIDE: u16 = crate::vaachak_x4::ui::ui_metrics::READER_LIST_ROW_H;
pub const READER_CONTENT_BOTTOM: u16 = SCREEN_H - FOOTER_RESERVED_H - 4;

pub const READER_TABS: [&str; 4] = ["Recent", "Books", "Files", "Saved"];
pub const NETWORK_TABS: [&str; 4] = ["Wi-Fi", "Transfer", "Time", "Status"];
pub const TOOLS_TABS: [&str; 3] = ["Tools", "Lua", "Status"];
pub const GAMES_TABS: [&str; 3] = ["Games", "Lua", "Status"];
pub const FONT_TABS: [&str; 3] = ["Installed", "SD", "Manage"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CrossInkRowTone {
    Normal,
    Selected,
    Section,
    Disabled,
}

pub fn header_title_region() -> Region {
    Region::new(
        HEADER_TITLE_X,
        HEADER_Y,
        SCREEN_W - HEADER_TITLE_X - HEADER_STATUS_W,
        HEADER_H,
    )
}

pub fn header_status_region() -> Region {
    Region::new(
        SCREEN_W - HEADER_STATUS_W - 20,
        HEADER_Y,
        HEADER_STATUS_W,
        HEADER_H,
    )
}

/// Margin of the boxed tab control from the screen edges.
pub const TAB_BOX_X: u16 = 20;

pub fn tab_region(index: usize, count: usize) -> Region {
    let safe_count = count.max(1) as u16;
    let box_w = SCREEN_W - TAB_BOX_X * 2;
    let tab_w = box_w / safe_count;
    let x = TAB_BOX_X + (index as u16).saturating_mul(tab_w);
    let w = if index + 1 == count {
        (TAB_BOX_X + box_w).saturating_sub(x)
    } else {
        tab_w
    };
    Region::new(x, TAB_Y, w, TAB_H)
}

pub fn list_top(with_tabs: bool) -> u16 {
    if with_tabs {
        LIST_TOP_WITH_TABS
    } else {
        LIST_TOP_NO_TABS
    }
}

pub fn list_row_region_from(top: u16, index: usize) -> Region {
    Region::new(
        CONTENT_X,
        top + (index as u16).saturating_mul(ROW_STRIDE),
        CONTENT_W,
        ROW_H,
    )
}

pub fn list_row_region(index: usize) -> Region {
    list_row_region_from(LIST_TOP_WITH_TABS, index)
}

pub fn list_region_from(top: u16, rows: usize) -> Region {
    Region::new(
        CONTENT_X,
        top,
        CONTENT_W,
        ROW_STRIDE.saturating_mul(rows as u16),
    )
}

pub fn list_region(rows: usize) -> Region {
    list_region_from(LIST_TOP_WITH_TABS, rows)
}

pub fn visible_rows_from(top: u16) -> usize {
    let available = CONTENT_BOTTOM.saturating_sub(top);
    (available / ROW_STRIDE).max(1) as usize
}

pub fn visible_rows() -> usize {
    visible_rows_from(LIST_TOP_WITH_TABS)
}

pub fn reader_list_top_with_tabs() -> u16 {
    READER_LIST_TOP_WITH_TABS
}

pub fn reader_visible_rows_from(top: u16) -> usize {
    let available = READER_CONTENT_BOTTOM.saturating_sub(top);
    (available / READER_ROW_STRIDE).max(1) as usize
}

pub fn reader_visible_rows() -> usize {
    reader_visible_rows_from(READER_LIST_TOP_WITH_TABS)
}

pub fn reader_list_row_region_from(top: u16, index: usize) -> Region {
    Region::new(
        CONTENT_X,
        top + (index as u16).saturating_mul(READER_ROW_STRIDE),
        CONTENT_W,
        READER_ROW_H,
    )
}

pub fn reader_list_row_region(index: usize) -> Region {
    reader_list_row_region_from(READER_LIST_TOP_WITH_TABS, index)
}

pub fn reader_list_region_from(top: u16, rows: usize) -> Region {
    Region::new(
        CONTENT_X,
        top,
        CONTENT_W,
        READER_ROW_STRIDE.saturating_mul(rows as u16),
    )
}

pub fn reader_list_region(rows: usize) -> Region {
    reader_list_region_from(READER_LIST_TOP_WITH_TABS, rows)
}

pub fn draw_header(strip: &mut StripBuffer, title: &str, status: &str) {
    let header = Region::new(0, HEADER_Y, SCREEN_W, HEADER_H);
    if header.intersects(strip.logical_window()) {
        header
            .to_rect()
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::Off))
            .draw(strip)
            .unwrap();
    }

    BitmapLabel::new(header_title_region(), title, fonts::ui_heading_font_fixed())
        .alignment(Alignment::CenterLeft)
        .weight(BitmapTextWeight::SemiBold)
        .draw(strip)
        .unwrap();

    if !status.is_empty() {
        BitmapLabel::new(header_status_region(), status, fonts::chrome_font())
            .alignment(Alignment::CenterRight)
            .weight(BitmapTextWeight::Medium)
            .draw(strip)
            .unwrap();
    }

    // Heavy rule inset from the edges, as on Home.
    let rule = Region::new(
        HEADER_RULE_X,
        HEADER_RULE_Y - 1,
        SCREEN_W - HEADER_RULE_X * 2,
        2,
    );
    if rule.intersects(strip.logical_window()) {
        rule.to_rect()
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
            .draw(strip)
            .unwrap();
    }
}

pub fn draw_header_with_dynamic_status<const N: usize>(
    strip: &mut StripBuffer,
    title: &str,
    status: &BitmapDynLabel<N>,
) {
    draw_header(strip, title, "");
    status.draw(strip).unwrap();
}

pub fn draw_tab_strip(strip: &mut StripBuffer, tabs: &[&str], selected: usize) {
    draw_boxed_tabs(strip, tabs, selected);
}

/// Boxed tab control from the design: one outlined box split into equal
/// segments, the current tab filled dark.
pub fn draw_boxed_tabs(strip: &mut StripBuffer, tabs: &[&str], selected: usize) {
    if tabs.is_empty() {
        return;
    }

    let strip_region = Region::new(0, TAB_Y, SCREEN_W, TAB_H);
    if strip_region.intersects(strip.logical_window()) {
        strip_region
            .to_rect()
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::Off))
            .draw(strip)
            .unwrap();
    }

    let active_idx = selected.min(tabs.len().saturating_sub(1));
    for (idx, tab) in tabs.iter().enumerate() {
        let r = tab_region(idx, tabs.len());
        let active = idx == active_idx;
        if active {
            r.to_rect()
                .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
                .draw(strip)
                .unwrap();
        }
        if idx > 0 {
            Region::new(r.x, r.y, 2, r.h)
                .to_rect()
                .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
                .draw(strip)
                .unwrap();
        }

        BitmapLabel::new(r, tab, fonts::ui_body_font_fixed())
            .alignment(Alignment::Center)
            .inverted(active)
            .weight(BitmapTextWeight::SemiBold)
            .draw(strip)
            .unwrap();
    }

    Region::new(TAB_BOX_X, TAB_Y, SCREEN_W - TAB_BOX_X * 2, TAB_H)
        .to_rect()
        .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 2))
        .draw(strip)
        .unwrap();
}

pub fn draw_row(
    strip: &mut StripBuffer,
    row: Region,
    label: &str,
    value: &str,
    tone: CrossInkRowTone,
) {
    let selected = tone == CrossInkRowTone::Selected;
    let section = tone == CrossInkRowTone::Section;
    let label_font = if section {
        fonts::chrome_font()
    } else {
        fonts::ui_list_font_fixed()
    };
    let value_font = fonts::ui_list_font_fixed();

    if row.intersects(strip.logical_window()) {
        fill(strip, row, BinaryColor::Off);
        if selected {
            // Design: the focused row is filled dark.
            fill(strip, row, BinaryColor::On);
        } else if !section {
            hairline(strip, row);
        }
    }

    let pad = ROW_TEXT_PAD_X;
    let label_region = Region::new(
        row.x + pad,
        row.y,
        row.w
            .saturating_sub(pad * 2)
            .saturating_sub(if value.is_empty() {
                0
            } else {
                VALUE_W + VALUE_PAD
            }),
        row.h,
    );
    BitmapLabel::new(label_region, label, label_font)
        .alignment(if section {
            Alignment::BottomLeft
        } else {
            Alignment::CenterLeft
        })
        .inverted(selected)
        .weight(if section || selected {
            BitmapTextWeight::SemiBold
        } else {
            BitmapTextWeight::Medium
        })
        .draw(strip)
        .unwrap();

    if value.is_empty() {
        return;
    }

    let value_region = Region::new(
        row.x + row.w.saturating_sub(VALUE_W + pad),
        row.y,
        VALUE_W,
        row.h,
    );

    if selected {
        // Value in an outlined pill on the dark row.
        let pill = Region::new(
            value_region.x + value_region.w.saturating_sub(SELECTED_VALUE_PILL_W),
            value_region.y + 6,
            SELECTED_VALUE_PILL_W,
            value_region.h.saturating_sub(12),
        );
        pill.to_rect()
            .into_styled(PrimitiveStyle::with_stroke(BinaryColor::Off, 2))
            .draw(strip)
            .unwrap();
        BitmapLabel::new(pill, value, value_font)
            .alignment(Alignment::Center)
            .inverted(true)
            .weight(BitmapTextWeight::SemiBold)
            .draw(strip)
            .unwrap();
    } else {
        BitmapLabel::new(value_region, value, value_font)
            .alignment(Alignment::CenterRight)
            .weight(BitmapTextWeight::Medium)
            .draw(strip)
            .unwrap();
    }
}

/// Horizontal text inset inside list rows, so text clears the dark fill.
pub const ROW_TEXT_PAD_X: u16 = 10;

fn fill(strip: &mut StripBuffer, region: Region, color: BinaryColor) {
    if region.w == 0 || region.h == 0 || !region.intersects(strip.logical_window()) {
        return;
    }
    region
        .to_rect()
        .into_styled(PrimitiveStyle::with_fill(color))
        .draw(strip)
        .unwrap();
}

fn hairline(strip: &mut StripBuffer, row: Region) {
    fill(
        strip,
        Region::new(row.x, row.y + row.h.saturating_sub(1), row.w, 1),
        BinaryColor::On,
    );
}

pub fn clear_row(strip: &mut StripBuffer, row: Region) {
    if row.intersects(strip.logical_window()) {
        row.to_rect()
            .into_styled(PrimitiveStyle::with_fill(BinaryColor::Off))
            .draw(strip)
            .unwrap();
    }
}

pub fn draw_list_item(
    strip: &mut StripBuffer,
    row: Region,
    title: &str,
    detail: &str,
    selected: bool,
) {
    if row.intersects(strip.logical_window()) {
        row.to_rect()
            .into_styled(PrimitiveStyle::with_fill(if selected {
                BinaryColor::On
            } else {
                BinaryColor::Off
            }))
            .draw(strip)
            .unwrap();
    }

    if !selected {
        hairline(strip, row);
    }
    let pad = ROW_TEXT_PAD_X;
    let title_w = if detail.is_empty() {
        row.w.saturating_sub(pad * 2)
    } else {
        row.w.saturating_sub(VALUE_W + VALUE_PAD + pad * 2)
    };
    let title_region = Region::new(row.x + pad, row.y, title_w, row.h);
    BitmapLabel::new(title_region, title, fonts::ui_list_font_fixed())
        .alignment(Alignment::CenterLeft)
        .inverted(selected)
        .weight(if selected {
            BitmapTextWeight::SemiBold
        } else {
            BitmapTextWeight::Medium
        })
        .draw(strip)
        .unwrap();

    if !detail.is_empty() {
        let detail_region = Region::new(
            row.x + row.w.saturating_sub(VALUE_W + pad),
            row.y,
            VALUE_W,
            row.h,
        );
        BitmapLabel::new(detail_region, detail, fonts::ui_list_font_fixed())
            .alignment(Alignment::CenterRight)
            .inverted(selected)
            .weight(if selected {
                BitmapTextWeight::SemiBold
            } else {
                BitmapTextWeight::Medium
            })
            .draw(strip)
            .unwrap();
    }
}

/// Row for a two-line list item: name on top, description underneath.
pub fn two_line_row_region(top: u16, index: usize) -> Region {
    let h = crate::vaachak_x4::ui::ui_metrics::TWO_LINE_ROW_H;
    Region::new(
        CONTENT_X,
        top + (index as u16).saturating_mul(h),
        CONTENT_W,
        h.saturating_sub(4),
    )
}

/// Two-line list item. The description sits under the name instead of in a
/// right-hand column, so neither is squeezed; both end in "..." if too long.
pub fn draw_two_line_item(
    strip: &mut StripBuffer,
    row: Region,
    title: &str,
    detail: &str,
    selected: bool,
) {
    if row.intersects(strip.logical_window()) {
        row.to_rect()
            .into_styled(PrimitiveStyle::with_fill(if selected {
                BinaryColor::On
            } else {
                BinaryColor::Off
            }))
            .draw(strip)
            .unwrap();
        if !selected {
            Region::new(row.x, row.y + row.h.saturating_sub(1), row.w, 1)
                .to_rect()
                .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
                .draw(strip)
                .unwrap();
        }
    }

    let title_font = fonts::ui_list_section_font_fixed();
    let detail_font = fonts::chrome_font();
    let pad_x: u16 = 10;
    let text_w = row.w.saturating_sub(pad_x * 2);
    let block_h = title_font.line_height + 2 + detail_font.line_height;
    let top = row.y + row.h.saturating_sub(block_h) / 2;

    BitmapLabel::new(
        Region::new(row.x + pad_x, top, text_w, title_font.line_height),
        title,
        title_font,
    )
    .alignment(Alignment::CenterLeft)
    .inverted(selected)
    .weight(BitmapTextWeight::Medium)
    .draw(strip)
    .unwrap();

    if !detail.is_empty() {
        BitmapLabel::new(
            Region::new(
                row.x + pad_x,
                top + title_font.line_height + 2,
                text_w,
                detail_font.line_height,
            ),
            detail,
            detail_font,
        )
        .alignment(Alignment::CenterLeft)
        .inverted(selected)
        .weight(BitmapTextWeight::Regular)
        .draw(strip)
        .unwrap();
    }
}

/// Library row from the design: title on top, details (type, chapter,
/// label) underneath; the selected row is filled dark, others get a
/// hairline underneath.
pub fn draw_reader_compact_item(
    strip: &mut StripBuffer,
    row: Region,
    title: &str,
    detail: &str,
    selected: bool,
) {
    draw_two_line_item(strip, row, title, detail, selected);
}

pub fn draw_reader_tabs(strip: &mut StripBuffer, selected: usize) {
    draw_tab_strip(strip, &READER_TABS, selected);
}

pub fn draw_reader_tabs_focused(strip: &mut StripBuffer, selected: usize, _focus_tabs: bool) {
    // The current tab stays filled either way; when the list has the focus
    // its selected row is highlighted, which shows where Up/Down will go.
    draw_boxed_tabs(strip, &READER_TABS, selected);
}

pub fn draw_navigation_row(
    strip: &mut StripBuffer,
    visible_index: usize,
    title: &str,
    detail_or_value: &str,
    selected: bool,
    with_tabs: bool,
) {
    let row = list_row_region_from(list_top(with_tabs), visible_index);
    draw_row(
        strip,
        row,
        title,
        detail_or_value,
        if selected {
            CrossInkRowTone::Selected
        } else {
            CrossInkRowTone::Normal
        },
    );
}

pub fn draw_status_message(strip: &mut StripBuffer, line1: &str, line2: &str, with_tabs: bool) {
    draw_empty_state(strip, list_top(with_tabs), line1, line2);
}

pub fn draw_reader_status_message(strip: &mut StripBuffer, line1: &str, line2: &str) {
    draw_empty_state(strip, READER_LIST_TOP_WITH_TABS, line1, line2);
}

// ---------------------------------------------------------------------------
// Page body building blocks. Every internal page lays its body out from
// BODY_TOP down with these, so detail screens look like Settings and Library.
// ---------------------------------------------------------------------------

/// First y of a page body under the header (no tabs).
pub const BODY_TOP: u16 = LIST_TOP_NO_TABS;
pub const BODY_X: u16 = CONTENT_X;
pub const BODY_W: u16 = CONTENT_W;
/// Last usable y of a page body, clear of the button footer.
pub const BODY_BOTTOM: u16 = CONTENT_BOTTOM;
/// Gap between body blocks (after a group of info rows, before a section).
pub const BLOCK_GAP: u16 = 14;

/// Height of a label/value info row.
pub fn info_row_h() -> u16 {
    fonts::ui_body_font_fixed().line_height + 16
}

/// Small semibold section label ("TODAY", "CONNECTION"). Returns the next y.
pub fn draw_section_label(strip: &mut StripBuffer, y: u16, text: &str) -> u16 {
    let font = fonts::chrome_font();
    BitmapLabel::new(Region::new(BODY_X, y, BODY_W, font.line_height), text, font)
        .alignment(Alignment::CenterLeft)
        .weight(BitmapTextWeight::SemiBold)
        .draw(strip)
        .unwrap();
    y + font.line_height + 4
}

/// Read-only label/value row with a hairline underneath. The label is
/// regular, the value semibold and right-aligned; a long value ends in "...".
/// Returns the next y.
pub fn draw_info_row(strip: &mut StripBuffer, y: u16, label: &str, value: &str) -> u16 {
    let font = fonts::ui_body_font_fixed();
    let h = info_row_h();
    let row = Region::new(BODY_X, y, BODY_W, h);
    fill(strip, row, BinaryColor::Off);
    hairline(strip, row);

    let pad = ROW_TEXT_PAD_X;
    let label_w = font.measure_str(label).min(BODY_W / 2);
    BitmapLabel::new(Region::new(BODY_X + pad, y, label_w + 2, h), label, font)
        .alignment(Alignment::CenterLeft)
        .weight(BitmapTextWeight::Regular)
        .draw(strip)
        .unwrap();

    let value_x = BODY_X + pad + label_w + 16;
    let value_w = (BODY_X + BODY_W).saturating_sub(value_x + pad);
    BitmapLabel::new(Region::new(value_x, y, value_w, h), value, font)
        .alignment(Alignment::CenterRight)
        .weight(BitmapTextWeight::SemiBold)
        .draw(strip)
        .unwrap();
    y + h
}

/// Selectable action row (label left, value right). Selected rows are
/// filled dark like Settings. Returns the next y.
pub fn draw_action_row(
    strip: &mut StripBuffer,
    y: u16,
    label: &str,
    value: &str,
    selected: bool,
) -> u16 {
    let row = Region::new(BODY_X, y, BODY_W, ROW_H);
    draw_row(
        strip,
        row,
        label,
        value,
        if selected {
            CrossInkRowTone::Selected
        } else {
            CrossInkRowTone::Normal
        },
    );
    y + ROW_STRIDE
}

/// Outlined note box (2px). The first line is semibold. Returns the next y.
pub fn draw_note_box(strip: &mut StripBuffer, y: u16, lines: &[&str]) -> u16 {
    let font = fonts::chrome_font();
    let lines_n = lines.iter().filter(|l| !l.is_empty()).count() as u16;
    if lines_n == 0 {
        return y;
    }
    let h = font.line_height * lines_n + 20;
    let note = Region::new(BODY_X, y, BODY_W, h);
    fill(strip, note, BinaryColor::Off);
    note.to_rect()
        .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 2))
        .draw(strip)
        .unwrap();
    let mut ly = y + 10;
    for (i, line) in lines.iter().filter(|l| !l.is_empty()).enumerate() {
        BitmapLabel::new(
            Region::new(BODY_X + 12, ly, BODY_W.saturating_sub(24), font.line_height),
            line,
            font,
        )
        .alignment(Alignment::CenterLeft)
        .weight(if i == 0 {
            BitmapTextWeight::SemiBold
        } else {
            BitmapTextWeight::Regular
        })
        .draw(strip)
        .unwrap();
        ly += font.line_height;
    }
    y + h
}

/// Empty or waiting state: a semibold line and a plain hint under it.
/// Returns the next y.
pub fn draw_empty_state(strip: &mut StripBuffer, y: u16, title: &str, hint: &str) -> u16 {
    let title_font = fonts::ui_list_section_font_fixed();
    let hint_font = fonts::chrome_font();
    let mut y = y + 8;
    BitmapLabel::new(
        Region::new(BODY_X + ROW_TEXT_PAD_X, y, BODY_W, title_font.line_height),
        title,
        title_font,
    )
    .alignment(Alignment::CenterLeft)
    .weight(BitmapTextWeight::SemiBold)
    .draw(strip)
    .unwrap();
    y += title_font.line_height + 6;
    if !hint.is_empty() {
        BitmapLabel::new(
            Region::new(BODY_X + ROW_TEXT_PAD_X, y, BODY_W, hint_font.line_height),
            hint,
            hint_font,
        )
        .alignment(Alignment::CenterLeft)
        .weight(BitmapTextWeight::Regular)
        .draw(strip)
        .unwrap();
        y += hint_font.line_height;
    }
    y
}

/// Word-wraps `text` to the body width. Returns the next y; stops at `bottom`.
pub fn draw_wrapped(
    strip: &mut StripBuffer,
    y: u16,
    bottom: u16,
    text: &str,
    font: &'static crate::vaachak_x4::x4_apps::fonts::bitmap::BitmapFont,
    weight: BitmapTextWeight,
) -> u16 {
    let x = BODY_X + ROW_TEXT_PAD_X;
    let w = BODY_W.saturating_sub(ROW_TEXT_PAD_X * 2);
    let mut y = y;
    let mut line = alloc::string::String::new();
    let flush = |line: &mut alloc::string::String, y: &mut u16, strip: &mut StripBuffer| -> bool {
        if line.is_empty() {
            return true;
        }
        if *y + font.line_height > bottom {
            return false;
        }
        BitmapLabel::new(Region::new(x, *y, w, font.line_height), line.as_str(), font)
            .alignment(Alignment::CenterLeft)
            .weight(weight)
            .draw(strip)
            .unwrap();
        *y += font.line_height + 4;
        line.clear();
        true
    };
    for word in text.split_whitespace() {
        let candidate = if line.is_empty() {
            font.measure_str(word)
        } else {
            font.measure_str(line.as_str())
                .saturating_add(font.advance(' ') as u16)
                .saturating_add(font.measure_str(word))
        };
        if !line.is_empty() && candidate > w && !flush(&mut line, &mut y, strip) {
            return y;
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    flush(&mut line, &mut y, strip);
    y
}

/// One-line hint just above the button footer (game and tool controls),
/// with a hairline above it so it reads as part of the footer area.
pub fn draw_hint_line(strip: &mut StripBuffer, text: &str) {
    let font = fonts::chrome_font();
    let y = SCREEN_H.saturating_sub(FOOTER_RESERVED_H + font.line_height + 12);
    fill(
        strip,
        Region::new(BODY_X, y.saturating_sub(6), BODY_W, font.line_height + 10),
        BinaryColor::Off,
    );
    fill(
        strip,
        Region::new(BODY_X, y.saturating_sub(6), BODY_W, 1),
        BinaryColor::On,
    );
    BitmapLabel::new(
        Region::new(BODY_X + ROW_TEXT_PAD_X, y, BODY_W, font.line_height),
        text,
        font,
    )
    .alignment(Alignment::CenterLeft)
    .weight(BitmapTextWeight::Regular)
    .draw(strip)
    .unwrap();
}

/// Loading line used while a book opens or caches: semibold message on the
/// left, percentage on the right, and a thin bar underneath when there is
/// room. Replaces the old monospace "Loading...25%".
pub fn draw_loading_panel(strip: &mut StripBuffer, region: Region, msg: &str, pct: u8) {
    let font = fonts::chrome_font();
    fill(strip, region, BinaryColor::Off);
    let text_h = font.line_height.min(region.h);
    let text = Region::new(region.x + 2, region.y, region.w.saturating_sub(4), text_h);
    BitmapLabel::new(text, msg, font)
        .alignment(Alignment::CenterLeft)
        .weight(BitmapTextWeight::SemiBold)
        .draw(strip)
        .unwrap();
    let mut pct_label = BitmapDynLabel::<8>::new(text, font).alignment(Alignment::CenterRight);
    let _ = core::fmt::Write::write_fmt(&mut pct_label, format_args!("{}%", pct.min(100)));
    pct_label.draw(strip).unwrap();
    if region.h >= text_h + 8 {
        let bar = Region::new(
            region.x + 2,
            region.y + text_h + 3,
            region.w.saturating_sub(4),
            4,
        );
        bar.to_rect()
            .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1))
            .draw(strip)
            .unwrap();
        let w = (u32::from(bar.w) * u32::from(pct.min(100)) / 100) as u16;
        fill(strip, Region::new(bar.x, bar.y, w, bar.h), BinaryColor::On);
    }
}
