# W4 report: M5's pages on the web

Date: 2026-12-11. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W4 is done and was checked here in Chromium. The web app now has M5's pages with the prototype's
look: the sidebar's Docs (the workspace's pages as a tree) and a project's Docs tab; a page with
where it is, its title and version, its text formatted, who is editing it with their text as they
type, and where it is mentioned; editing in a Markdown editor beside the formatted text, with
autosave, one editor at a time, `@` for people, work items and pages, the title, and the dialogs
for a save that crossed someone else's and for text that couldn't be saved; History with Restore;
New page, Move, Archive and Restore, with a Page menu and keys; Cmd-K finding pages by their title
and text; and `@` offering pages in messages and work items' notes too.

M5's exit check passes in two browsers: what one person types shows in the other's browser in
0.2 to 0.4 s (the target is 2 s), only one person edits a page at a time, and a save that crossed
someone else's, after a dropped connection, keeps both texts. A page of 256 KB, the most the
server takes, edits without dropped frames for the person typing and for someone reading it; only
the first second or so of typing in one place can drop a frame or two (33 to 50 ms).

Tests: 516 unit tests and 133 browser tests pass (plus the setup that makes their workspace).
`svelte-check`, both `tsc` checks and the size budget are clean: the first load is 85.0 KB of
script, 5.4 KB of styles and 18.7 KB of fonts, compressed (limits 100, 25 and 50); a page's code
loads when a page first opens, and the editor's when a page is first edited. Of 528 faults planted
on purpose, the tests caught 509; 6 showed code that did nothing, now removed, 10 change nothing
that can show, and 3 can't show in Chromium (see "How it was checked"). Firefox, WebKit (Safari's
engine), a Mac and CI have not run (see "Not verified").

## What was built

| Step | What | Commit |
|---|---|---|
| 4.1 | Pages in the client state: titles and text as the server takes them; a place's pages as a tree, the pages above one and where it can move; who may read, edit, make, move, archive and restore a page; who is editing one and the text they type; this person's editing (the whole text sent at most every 250 ms, saved 700 ms after the last key, one save at a time naming the version it started from, a save that crossed someone else's keeping both texts, text that can't be saved kept for the person); the changes shown at once and refused before sending where the server would refuse; History and "Mentioned in" asked of the server. The Rust tests, ported, and cases the Rust code writes | `b91e3eb` |
| 4.2 | Pages in the live session: frames and saves go out on time (time passes ten times a second while a page is being edited); offline, typed text waits and is saved once back; a save goes so it outlives the tab; closing the tab asks while a change is on its way, and signing out saves first and waits for it | `b6b05fd` |
| 4.3 | The sidebar's Docs and a project's Docs tab; a page at `/w/<workspace>/d/<page>`: where it is, its title and version, its formatted text, who is editing it with their text as they type and for how long, "Mentioned in"; page chips open their page | `d9469ae` |
| 4.4 | Editing a page: the editor (CodeMirror 6, each line in its own direction), the title, autosave and what the header says about it, the end of a lease, the conflict and unsaved dialogs, and `@` for people, work items and pages in the editor, the composer and notes | `e2ad552` |
| 4.5 | History with Restore; New page, Move, Archive and Restore; the Page menu and its keys; Cmd-K's pages and page commands | `518fa13` |
| 4.6 | M5's exit check in two browsers; a page of 256 KB, drawn a block at a time; Arabic on the new screens; screenshots; this report | the commit with this report |

## M5's exit check in two browsers

`web/tests/e2e/docs-exit.spec.ts`: the owner and a member, each in their own browser, on one page.

1. One types five words, a key at a time; the other's page shows each word, timed from the key
   until it is drawn there. Then the other way round.
2. While one edits, the other sees who is editing, and no editor: one editor at a time.
3. Each pause saves a new version, which both pages show.
4. One goes offline in the middle of typing: their page says "Not saved yet: saves when back
   online". Once their hold on the page lapses, the other edits it and saves. When the first is
   back online, their save crosses that one: the conflict dialog shows both texts, "Keep both,
   mine below theirs" saves them both as a new version, and the other's page shows it.

| From a key in one browser to the other browser's page | Measured here |
|---|---|
| Owner to member | 253 to 304 ms |
| Member to owner | 215 to 323 ms |

From the full run and the test run on its own. The target is 2 s. The same check runs without a
page against the server since 4.2 (`docs-session.spec.ts`, two people's sessions under Node).

## A long page

Measured by `web/tests/e2e/speed.spec.ts` in headless Chromium here, against a debug build of the
server, on a page of 256 KB (8,588 lines of headings, lists, code, tables, quotes, Arabic and
mentions), with a reader on the page in a second browser.

| What | Measured here |
|---|---|
| Typing at its end, a key every frame, for the person typing and for the reader, who sees each key | No late frame for either, in runs of the test alone. In the full run, after the other tests, the first 1.5 s of typing there had two late frames for each (33 to 50 ms), the next 1.4 s one for the reader, and the next none. The test types there up to three times and needs one time with none |
| Typing at its top, the same | No late frame, or one for the reader (33 to 50 ms) the first time and none the next |
| Opening it to edit, until the editor and the text are on screen | 0.6 to 1.1 s |
| Someone starts editing it, as the reader sees it | One frame of 50 to 83 ms, once: the reader's editor gives way and the whole text is laid out again, wider |

What made it fast enough:

- **The text is drawn a block at a time.** It is cut where Markdown starts a block afresh, and a
  key changes one block, so only that block's HTML is made again and only its part of the page
  redrawn. The blocks' HTML, one after another, is exactly the whole text's: a unit test checks
  that on 2,500 random pages of every kind of block (and 400,000 more were tried once).
- **Mentions are read faster.** The editor turns names back into mentions on every key; on a long
  page it now skips text without `@` and jumps from one `@` to the next.

Each frame still carries the whole text (M5's protocol): on this page, 256 KB four times a second
while someone types, about 9 ms of work each time in the typing browser. It stays within the
targets; sending only the change would need a server change.

The W1 and W3 targets still hold in the full run: a change someone else makes shows in 6 to 23 ms
(the target is 50 ms), the board of 1,000 work items draws in 40 to 48 ms (150 ms), and dragging on
it misses no frame; the 10,000-message channel opens in 16 to 62 ms and scrolls with no late
frame.

## Arabic

`web/tests/e2e/arabic.spec.ts` has a new test for pages, signed in as the owner, with a colleague
with an Arabic name: an Arabic project with Arabic and English pages, one under another, and
Arabic workspace pages. It checks, by measuring the page, the sidebar's Docs, a project's Docs tab
and who is editing a page there, where a page is, its title, who is editing it, the title field
and the editor's lines, the formatted text (headings, a paragraph that mentions an English page,
lists, a done checklist item, a quote and an English paragraph), History, Move, Cmd-K's pages and
commands, `@` in the editor, and "Mentioned in": Arabic titles and names read right to left and
start in the same column as English ones, sentences mixing both keep their order, and fields and
lines write right to left.

It found two faults, now fixed:

- A project's Docs tab put Arabic titles at the right edge, far from the English ones. They now
  line up as the sidebar's do.
- In the editor, a done checklist item in Arabic (`- [x] …`) read left to right, because the x in
  its box was the line's first letter (M5's desktop app had the same fault, reported then as a
  limit). A checklist item's line now takes the direction of its first letter after the box, as
  the formatted text beside it does.

## How it was checked

- **Rules first.** Each rule has a unit test seen failing before its code: the Rust client's page
  tests, ported; cases the Rust code writes (`web/tests/spec/docs.json`), which the port must
  answer alike; the session with a fake server; the page's, the editor's, History's, Move's and
  Cmd-K's rules; and the block-at-a-time drawing against the whole text's.
- **Against the server without a page**: two people's sessions under Node
  (`docs-session.spec.ts`): what one types reaches the other within 2 s, one editor at a time, and
  a save that crossed another keeps both texts.
- **Browser tests in Chromium** against a real server on a new database: reading pages and who can
  see which (`docs.spec.ts`), editing them in two browsers (`docs-edit.spec.ts`), keeping them in
  order (`docs-manage.spec.ts`), the exit check, the long page and Arabic. They also fail on any
  console error or Content-Security-Policy violation.
- **The full run** of the browser tests: the 133 tests and the setup passed, in 10.8 minutes.
  History's indent (below) was fixed after it; the 16 tests in the three files that open History
  ran again and passed.
- **Planted faults.** For every step, a script changed the code in one place at a time and ran the
  tests that should notice: 4.1 182, 4.2 52, 4.3 51, 4.4 85, 4.5 97, and in 4.6 63 (43 for the
  long page, 20 for Arabic). Two of 4.2's needed the editor; they were planted again in 4.4 and
  caught there, so 528 faults in all. The tests caught 509. Of the rest:
  - 6 showed code that did nothing, now removed: a check in the client state (4.1), three places
    where the session set its timer although it was always set already (4.2), and two lines in
    History (4.5).
  - 10 change nothing that can show: three take what the server never sends (a date in month 0,
    a lease without a person, one's own typing sent back) (4.1); one in the session (4.2); and six
    in the long page's drawing that only save work or cut the text elsewhere with the same result
    (a cache, two shortcuts, checks markdown-it makes again).
  - 3 can't show in Chromium: closing the tab asks through two browser calls, and Chromium needs
    either one (4.2); and a lease held while the page reloads, which the live connection always
    ends first (4.4).

  Some were caught only after a test was made stronger: in 4.3, a time that isn't one, a lease that
  ended before the clock's next tick, and text shown before its first save; in 4.5, a page the
  replica hides, Cmd-K's New Page from a search, and a restore shown at once to someone reading.
- **Found and fixed on the way**: managers could make pages in a project after it was archived
  (they keep the right to unarchive it); the web client and the Rust client now refuse, as the
  server does, with tests in both (4.5).
- **By hand**, on a fresh demo workspace in Chromium: the screens in `docs/w4/` (reading and
  editing a page, History, Move, a project's Docs tab while someone edits a page, the banner while
  someone else edits, `@` by the caret, Cmd-K's pages, the conflict dialog, an Arabic page in dark,
  and a guest's page they can only view). It found one fault, now fixed: History's versions started
  40 px in from its heading, where the prototype's rows start with it (the list kept the browser's
  indent). History's test now checks where they start.

## Differences from the prototype

Where the prototype draws nothing (the dialogs' details, the menus, the keys), M5's desktop app was
followed. These differ from the prototype, or from M5:

**The sidebar, a project's Docs tab and a page**

- A project's Docs tab is its second, with key 2 (the prototype's Overview comes in W5); the
  archive, labels and access are keys 3, 4 and 5.
- Where a page is keeps each name in its own direction, so an Arabic project and an English page
  read in order.
- Someone who can only view a page is told who is editing it, without "you can edit when they
  stop (N s)". A workspace page never says "View only.": members edit them, and guests don't see
  them.
- "Mentioned in" shows messages with the message icon, as a work item's does.
- "You can edit this page now" goes only to people who can edit it, once the editor is back.

**Editing**

- A page opens with Edit picked for people who can edit it. The first key typed takes the page,
  not opening it, so an editor reading it holds nothing.
- Offline, the editor stays, read-only (M5 hid it), and the header says the text will be saved
  when the connection is back.
- The title: Return saves it and goes to the text; a title the server wouldn't take keeps the
  keyboard and a toast says why; an empty one goes back to the saved title.
- The editor's keys are a text box's: Return doesn't copy the line's indentation, and Backspace
  takes one letter, or one mark of an Arabic letter, never an indent's worth of spaces.
- A done checklist item reads in the direction of its text (M5's read it from the x).
- `@` came with the editor in 4.4 (the plan put it in 4.5), in the composer and notes too; the
  composer says "@ mentions people, work items and pages" again.
- Restoring a version while editing shows in the editor once the server took it; someone reading
  the page sees it at once.
- The unsaved-text dialog's button says "Done" (M5's said "Close").
- A save or a new title goes so it outlives the tab, when it is at most 60,000 bytes (browsers
  take no more that way); closing the tab asks first while anything is unsaved.

**History, New page, Move, Archive**

- The Page menu says "Edit Page" or "View Page", and "Archive Page" or "Restore Page", as fits
  (M5's said "Edit or View Page" and "Archive or Restore Page"). Keys: N then P (New Page),
  Shift+E (Edit or View), Shift+H (History), Shift+M (Move), Shift+A (Archive or Restore); M5 used
  Cmd-Shift keys, which browsers keep.
- Edit, View and History work offline; Move, Archive and Restore show, but are off and say why.
- While someone else edits a page, Edit, View and Archive aren't offered (M5 offered Archive and
  then said "You can archive it when they stop.").
- On a project's page, the project's actions (New Work Item, New Page) act on that project.
- History has no buttons below its list, and the keyboard starts on the dialog, since the versions
  come after it opens. Move starts with the keyboard on where the page is now.
- A new page the server refuses goes back to where you were.

**Cmd-K**

- Pages are found by their text as it reads (mentions by name, no Markdown marks), not as stored.
- New Page says where the page goes: "New Workspace Page" or "New Page in Website".

**Signing out and closing the tab**

- Sign out waits up to 10 s for changes on their way, then stays signed in and says why in a
  toast (M5 asked "Sign out anyway?").
- Signing out and closing the tab wait while the conflict or unsaved dialog is open.

## Not verified

- **Firefox and WebKit** (Safari's engine) aren't available here. CI runs every browser test in
  them too, but GitHub Actions has been off since 2026-12-06.
- **A Mac**: Safari, the keys with a Mac keyboard, and typing Arabic with a Mac's input methods
  in the editor.
- **The speed numbers** come from headless Chromium in a Linux container, at 60 frames a second,
  with a debug build of the server. A 120 Hz display, a slower machine and the other browsers
  weren't tried.
- **Screen readers** weren't run; names, roles and focus are checked by the browser tests only.
- **Many people at once**: a page was tried with two browsers and two sessions, not with many
  readers; a slow or unreliable network was tried only as offline and back.

## Choices made

- **Who is editing which page, and the text they type, are kept beside the snapshot**, so a frame
  redraws only its page.
- **The editor is CodeMirror 6, in a chunk of its own** (60.9 KB compressed, as the first load is
  counted), loaded when a page is first edited, with keys of its own instead of CodeMirror's code
  editing (which would add a fifth). The page itself is 4.0 KB, its dialogs 1.5 KB, and Markdown
  (shared with notes and chat) 37.6 KB.
- **A long page is drawn a block at a time**, as above.
- **The first load** grew from 76.6 KB to 85.0 KB of script: the pages' state and rules that the
  sidebar, the live session, the menus and Cmd-K use.

## Still waiting on you

- Three defaults from the prototype: guests have no workspace pages (built: a guest's sidebar says
  "Workspace pages are for members. Your project pages are in each project."), guests can message
  only people they can see, and members can make public and private channels. Say if any of them
  should change.

## Next: W5

M6's screens on the web: List view, Overview, pins, themes and icons, settings, managing projects
and import.
