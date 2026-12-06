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

## Not done

Nothing beyond step 1. No file under `crates/ui-egui/src` mirrors yet.
