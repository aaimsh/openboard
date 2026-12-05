# Vendored crates

Two crates are vendored with small, marked patches (search for `OpenBoard patch`). Both are pulled in
through `[patch.crates-io]` in `../Cargo.toml`, so every crate in the graph uses the patched copy.
When moving the gpui-kit pin, diff these against the new upstream versions and carry the patches.

## gpui-bidi 0.1.2 (MIT, https://crates.io/crates/gpui-bidi)

Right-to-left index/x mapping, logical-order wrapping and multi-style row painting for GPUI.

- Removed its `IntoElement` impl for `RtlText`, which conflicts with gpui-pre 0.3.15's blanket impl.
- `with_levels_in`: levels resolved in a given paragraph direction.
- Strong caret: an offset between runs of different direction sits on the side whose level is
  closer to the paragraph's (as Pango and ICU do), so every offset has one place, every place has an
  offset, and clicks and visual arrow steps reach all of them. `index_for_x` picks the nearest caret
  place.
- Ligatures (lam-alef, the font's own) get a caret place per letter, the advance shared equally.
- Tests for each, next to the crate's own.

## gpui-base 0.12.0 (Apache-2.0, part of gpui-kit)

The kit's text inputs (`Input`, `Textarea`).

- `InputLine` keeps a `gpui_bidi::VisualMap` for rows holding right-to-left text; `x_for_index`,
  `closest_index_for_x` and `index_for_x` go through it (caret, clicks, IME bounds).
- Selection and highlight rectangles: a range across a direction change paints as several
  stretches (`layout_range_corners`, `layout_match_range`).
- Left and Right move visually through right-to-left rows (`visual_step` in `movement.rs`).
- A single-line field with the default alignment starts at the edge its text reads from.
- Backspace after an Arabic mark removes only the mark.
- `range_rects` (doc-hidden): a test seam that returns the rectangles a range is painted as.

`git diff --no-index` against the published crate shows the whole patch.
