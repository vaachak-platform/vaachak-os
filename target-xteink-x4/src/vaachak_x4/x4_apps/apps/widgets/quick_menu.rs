use embedded_graphics::{pixelcolor::BinaryColor, prelude::*, primitives::PrimitiveStyle};

use crate::vaachak_x4::x4_apps::fonts::bitmap::BitmapFont;
use crate::vaachak_x4::x4_apps::ui::stack_fmt::StackFmt;
use crate::vaachak_x4::x4_apps::ui::{Alignment, Region, wrap_next, wrap_prev};
use crate::vaachak_x4::x4_kernel::board::SCREEN_W;
use crate::vaachak_x4::x4_kernel::board::action::Action;
use crate::vaachak_x4::x4_kernel::drivers::strip::StripBuffer;
use crate::vaachak_x4::x4_kernel::drivers::touch::TouchPoint;
pub use crate::vaachak_x4::x4_kernel::kernel::app::{
    MAX_APP_ACTIONS, QuickAction, QuickActionKind,
};

use super::bitmap_label::{BitmapLabel, BitmapTextWeight};

// Bottom sheet from the design: a heavy rule across the top, a "Reading"
// heading, then rows of label and value; ‹ › around the value of the row
// being changed. The sheet scrolls when there are more rows than fit.
const SHEET_X: u16 = 20;
const SHEET_W: u16 = SCREEN_W - SHEET_X * 2;
const SHEET_HEAD_H: u16 = 48;
const ITEM_H: u16 = 48;
const ITEM_STRIDE: u16 = ITEM_H;
const VISIBLE_ROWS: usize = 9;
const FOOTER_H: u16 = super::button_feedback::BUTTON_BAR_H;
const ARROW_W: u16 = 22;
const VALUE_BOX_W: u16 = 150;

const NUM_CORE: usize = 2; // Refresh + Go Home
const MAX_ITEMS: usize = MAX_APP_ACTIONS + NUM_CORE;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuickMenuResult {
    Consumed,
    Close,
    RefreshScreen,
    GoHome,
    AppTrigger(u8),
    AppCycleChanged(u8),
}

#[derive(Clone, Copy)]
enum MenuItemKind {
    AppCycle {
        id: u8,
        value: u8,
        options: &'static [&'static str],
    },
    AppTrigger {
        id: u8,
        display: &'static str,
    },
    CoreRefresh,
    CoreHome,
}

#[derive(Clone, Copy)]
struct MenuItem {
    label: &'static str,
    kind: MenuItemKind,
}

impl MenuItem {
    const EMPTY: Self = Self {
        label: "",
        kind: MenuItemKind::CoreRefresh,
    };
}

pub struct QuickMenu {
    pub open: bool,
    items: [MenuItem; MAX_ITEMS],
    count: usize,
    app_count: usize,
    selected: usize,
    scroll: usize,
    pub title: &'static str,
    pub dirty: bool,
    overlay_region: Region,
    font: Option<&'static BitmapFont>,
}

impl Default for QuickMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl QuickMenu {
    pub const fn new() -> Self {
        Self {
            open: false,
            items: [MenuItem::EMPTY; MAX_ITEMS],
            count: 0,
            app_count: 0,
            selected: 0,
            scroll: 0,
            title: "Options",
            dirty: false,
            overlay_region: Region::new(0, 0, 0, 0),
            font: None,
        }
    }

    pub fn set_chrome_font(&mut self, font: &'static BitmapFont) {
        self.font = Some(font);
    }

    pub fn show(&mut self, app_actions: &[QuickAction]) {
        let n_app = app_actions.len().min(MAX_APP_ACTIONS);
        self.app_count = n_app;

        for (i, a) in app_actions.iter().enumerate().take(n_app) {
            self.items[i] = MenuItem {
                label: a.label,
                kind: match a.kind {
                    QuickActionKind::Cycle { value, options } => MenuItemKind::AppCycle {
                        id: a.id,
                        value,
                        options,
                    },
                    QuickActionKind::Trigger { display } => {
                        MenuItemKind::AppTrigger { id: a.id, display }
                    }
                },
            };
        }

        self.items[n_app] = MenuItem {
            label: "Refresh",
            kind: MenuItemKind::CoreRefresh,
        };
        self.items[n_app + 1] = MenuItem {
            label: "Go to Home",
            kind: MenuItemKind::CoreHome,
        };

        self.count = n_app + NUM_CORE;
        self.selected = 0;
        self.scroll = 0;
        self.open = true;
        self.dirty = true;
        self.overlay_region = Self::compute_region(self.count);
    }

    pub fn hide(&mut self) {
        self.open = false;
        self.dirty = true;
    }

    pub fn region(&self) -> Region {
        self.overlay_region
    }

    pub fn app_cycle_value(&self, id: u8) -> Option<u8> {
        for i in 0..self.app_count {
            if let MenuItemKind::AppCycle {
                id: item_id, value, ..
            } = self.items[i].kind
                && item_id == id
            {
                return Some(value);
            }
        }
        None
    }

    pub fn on_action(&mut self, action: Action) -> QuickMenuResult {
        match action {
            Action::Menu | Action::Back => {
                self.hide();
                QuickMenuResult::Close
            }

            Action::Next => {
                let new = wrap_next(self.selected, self.count);
                if new != self.selected {
                    self.selected = new;
                    self.keep_selected_visible();
                    self.dirty = true;
                }
                QuickMenuResult::Consumed
            }

            Action::Prev => {
                let new = wrap_prev(self.selected, self.count);
                if new != self.selected {
                    self.selected = new;
                    self.keep_selected_visible();
                    self.dirty = true;
                }
                QuickMenuResult::Consumed
            }

            Action::NextJump => self.adjust_selected(1),

            Action::PrevJump => self.adjust_selected(-1),

            Action::Select => self.activate_selected(),
        }
    }

    /// A tap on the open sheet: a row is chosen and activated as OK would
    /// (a setting steps to its next value); a tap above the sheet closes
    /// it. None when the tap lands on the sheet but not on a row.
    pub fn on_tap(&mut self, p: TouchPoint) -> Option<QuickMenuResult> {
        if !self.open {
            return None;
        }
        if p.y < self.overlay_region.y {
            self.hide();
            return Some(QuickMenuResult::Close);
        }
        let visible = self.count.saturating_sub(self.scroll).min(VISIBLE_ROWS);
        for vi in 0..visible {
            let y = self.item_y(vi);
            if p.y >= y && p.y < y + ITEM_H {
                let idx = self.scroll + vi;
                if idx != self.selected {
                    self.selected = idx;
                    self.dirty = true;
                }
                return Some(self.activate_selected());
            }
        }
        None
    }

    fn adjust_selected(&mut self, delta: i8) -> QuickMenuResult {
        let item = &mut self.items[self.selected];
        if let MenuItemKind::AppCycle {
            id,
            ref mut value,
            options,
        } = item.kind
        {
            let max = options.len().saturating_sub(1) as u8;
            if delta > 0 && *value < max {
                *value += 1;
                self.dirty = true;
                return QuickMenuResult::AppCycleChanged(id);
            } else if delta < 0 && *value > 0 {
                *value -= 1;
                self.dirty = true;
                return QuickMenuResult::AppCycleChanged(id);
            }
        }
        QuickMenuResult::Consumed
    }

    fn activate_selected(&mut self) -> QuickMenuResult {
        match &mut self.items[self.selected].kind {
            MenuItemKind::AppCycle { id, value, options } => {
                let len = options.len() as u8;
                if len > 0 {
                    *value = (*value + 1) % len;
                    self.dirty = true;
                    QuickMenuResult::AppCycleChanged(*id)
                } else {
                    QuickMenuResult::Consumed
                }
            }
            MenuItemKind::AppTrigger { id, .. } => {
                let id = *id;
                self.hide();
                QuickMenuResult::AppTrigger(id)
            }
            MenuItemKind::CoreRefresh => {
                self.hide();
                QuickMenuResult::RefreshScreen
            }
            MenuItemKind::CoreHome => {
                self.hide();
                QuickMenuResult::GoHome
            }
        }
    }

    fn keep_selected_visible(&mut self) {
        if self.selected < self.scroll {
            self.scroll = self.selected;
        } else if self.selected >= self.scroll + VISIBLE_ROWS {
            self.scroll = self.selected + 1 - VISIBLE_ROWS;
        }
    }

    fn compute_region(total_items: usize) -> Region {
        // Covers the footer too, so closing the sheet repaints it.
        let rows = total_items.min(VISIBLE_ROWS) as u16;
        let sheet_h = SHEET_HEAD_H + rows * ITEM_STRIDE + 8;
        let y = crate::vaachak_x4::x4_kernel::board::SCREEN_H
            .saturating_sub(FOOTER_H)
            .saturating_sub(sheet_h);
        Region::new(
            0,
            y,
            SCREEN_W,
            crate::vaachak_x4::x4_kernel::board::SCREEN_H.saturating_sub(y),
        )
    }

    fn item_y(&self, visible_index: usize) -> u16 {
        self.overlay_region.y + SHEET_HEAD_H + visible_index as u16 * ITEM_STRIDE
    }

    fn format_value(&self, i: usize, buf: &mut StackFmt<20>) {
        buf.clear();
        match &self.items[i].kind {
            MenuItemKind::AppCycle { value, options, .. } => {
                let idx = *value as usize;
                let text = if idx < options.len() {
                    options[idx]
                } else {
                    "?"
                };
                let _ = core::fmt::Write::write_str(buf, text);
            }
            MenuItemKind::AppTrigger { display, .. } => {
                let _ = core::fmt::Write::write_str(buf, display);
            }
            MenuItemKind::CoreRefresh => {
                let _ = core::fmt::Write::write_str(buf, "Clean screen");
            }
            MenuItemKind::CoreHome => {
                let _ = core::fmt::Write::write_str(buf, "\u{203A}");
            }
        }
    }

    pub fn draw(&self, strip: &mut StripBuffer) {
        if !self.open {
            return;
        }

        let label_font = crate::vaachak_x4::x4_apps::fonts::ui_list_font_fixed();
        let value_font = crate::vaachak_x4::x4_apps::fonts::ui_body_font_fixed();
        let head_font = crate::vaachak_x4::x4_apps::fonts::ui_heading_font_fixed();
        let _ = self.font;

        let outer = self.overlay_region;
        if outer.intersects(strip.logical_window()) {
            outer
                .to_rect()
                .into_styled(PrimitiveStyle::with_fill(BinaryColor::Off))
                .draw(strip)
                .unwrap();
            Region::new(0, outer.y, SCREEN_W, 3)
                .to_rect()
                .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
                .draw(strip)
                .unwrap();
        }

        BitmapLabel::new(
            Region::new(SHEET_X, outer.y + 6, SHEET_W / 2, SHEET_HEAD_H - 8),
            self.title,
            head_font,
        )
        .alignment(Alignment::CenterLeft)
        .weight(BitmapTextWeight::SemiBold)
        .draw(strip)
        .unwrap();
        if self.count > VISIBLE_ROWS {
            let mut pos = StackFmt::<20>::new();
            let _ = core::fmt::Write::write_fmt(
                &mut pos,
                format_args!("{} of {}", self.selected + 1, self.count),
            );
            BitmapLabel::new(
                Region::new(
                    SHEET_X + SHEET_W / 2,
                    outer.y + 6,
                    SHEET_W / 2,
                    SHEET_HEAD_H - 8,
                ),
                pos.as_str(),
                crate::vaachak_x4::x4_apps::fonts::chrome_font(),
            )
            .alignment(Alignment::CenterRight)
            .draw(strip)
            .unwrap();
        }

        let mut val_buf = StackFmt::<20>::new();
        let end = (self.scroll + VISIBLE_ROWS).min(self.count);
        for (vis, i) in (self.scroll..end).enumerate() {
            let selected = i == self.selected;
            let row = Region::new(SHEET_X, self.item_y(vis), SHEET_W, ITEM_H - 2);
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
                    Region::new(row.x, row.y + row.h, row.w, 1)
                        .to_rect()
                        .into_styled(PrimitiveStyle::with_fill(BinaryColor::On))
                        .draw(strip)
                        .unwrap();
                }
            }

            let is_cycle = matches!(self.items[i].kind, MenuItemKind::AppCycle { .. });
            let value_w = if selected && is_cycle {
                VALUE_BOX_W + ARROW_W * 2
            } else {
                VALUE_BOX_W
            };
            let label_w = row.w.saturating_sub(value_w + 24);
            BitmapLabel::new(
                Region::new(row.x + 12, row.y, label_w, row.h),
                self.items[i].label,
                label_font,
            )
            .alignment(Alignment::CenterLeft)
            .inverted(selected)
            .weight(if selected {
                BitmapTextWeight::SemiBold
            } else {
                BitmapTextWeight::Medium
            })
            .draw(strip)
            .unwrap();

            self.format_value(i, &mut val_buf);
            let value_x = row.x + row.w.saturating_sub(value_w + 10);
            if selected && is_cycle {
                BitmapLabel::new(
                    Region::new(value_x, row.y, ARROW_W, row.h),
                    "\u{2039}",
                    value_font,
                )
                .alignment(Alignment::Center)
                .inverted(true)
                .weight(BitmapTextWeight::SemiBold)
                .draw(strip)
                .unwrap();
                let boxr = Region::new(value_x + ARROW_W, row.y + 8, VALUE_BOX_W, row.h - 16);
                boxr.to_rect()
                    .into_styled(PrimitiveStyle::with_stroke(BinaryColor::Off, 2))
                    .draw(strip)
                    .unwrap();
                BitmapLabel::new(boxr, val_buf.as_str(), value_font)
                    .alignment(Alignment::Center)
                    .inverted(true)
                    .weight(BitmapTextWeight::SemiBold)
                    .draw(strip)
                    .unwrap();
                BitmapLabel::new(
                    Region::new(value_x + ARROW_W + VALUE_BOX_W, row.y, ARROW_W, row.h),
                    "\u{203A}",
                    value_font,
                )
                .alignment(Alignment::Center)
                .inverted(true)
                .weight(BitmapTextWeight::SemiBold)
                .draw(strip)
                .unwrap();
            } else {
                BitmapLabel::new(
                    Region::new(value_x, row.y, value_w, row.h),
                    val_buf.as_str(),
                    value_font,
                )
                .alignment(Alignment::CenterRight)
                .inverted(selected)
                .draw(strip)
                .unwrap();
            }
        }
    }
}
