# W7 report: pages edited in place

Date: 2026-12-11. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W7 is done and was checked here in Chromium. A page is now edited in place, as in Notion: its
editor is the formatted page itself, where W4's was the page's Markdown beside a formatted copy.
Markdown typed as it is written turns into what it means (`#`, `-`, `1.`, `[ ]`, `>`, ```` ``` ````,
`---`, `**`, `*`, `` ` ``); `/` opens a menu of blocks, found by English or Arabic words; a handle
beside each block adds a block, drags it, or opens its menu (Turn into, Duplicate, Move up and
down, Delete); a bar over chosen text makes it bold, italic, struck through, code or a link; a
checklist's boxes tick with a click; `@` mentions people, work items and pages; and tables are
made from `/`, with Tab from cell to cell and their rows and columns in the menu. Each block reads
in the direction of its first letter, Arabic from the right.

What W4 built around the editor works as it did: pages are kept as Markdown (the server, History,
`ob` and the reading view didn't change), one person edits a page at a time, others see the text
as it is typed, it saves after a pause, a save that crossed someone else's keeps both texts, and
offline, signing out and closing the tab keep what was typed. A block nobody touched keeps its
Markdown as it was written: typing in one paragraph changes that paragraph's text only. As Edit
and View swap, the text stays where it reads, to the pixel (a test checks every line), but for a
work item's reference, which shows its `@` while the page is edited.

The exit check passes in two browsers: what one person makes with the menus and keys shows,
formatted, in the other's browser in 0.2 to 0.3 s (the target is 2 s), and the blocks nobody
touched keep their Markdown. The speed targets were met in the full run, one only just: a page of
256 KB, typed in at its end, kept every frame on time in this run, but was a frame or two late in
some runs before it with the same editor (see "Speed": the plan's way to make it faster broke
typing, and I took it out). The first load is 92.8 KB of script (limit 100); the editor's code,
82.6 KB compressed, loads when editing first starts.

The hand run, on a fresh demo workspace, found five things wrong that every test had missed. All
are fixed, and each now has a check that fails when its fix is taken out: the bar over chosen text
was drawn as a thin dark strip (a style the app has for Home's progress bars squeezed it; its
buttons were there, white on white), by the page's edge it wrapped into a column, a link's error
made it wider than its field, and as Edit and View swapped, a checklist's words moved 3 px (the
reading view had a space after the box) and the whole page 2 px (the title's field was taller
than the buttons beside it).

Tests: 724 unit tests pass, and all 172 browser tests. `svelte-check`, both `tsc` checks and the
size budget are clean. Of 205 faults planted on purpose over the five steps, the tests caught 189 at
once and 12 more after new or stronger checks; the other 4 changed nothing a test could see (see
"How it was checked"). Firefox, WebKit (Safari's engine), a Mac, touch screens and CI have not run
(see "Not verified").

## What was built

| Step | What | Commit |
|---|---|---|
| 7.1 | The page as a document: every block and mark the app's Markdown shows (headings, paragraphs with their line breaks, lists, checklists, quotes, code with its language, rules, tables, bold, italic, strikethrough, code, links), people and pages mentioned as one piece each, work items as `@WEB-12`; Markdown read in, and written out with each untouched block's own text, only changed blocks written again | `1301f9f` |
| 7.2 | Editing in place: the editor is the formatted page, with the keys of a text box, Undo, Markdown shortcuts as typed, Backspace at a block's start making it text again, each block in the direction of its first letter (worked out again only for a block that changed), pasted Markdown read as Markdown (from VS Code too), work items' chips drawn around their ids; wired to the page as W4's editor was. CodeMirror went | `28cb687` |
| 7.3 | `/` and its menu of blocks, with Arabic words to find each; `+` and the grip beside each block (click to add a block or open the block's menu, drag to move the block beside one of its level); the block's menu (Turn into, Duplicate Cmd-D, Move up and down Shift-Cmd-Up and Down, Delete, and Cmd-/ to open it from the keyboard); the bar over chosen text (Bold, Italic, Strikethrough, Code, Link, Cmd-K for the link); checklist boxes ticked with a click or Cmd-Return | `9e864ae` |
| 7.4 | Tables: `/` Table makes one of three columns (the header's row and two rows); Tab and Shift-Tab go from cell to cell (Tab in the last cell adds a row), Return to the cell under and Shift-Return over; a table's menu adds rows above or below and columns left or right, and deletes a row, a column or the table, for the cell the caret is in; cells copied and pasted as cells, anything else pasted in a cell as one line; a wide table scrolls in its box | `6785cb2` |
| 7.5 | The exit check in two browsers for the editor; Arabic on the editor; the speed targets; the hand run and its five fixes; screenshots; this report | the commit with this report |

## The exit check in two browsers

`web/tests/e2e/docs-exit.spec.ts` has W4's check, which still passes (what one person types shows
in the other's browser in 247 to 301 ms), and a new one for the editor in place. The owner and a
member open a page written as people write Markdown, not as the editor writes it (an underlined
title, `*` bullets, `__bold__`, a list numbered `1)`, a table lined up with colons). The owner then,
in the editor, types at the end of a paragraph; makes a heading with `/subtitle`, a checklist with
`/check` and a table with `/table`, typing in each; goes to the table's next cell with Tab; moves a
list's item down from its block's menu (Cmd-/); and makes a word bold from the bar. Each time, the
member's page shows the change, formatted, and the time is taken from the key or click until it is
drawn there:

| From the owner's change to the member's page | Measured here |
|---|---|
| Typed in a paragraph | 309 ms |
| A heading from `/` | 245 ms |
| A checklist from `/` | 263 ms |
| A table from `/` | 261 ms |
| The next cell by Tab | 289 ms |
| A list's item moved by its menu | 225 ms |
| Bold from the bar | 226 ms |

The target is 2 s. Both pages then show the same blocks, and the saved text has the blocks the
owner changed or made written afresh (the moved list with its own `*` bullets), and the others as
they were written: the underlined title, `1)` and the colons.

## Speed

Measured by `web/tests/e2e/speed.spec.ts` in headless Chromium here, against a debug build of the
server, in the full run.

| Target | Measured |
|---|---|
| A change someone else makes shows within 50 ms of reaching the page | 9.6 ms in the middle of ten on the demo's 22 work items (the slowest 17.2), 24.4 ms on 1,000 (the slowest 29.7) |
| A board of 1,000 work items draws within 150 ms | Kanban 57.5 ms in the middle of six (the slowest 63.1), the List 46.7 (49.5) |
| Dragging a card on it misses no frame | 245 frames, none late |
| A channel of 10,000 messages scrolls at the display's frame rate | At 240 px a frame, 800 frames, none late; at 1,200 px, one late (33 ms) in the first pass and none in the second |
| What one person types on a page shows in the other's browser within 2 s | 247 to 301 ms; what is made in place, 225 to 309 ms |
| A page of 256 KB opens to edit, and is typed in at its end and its top at the display's frame rate, for the person typing and someone reading | Open to edit in 655 ms (as at 7.2; 1.1 s in the full run, with the whole run's data in the workspace). Typed in at its end, 69 frames, and at its top, 48, none late, for either person. As editing starts, the reader's page has one late frame (50 ms) while it turns to the editor's text |
| The first load within 100 KB of script | 92.8 KB (W6: 92.6); the editor's 82.6 KB loads when editing starts (CodeMirror's was 60.9) |

**The page of 256 KB.** Met, but only just. In this report's full run, no frame was late. In the
full run before the hand run's fixes, with the same editor, typing at the end was a frame or two
late in each pass (33 to 50 ms, of about 80 frames), and so it was in some of 7.3's and 7.4's
runs; alone, the test always passes, and typing at the top was never late. Traces show why the end
costs more: for each key, Chromium works out where the caret is in all the text before it (for the
keyboard's input methods), so a key's work grows with the text above the caret; the app's own code
is 10 to 15% of it, and tables' code 0.07 ms a key. The plan's way to keep it fast, skipping the
blocks out of sight (CSS's `content-visibility`), cut a key's work at the end by about a third, but
Chromium can't put the caret in a block it is skipping until the next frame, so text typed right
after Return or `/` went into the block before it. 7 of the 28 page tests failed with it, and I
took it out.

## Arabic

The editor was checked in Arabic in `web/tests/e2e/arabic.spec.ts` (a page of its own, in the
test's workspace), `docs-blocks.spec.ts`, `docs-tables.spec.ts` and `docs-edit.spec.ts`:

- Each block reads from its first letter's side, worked out again only for a block that changed:
  an Arabic paragraph, heading, list or table from the right, with an English name keeping its
  place in the sentence. A checklist's item is indented from the right, its box in that indent.
- `/` finds kinds by Arabic words as well as English ones: `/عنوان` offers the three headings, and
  `/عنوان فرعي` Heading 2 alone. The line `/` was typed on becomes the kind, from the right.
- The handle is on the right of an Arabic block, its grip by the text and `+` past it, as on the
  left of an English one; the block's menu opens along that side, under its grip.
- The bar shows over chosen Arabic words, with its buttons in a row even by the page's edge.
- The keys go as the text reads: Backspace takes the last mark of a letter alone, and the Right
  arrow goes back a letter.
- Harakat are drawn whole, in the app's Arabic font (Chromium reports which fonts it used).

`docs/w7/w7-arabic-dark.webp` shows an Arabic page in dark, with `/قائمة` offering the lists.

## How it was checked

- **Unit tests** (724, up from 627 at 7.1's start): the page read from Markdown and written back,
  block by block, with every kind of block and mark, and 3,000 random documents, 2,500 random pages
  and 2,500 random edits (and ten more seeds by hand) read back as they were; the commands behind
  the menus, keys, the handle and the bar; tables in and out.
- **Browser tests**: `docs-edit.spec.ts` rewritten for editing in place, `docs-blocks.spec.ts` (`/`,
  the handle, the block's menu, the bar), `docs-tables.spec.ts`, the exit check above, the editor in
  Arabic, a page of 256 KB, and the text staying where it reads as Edit and View swap. The full run:
  172 of 172 passed, in 7.8 minutes.
- **Faults planted on purpose**, step by step, each run against the tests:

  | Step | Planted | Caught at once | Caught after a new or stronger check | Not a fault |
  |---|---|---|---|---|
  | 7.1 | 34 | 32 | | 2: one did what the code did; one was in a check that could never fail, which went |
  | 7.2 | 56 | 51 | 5 | |
  | 7.3 | 44 | 41 | 3 | |
  | 7.4 | 44 | 40 | 2 | 2: one did what the code did; one was in a branch that could never run, which went |
  | 7.5 | 27 | 25 | 2 | |
  | All | 205 | 189 | 12 | 4 |

- **By hand**, on a fresh demo workspace in Chromium (the screens in `docs/w7/`): a page open to
  edit with the handle beside a table, `/` on a new line, a block's menu, a table's menu for a
  cell, the bar over chosen words, someone reading while the page is edited, and an Arabic page in
  dark with `/`. This is where the five things above were found and fixed: the bar over chosen
  text (a strip, a column by the page's edge, too wide with a link's error) and text moving as Edit
  and View swap (a checklist's words, the whole page).

## Differences from the prototype and W4

The prototype's page editor was W4's: Markdown beside the formatted text. These differ from it, or
from W4:

**Editing**

- Return makes a new paragraph, so lines typed one after another are kept apart by a blank line in
  the stored text (Shift-Return breaks a line inside a paragraph).
- Spaces at the end of a line aren't kept. An empty line typed between blocks is kept, written as
  `&nbsp;`; empty lines at the end of a page aren't.
- Typing `# ` at the start of a heading changes its level.
- Cmd-D (Duplicate) is taken from the browser, where it bookmarks the page, while the editor has
  the keyboard, as in Notion.
- Two lists of the same kind side by side are written with different bullets (`-` and `*`), as
  Markdown would otherwise read them as one list.
- The page's text column has 56 px each side for the handle; the text stays as wide as before.
- The handle isn't shown on touch screens, which have no pointer to hover with; `/` and the keys
  do the same there.
- A work item's reference shows its `@` while the page is edited, as it is text there that can be
  changed letter by letter; read, it is one chip without the `@`. So the words after it move about
  6 px as Edit and View swap; nothing else moves.
- A checklist's words start right after its box when read too (in chat as well): there was a space
  there, which the editor doesn't draw.

**Tables**

- A cell holds one line: Return goes to the cell under, and blocks pasted in a cell join on one
  line, as Markdown's pipe tables can't hold more.
- A table's first row is always its header, and each column is lined up one way, as Markdown has
  it. Cells can't be merged, and columns are as wide as their text.

## Not verified, and known limits

- **Firefox and WebKit** (Safari's engine) aren't available here. CI runs every browser test in
  them too, but GitHub Actions has been off since 2026-12-06.
- **A Mac**: Safari, and the keys with a Mac keyboard (the tests press Ctrl where a Mac has Cmd).
- **Touch screens**: no test runs on one.
- **Input methods** that compose letters before they are typed (Chinese, Japanese) weren't tried;
  the tests type Arabic and English as keys.
- **Pasting** was checked with Markdown, VS Code's text, and the editor's own blocks and cells;
  Word and Google Docs weren't tried.
- **The speed numbers** come from headless Chromium in a Linux container, at 60 frames a second,
  with a debug build of the server.
- **Screen readers** weren't run; names, roles and focus are checked by the browser tests only.

## Choices made

- **ProseMirror**, with `prosemirror-tables`, as in the demo you approved. CodeMirror went; the
  editor's code loads the first time editing starts, so the first load didn't grow.
- **Markdown read and written by our own code** (on markdown-it, as the reading view), not
  `prosemirror-markdown`: it keeps each untouched block's own text, which that library doesn't, so
  a page written elsewhere (by `ob`, by hand, in another editor) isn't rewritten by being opened.
- **A block dragged lands beside a block of its own level**, an item among items or a block among
  blocks, never inside another, so a drag can't nest a list by mistake.
- **The editor draws the whole page**, as the plan's way of skipping blocks out of sight broke
  typing (see "Speed").

## Still waiting on you

- The question in the thread on the checks I run at each step is still open; W7 planted 27 to 56
  faults a step meanwhile.
- The three defaults from the prototype in W4's report are still as built.
- GitHub Actions, if you turn it back on; a release (the tag `online-v0.1.0`) only when you say;
  and a pull request to the main branch when you want one.
- For the Mac mini: the guide pins commit `f9d4471`; this report's commit is the one to pin now.

## Next

W7 is the plan's last milestone. What comes next is yours to pick: GitHub Actions turned on again
(the browser tests in Firefox and WebKit), a release, a pull request to the main branch, or the
Mac mini moved to this commit. If typing at the end of very long pages matters to you, I can try
skipping blocks out of sight again, keeping the blocks around the caret drawn so it has somewhere
to go.
