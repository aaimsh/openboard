# Arabic gate (M0): spike results

The question: can GPUI show and edit Arabic and mixed Arabic/English text well enough for OpenBoard
Online, on macOS and Windows, without leaving GPUI? The plan's ladder:

| Rung | Meaning | Time box |
|---|---|---|
| 0 | Stock gpui-kit as is | 2 days with rung 1 |
| 1 | Our own wrappers around stock kit components | |
| 2 | Wrappers plus `gpui-bidi` plus a small vendored `gpui-base` patch | 7 days |
| 3 | A large fork of the kit's text stack | stop, report, the owner decides |
| 4 | Leave GPUI | stop |

The gate passes when every D (display) and E (editing) check holds on macOS and Windows at rung 2 or
lower.

## Result

**Update 2026-12-05.** Passes on Linux and macOS (CI and the owner's check on a Mac, after the
harakat fix). Windows is patched but not verified: the owner chose to skip the Windows checks.
See `m0-report.md`.

**Rung 2.** Rungs 0 and 1 fail editing (below). With the rung 2 patches every D and E check passes on
Linux with the real text system (cosmic-text, the bundled IBM Plex Sans Arabic) and the screenshot
was reviewed by eye. The same tests run on macOS (CoreText) and Windows (DirectWrite) in CI
(`.github/workflows/online.yml`, job `app`); those runs need GitHub Actions turned on for the fork.
Real keyboards and input methods need the manual checklist at the end.

Patch size: `vendor/gpui-base` 162 lines added, 4 changed, in 4 files. `vendor/gpui-bidi` 211 added,
23 changed, most of it tests. Both are listed in `vendor/README.md` and marked `OpenBoard patch`.

## Checks

All run against the five text wrappers in `crates/ob-app/src/text/`, with mixed lines such as
`راجع WEB-12 اليوم`, `Fix the تسجيل الدخول bug`, numbers, marks (harakat), lam-alef and wrapped
paragraphs. Test files: `tests/rtl_display.rs`, `tests/rtl_render.rs`, `tests/rtl_shots.rs`.

| Check | What it proves | Stock kit (rung 0–1) | Rung 2 (Linux) |
|---|---|---|---|
| D1 | Letters join (shaped glyph count below letter count) | pass | pass |
| D2 | Paragraph direction follows its first strong letter | pass with wrappers | pass |
| D3 | Wrapped rows read top to bottom, each from its start edge | pass with wrappers | pass |
| D4 | Latin ids and numbers inside Arabic keep their order | pass | pass |
| D5 | Markdown links, bold and code render in Arabic paragraphs (pixel check) | pass | pass |
| D6 | Truncation keeps the beginning and ends with "…" on the reading side | pass with wrappers | pass |
| D7 | List markers and quote bars sit on the reading side | pass with wrappers | pass |
| D8 | The bundled font is the one used | pass | pass |
| E1 | Typing and Backspace give the right string | **fail**: Backspace after a mark removed the letter too | pass |
| E2 | A single-line field aligns to its first letter's side | **fail**: stayed left | pass |
| E3 | The caret sits at the correct edge of every offset | **fail**: carets collapsed in RTL runs | pass |
| E4 | A click lands in the clicked letter | **fail** | pass |
| E5 | Selection covers exactly the selected glyphs, also across a direction change | **fail** (one rectangle) | pass |
| E6 | Left and Right move visually, reaching every caret place once | **fail**: stuck | pass |
| E7 | Composed (IME) text commits correctly | pass | pass |
| E8 | Editing holds on wrapped rows (caret, clicks, arrows per row) | **fail** | pass |

Screenshot: `docs/rtl/corpus-linux.png` (macOS CI uploads its own as `rtl-macos`; Windows has no
headless renderer in this GPUI, so its run checks positions but saves no picture).

## Choices and known limits

- At a direction change one offset has two possible screen places. We use the strong-caret rule
  (Pango, ICU): the caret takes the side of the lower embedding level. This means every offset has
  exactly one place and arrows visit each place once. It is not the per-platform "affinity" behaviour
  of TextEdit or Notepad, which can differ slightly at those points.
- Ligatures (lam-alef and the font's own, such as شر) get a caret place per letter, with the width
  shared equally.
- Inline `code` shows without a background or monospace face, because the kit's highlight style has
  no font family. Numbered list markers show as `1.`.
- In the Markdown editor, raw punctuation such as `**` or `- ` is placed by the Unicode bidi
  algorithm, so it can appear mirrored next to Arabic. The viewer is correct.
- Each row is shaped with its own first-strong direction, as the plan says.

## Manual checklist (Mac and PC)

Run the lab: `cargo run -p ob-app --example rtl_lab --release` from `online/`, or the `rtl-macos` /
`rtl-windows` build from the CI run's artifacts. Use the system Arabic keyboard (macOS: Arabic or
Arabic PC; Windows: Arabic (101)). For each, note pass or fail with a screenshot.

1. Labels: Arabic labels read right to left, letters joined, the long one ends with "…" on its left.
2. Type `مرحبا بالعالم` in the single-line field. It starts at the right edge; Backspace removes one
   letter at a time.
3. Type `راجع WEB-12 اليوم`. `WEB-12` reads left to right in the middle.
4. Click between letters in each word; the caret appears where you clicked.
5. Press Left and Right through the whole line; the caret moves one place each press, in the arrow's
   direction on screen, and never jumps.
6. Shift+arrows and mouse drag across `WEB-12` and the Arabic around it; the highlight covers exactly
   what you dragged over.
7. Type `مُحَمَّد` with harakat (Shift on the Arabic keyboard); Backspace removes the marks one by one.
8. Type `لا` and check the caret can sit between the two letters.
9. In the multi-line editor, write a paragraph long enough to wrap to three rows; click and arrow
   through every row.
10. Copy Arabic text from another app, paste it, copy it back out; the text is unchanged.
11. Cmd/Ctrl+Z and redo after Arabic typing.
12. The Markdown view: headings, lists and quotes in Arabic sit on the right with markers on the
    right; English ones on the left.
