# Right-to-left layout: where it stands

Arabic is registered (core `Language::Arabic`, interface `Lang::Arabic`, catalogs
`translations/ui/ar.po` and `translations/project/ar.po` complete). The layout is not
mirrored yet.

## The shape of the work

egui has no document-level direction. Measured on this tree: `ui.horizontal(` appears
408 times, `ui.horizontal_top(` 20, `ui.horizontal_wrapped(` 32, and an explicit
`Layout::left_to_right` only 15 times. So the rows that carry text are `ui.horizontal`
calls, and that is the surface to change: 460 call sites, not 118 files of layout code.

`ui.horizontal` is `with_layout(Layout::left_to_right(Align::Center))` plus the row's
height bookkeeping. A wrapper on the same pattern, reading the direction from
`lang::is_rtl()`, keeps that bookkeeping and adds nothing else.

1. `Lang::is_rtl()` and `Language::is_rtl()` exist and answer for Arabic alone.
2. One helper, `lang::row()` (and `lang::row_min()`), returns
   `Layout::left_to_right(Align::Center)` or `Layout::right_to_left(Align::Center)`
   from that. Every `Layout::left_to_right(...)` at a row that carries text is
   replaced by it.
3. Text alignment follows the same flag: labels sit at the far edge, numbers keep
   their own order.
4. Panels that are laid out by hand in absolute rectangles (`dock.rs`, `footer.rs`,
   the ribbon) mirror their x positions: `x' = width - x - w`.
5. Canvas and 3D view are never mirrored: geometry stays as it is; only the panels
   around it change.

## Order

Start with the panels that carry the most words (ribbon, properties, project
browser, dialogs), then the canvas overlays. Each step is checked in the running app
with Arabic on and English on, to keep English unchanged.

## Done

- `Lang::is_rtl()` and `Language::is_rtl()`.
- `lang::Rows`: `row`, `row_top` and `row_wrapped` on `egui::Ui`. When the language is not
  right to left they call `ui.horizontal`, `horizontal_top` and `horizontal_wrapped`
  themselves, so the English interface is built exactly as before; when it is, they build
  the same row with `Layout::right_to_left`.
- All 460 call sites converted: no `ui.horizontal`, `horizontal_top` or
  `horizontal_wrapped` is left in `crates/ui-egui/src` (86 files changed, 85 of them with
  `use crate::lang::Rows;` added).

- The hand-positioned text on the view control bar's menu buttons (`footer.rs`): the name
  starts at the right edge and the menu's mark at the left when the language is right to
  left. Measured on this tree, hand-painted text is rare: 19 `galley` calls, and most of
  them are on the canvas, where the model's own geometry is drawn and nothing is mirrored.

## Not done

- Text alignment inside a mirrored row: a label still sits at the start of the row, which is
  now the right; a number beside it keeps its own order. That needs the same flag at the
  widget level.
- Docking is not mirrored, on purpose: `dock.rs` places sheets and floating views where the
  pointer put them, and that is the user's own geometry, not text. Mirroring it would move
  a panel the user dragged to the left over to the right.
- Text typed into a one-line field: `lang::field` is `TextEdit::singleline` with
  `horizontal_align(RIGHT)` when the language is right to left, and all 203 call sites go
  through it, and `lang::area` is the same for `TextEdit::multiline` (10 files).
- Bidi reordering inside one line of mixed Arabic and Latin is a deeper limit of the
  widget, not something a flag fixes.
- Nothing has been run: this tree cannot be compiled on the machine it was written on
  (bimcraft-core dies for want of memory).
