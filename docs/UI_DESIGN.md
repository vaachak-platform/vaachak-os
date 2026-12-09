# UI design system

Vaachak OS uses one design language on every screen: Home, Library, Reader, Settings, network pages, tools and games. It is built for 1-bit e-ink: solid black and white, no grey fills, heavy rules instead of shadows, and large type. This page is the reference for anyone adding or changing a screen.

## Type

- **Family:** Atkinson Hyperlegible Next, Regular and SemiBold, rasterised to 1-bit at build time (`build.rs`). Book text uses the reader's own fonts and is separate from OS chrome.
- **Roles and sizes (px):**

| Role | Use | X4 | Sticky |
|---|---|---|---|
| chrome | Status text, section labels, details, notes, footer | 19 | 22 |
| body | Info rows, paragraphs | 23 | 26 |
| heading | Page titles, large clock | 27 | 31 |
| list | List and settings rows | 28 | 32 |

- Headings and selected rows use SemiBold. Never use a heavier weight; Bold reads as smudged on e-ink.
- Sizes per board come from `build.rs` (`UI_PX_X4`, `UI_PX_STICKY`); geometry per board comes from `ui/ui_metrics.rs` (`by_board`). Never hard-code a board difference in a screen.

## Page anatomy

```
┌──────────────────────────────────────────┐
│ Title                        status / clock│  header, heading font SemiBold
│ ════════════════════════════════════════ │  2px rule, inset 16px
│ ┌────────┬────────┬────────┬────────┐    │  boxed tabs (optional)
│ │ Recent │▓Books ▓│ Files  │ Saved  │    │
│ └────────┴────────┴────────┴────────┘    │
│ SECTION LABEL                             │  chrome font, SemiBold, caps
│ Label                              Value │  info row, hairline under
│ ▓▓ Selected row ▓▓▓▓▓▓▓▓▓▓▓▓ [ Value ] ▓ │  selected row: dark fill
│ ┌──────────────────────────────────────┐ │
│ │ Note title                            │ │  note box, 2px outline
│ │ Explanation in plain language.        │ │
│ └──────────────────────────────────────┘ │
│ ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ │  footer: 2px rule
│ Back      ( Select )      ‹ Prev  Next › │  Select in a filled pill
└──────────────────────────────────────────┘
```

## Components

All shared drawing lives in `target-xteink-x4/src/vaachak_x4/ui/crossink_internal.rs`. Use these instead of drawing chrome by hand.

| Component | Function | Notes |
|---|---|---|
| Header | `draw_header` | Title left, status right (battery, "Wi-Fi off", clock when live), 2px inset rule |
| Tabs | `draw_boxed_tabs` / `draw_tab_strip` | One outlined box split evenly; current tab filled dark with white text |
| List row | `draw_row`, `draw_list_item` | Selected: dark fill, SemiBold white text, value in an outlined pill. Others: hairline underneath |
| Two-line row | `draw_two_line_item` | Title on top, detail underneath (Library, Home categories, tools) |
| Section label | `draw_section_label` | Short caps label above a group: TODAY, WI-FI, SYNC |
| Info row | `draw_info_row` | Read-only label (Regular) and value (SemiBold, right), hairline underneath |
| Action row | `draw_action_row` | Selectable label/value row with the list-row selection style |
| Note box | `draw_note_box` | 2px outline; first line SemiBold. Hints, results, what to do next |
| Empty state | `draw_empty_state` | SemiBold line plus a plain hint: "Set the date first" / "Sync Date & Time once…" |
| Wrapped text | `draw_wrapped` | Word-wrapped paragraph inside the body width |
| Footer | `widgets/button_feedback.rs` | 2px rule, no boxes, the Select action in a filled pill |
| Options sheet | `widgets/quick_menu.rs` | Bottom sheet with a heavy top rule; cycle values shown as `‹ value ›` |

## Layout rules

- Body starts at `BODY_TOP` and ends at `BODY_BOTTOM`, clear of the footer. Horizontal margins are `BODY_X` / `BODY_W`; text inside rows is inset by `ROW_TEXT_PAD_X`.
- Separate groups with `BLOCK_GAP`. Do not draw boxes around every value; use hairlines and section labels.
- Only one thing is dark at a time in a list: the focused row. Today in the calendar and the current tab are the other dark fills.
- Home is the only screen with cards. Its Continue card is always dark with a white inner frame when focused.

## Text

- Plain language, sentence case. Say what happened and what to do: "No networks found. Move closer to the router and scan again."
- Never show file paths, error codes or internal names unless the user needs them to fix something on the SD card.
- Book titles come from the book's metadata (`choose_title`); types are EPUB, TXT or File (`book_type_label`), the same on every tab.

## Power and refresh

- Prefer partial refresh of the rows that changed (`request_*_redraw` helpers); full refresh only on page change.
- Wi-Fi is off unless the screen needs it, and the header says "Wi-Fi off" where that matters.

## Checking a change

There is no desktop simulator. Build, flash the X4 (`scripts/flash_x4_vaachak_app0.sh`) and photograph every changed screen for the pull request.
