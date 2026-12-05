# Vendored crates

Four crates are vendored with small, marked patches (search for `OpenBoard patch`). Both are pulled in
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

## gpui-pre-windows 0.3.15 (Apache-2.0, GPUI's Windows backend)

DirectWrite line layout (`src/direct_write.rs`, `DrawGlyphRun`).

- Glyphs are placed from the run's baseline origin in the run's own direction. DirectWrite hands a
  right-to-left run over in logical order with its origin at the run's right edge; upstream laid
  every run out left to right from the running width, so Arabic words came out with their letters
  in reverse order. Right-to-left runs are returned in visual (x-ascending) order with logical
  indices, as the macOS and Linux shapers return them, and a line's runs are sorted by x.
- A line whose first strong letter is right-to-left is laid out as a right-to-left paragraph (as
  Core Text and cosmic-text do): measured left to right, then given that width and laid out from
  its right edge. Upstream always used a left-to-right paragraph, so `راجع WEB-12 اليوم` put its
  first word on the left.
- Found by the Arabic display checks (D2, D4) and editing checks (E2 to E5, E7, E8) on the Windows
  CI runner, once the tests used the real DirectWrite text system.

## gpui-pre-apple 0.3.15 (Apache-2.0, GPUI's shared Apple text and rendering)

Core Text line layout (`src/text_system.rs`, `layout_line`).

- A glyph's vertical offset changes sign: Core Text's y grows upward, GPUI's downward. Upstream kept
  the sign, so the marks a font raises (fatha, damma, shadda, sukun) were drawn lowered by as much,
  inside their letters. Found by the owner on a Mac; check D9 now covers it on every platform.

