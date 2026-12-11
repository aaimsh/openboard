# W5 report: M6's screens on the web

Date: 2026-12-11. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W5's screens are done and were checked here in Chromium. The web app now has M6's screens:
Settings, a page of this browser's own; the board's Display menu and the List layout; a project's Overview tab;
project icons and themes, with Project Settings, the icon picker and the theme editor; Pinned, by
project, with pins dragged into order; Manage Projects (the workspace's order, archive, restore,
delete); and Import of an export file, for the owner and admins. A project's tabs take M6's order
and keys: Board 1, Overview 2, Docs 3, Archive 4, Labels and modules 5, Members & access 6.

The speed targets hold in the full run but one: typing on a page of 256 KB missed a frame now and
then, and its test failed (see "Speed"). W4's build misses frames there the same way on this
machine now, and profiles show W5 added no work there; the page needs more room, proposed as W6's
first step. The first load is 92.5 KB of script, 6.2 KB of styles and 18.7 KB of fonts, compressed
(limits 100, 25 and 50); each new screen and dialog loads its code the first time it opens.

Tests: 584 unit tests pass, and 155 of the 156 browser tests (with the setup that makes their
workspace): the one that failed is that page's speed test. `svelte-check`, both `tsc` checks and
the size budget are clean. Of 518 faults planted on purpose, the tests caught 506; 3 showed code
that did nothing, now removed, 4 change nothing that can show, and 5 can't show in Chromium with
Playwright (see "How it was checked"). Firefox, WebKit (Safari's engine), a Mac and CI have not run
(see "Not verified").

## What was built

| Step | What | Commit |
|---|---|---|
| 5.1 | The rest of M6 in the client state, ported from `ob-client` with its tests: the Overview's numbers (Open, In progress, Overdue and Done, progress by status, Due soon, Recently completed, per lane, open work per person, each label's and module's done of total); who may import, the import call and its summary in words; this browser's settings, kept in its storage (a value that is missing or not understood takes its default, and another tab's changes are read again) | `095c70c` |
| 5.2 | Settings, a page (Account > Settings…, `g s`, and the button beside the workspace's name): open at launch, where new work items go, Light, Dark or System, the accent, density, and the board's defaults; the board's Display menu (Kanban or List, what cards show, the Backlog column, how much of a Done lane shows and how many older items it hides); the List layout, a section per lane, drawn in batches as long lanes are | `29c4fa7` |
| 5.3 | The Overview tab with the prototype's cards: the numbers above, each label and module opening the board filtered by it, and modules pinned from it as from Labels and modules | `84d699c` |
| 5.4 | A project's look: its glyph (Lucide's drawings for the Mac app's symbols, an emoji, or a dot), its header's tint, and its theme over the sidebar and behind the page as Settings' Project themes say, with grain; Project Settings (name, key, notes and icon, saved together); Change Icon's picker (emoji searched by name or category, or symbols); the theme editor, shown live and saved when it closes; the Project menu, its keys and Cmd-K | `35ad980` |
| 5.5 | Pinned by project: a pin dragged (mouse or finger) or moved with Alt and the arrows among its project's pins, and Unpin; Manage Projects: the workspace's order by dragging or keys, which everyone's sidebar follows, archive, restore and delete (asked first); Import from File > Import… and Settings' Data: Merge, or Replace All asked twice, new projects open or private, the summary, and every browser of the workspace reloads | `50966f7` |
| 5.6 | Arabic on the new screens; the speed targets and the first load's budget; screenshots; this report | the commit with this report |

## Speed

Measured by `web/tests/e2e/speed.spec.ts` in headless Chromium here, against a debug build of the
server, in the full run.

| Target | Measured |
|---|---|
| A change someone else makes shows within 50 ms of reaching the page | 6.5 to 15.0 ms on the demo's board, 10.1 to 25.7 ms on 1,000 work items |
| A board of 1,000 work items draws within 150 ms | 41 to 57 ms as Kanban, 40 to 54 ms as the List (new in 5.2) |
| Dragging a card on it misses no frame | 247 frames, none late |
| A channel of 10,000 messages scrolls at the display's frame rate | 1,600 frames, none late; scrolled up through it as older pages load, the longest frame was 33 ms; it opens in 20 to 108 ms |
| What one person types on a page shows in the other's browser within 2 s | 220 to 294 ms |
| A page of 256 KB edits at the display's frame rate | Not met: a frame or more late in each pass (below) |

The List draws a long section's rows in batches, as Kanban draws a long lane's cards. Drawn all at
once, its 1,000 rows measured 83 to 118 ms, also under the target, so the test can't tell the
batching from its absence; with it, the longest frame meanwhile was 18 to 46 ms.

**The page of 256 KB.** Typing at its end in the full run, each of the test's three passes had late
frames: 1 to 4 for the person typing (33 to 67 ms) and 1 or 2 for the reader (33 to 133 ms). Run on
its own afterwards, the test failed 6 times in 12. To see whether W5 made typing slower, W4's build
(`0e35a5e`) and this one ran the same test in turn on this machine, seven times each: W4's failed
once and this one twice, with the same late frames of 33 ms (one frame missed). CPU profiles of
both while typing show the same work for each key, none of it W5's. A Chromium trace shows where a
key's time goes on this page: the editor's and Markdown's work, then the browser's style, layout,
pre-paint and paint, with a formatted text of 8,588 lines beside the editor, and a hover check
under the pointer each time the text under it moves. Together they take most of a frame, so a busy
machine tips it over: this one was slower than in 5.5's run (the full run took 17.3 minutes, 5.5's
12.4).

The fix proposed for W6's first step: let the browser skip the formatted text's blocks out of
sight (`content-visibility`, as the board's cards and the List's rows do). It changes how margins
meet inside quotes and lists and clips what a block paints, Arabic marks above a first line
included, so it needs tests of its own.

The first speed run after this machine restarted, before the full run, was slower still: the board
of 1,000 work items drew in 35 to 90 ms. Run again a few minutes later, Kanban drew in 36 to 44 ms,
the List in 28 to 43 ms, and the page of 256 KB had no late frame.

## Arabic

`web/tests/e2e/arabic.spec.ts` has a new test for M6's screens, signed in as the owner, in a
workspace renamed "استوديو Acme" for the test, with an Arabic project ("خطة النشر v2"), a colleague
with an Arabic name made an admin, and an English project beside them. It checks, by measuring the
page, the List (lane headings, rows that start in the same column as English ones, chips), the
Overview (the description, per lane, per person, labels and modules, and pinning a module with an
Arabic name), Project Settings (the name and notes write right to left, the key left to right),
Cmd-K's "Archive …" and "Delete …", Pinned (the projects' headings, rows, a module's row, and the
copy of a row being dragged), Manage Projects (the names, and a row being dragged), the Delete
question, Import's dialog and Replace All's question, and the toast for a file that isn't an
export.

It found one fault, now fixed: Import's toasts didn't keep a file's name apart from their
sentence, so after an Arabic name the closing quote and the words after it read out of order. They
now isolate the name, as every other sentence that names something does.

Three planted faults (the isolation taken off Pinned's module row, the Delete question and Replace
All's question) were caught only once the test's names mixed Arabic and Latin letters ("خطة النشر
v2", "الإطلاق v1", "استوديو Acme"): a name all in Arabic reads the same either way.

## How it was checked

- **Rules first.** Each rule has a unit test seen failing before its code: `ob-client`'s M6 tests,
  ported; the settings' storage; the Overview's progress parts; the look's colors (as M6 mixed
  them) and their contrast over a theme; what Project Settings' Save sends, the icon picker's
  search, and the theme editor's handles, swatches, wave and dial; Pinned's and Manage Projects'
  rules, where a dragged row lands and a step with Alt and an arrow; and Import's reading of a file,
  its steps and its words.
- **Browser tests in Chromium** against a real server on a new database: `settings.spec.ts`,
  `overview.spec.ts`, `look.spec.ts`, `pinned.spec.ts`, `manage-projects.spec.ts`,
  `import.spec.ts` and the Arabic test, with a second browser where others must see a change (the
  workspace's order, a project archived or deleted while on screen, everyone's reload after an
  import). They also fail on any console error or Content-Security-Policy violation.
- **The full run** of the browser tests, in 17.3 minutes: 155 of the 156 tests (with the setup)
  passed; the page of 256 KB's speed test failed, as "Speed" says.
- **Planted faults.** For every step, a script changed the code in one place at a time and ran the
  tests that should notice: 5.1 52, 5.2 135, 5.3 50, 5.4 127, 5.5 132 and 5.6 22, so 518 in all.
  The tests caught 506. Of the rest:
  - 3 showed code that did nothing, now removed: two checks in reading the settings that other
    checks already made (5.1), and one in when the Delete question stays open (5.5: a project that
    is gone is already one the person doesn't manage).
  - 4 change nothing that can show: two in Settings, each reading a value from one of two places
    that always agree (5.2); one in the emoji list (5.4: Unicode 12.1 adds no emoji of a single
    character); and one in dragging rows, where Escape was stopped in two ways (5.5).
  - 5 can't show in Chromium with Playwright (5.5): a click after a drop is swallowed, but in
    Chromium the copy under the pointer takes the mouse-up anyway; two kinds of row are kept from
    the browser's own link dragging, which Playwright's mouse never starts; Manage Projects' note
    when no project is archived, which the tests' shared workspace never shows; and the file input
    emptied after each pick, since Playwright reports the same file picked again anyway.

  Some were caught only after a test was made stronger: in 5.3, the pin button's words; in 5.5, a
  row not in the list, a finger sliding instead of holding, a cancelled pointer, and the wheel and
  the edges scrolling while a row is dragged; in 5.6, the three above.
- **Found and fixed on the way**: closing a dialog scrolled the page back to what opened it, so a
  new row at the bottom of a long List section went out of sight (5.2). The keyboard now goes back
  without scrolling.
- **By hand**, on a fresh demo workspace in Chromium: the screens in `docs/w5/` (Settings, the
  Display menu, the List, the Overview, Project Settings, the icon picker, the theme editor, a pin
  being dragged, Manage Projects, Import's dialog, and Personal Website's List and Overview in dark,
  with its theme and its Arabic work items). It found one fault, now fixed: links drawn as buttons
  (an empty project's Overview offers New Module… and Add Labels…) were underlined, in the link
  color. They now look like the other buttons, and the Overview's and Not found's tests check it.

## Differences from the prototype

Where the prototype draws nothing (Settings, the Display menu, the List, Project Settings, the
icon picker, the theme editor, Manage Projects, Import, the menus and the keys), M6's screens were
followed. These differ from the prototype, or from M6:

**Settings, the Display menu and the List**

- Settings says "In this browser only." (M6: "On this computer only."), and System follows "this
  device's" light or dark mode. Settings follow across the browser's tabs at once.
- Settings… is in the Account menu, with `g s` (M6: Cmd-, in the app's menu).
- Show as List or Show as Kanban is Shift+L, only where a board shows (M6: Cmd-Opt-L anywhere).
- With Light or Dark chosen over the system's mode, the page can show the system's colors for a
  moment before its script loads.

**The Overview**

- A project without a description says "No description." (the prototype's words; M6 said "No
  description yet.").
- The description sits under the project's header, as in the prototype (M6's Overview had a header
  of its own, with the icon and the name again).
- The tabs' keys are 1 to 6 (M6: Cmd-Opt-1 to 6).

**Icons, themes and Project Settings**

- Symbols are Lucide's drawings (1.89.0) standing for the Mac app's, and emoji are found by
  unicode-emoji-json's names. A project whose icon was taken away shows a dot, as in M6.
- A glyph's corners round in step with its size (the prototype's are 5 px at every size).
- Keys: Shift+S Project Settings, Shift+O Change Icon, Shift+T Edit Theme (M6: Cmd-Opt-E,
  Cmd-Opt-I, Cmd-Shift-T). The Project menu's items a person can't use are greyed (M6 toasted).
- The theme editor works from the keyboard too.
- The theme editor and Project Settings save only what the person changed, so they never undo
  someone else's change to another field (M6 compared with the project at Save).
- A key changed while the page is open still finds the project, and the address follows it; a link
  from elsewhere with the old key says Not found.
- The sidebar's menus take the sidebar's look under a theme.

**Pinned, Manage Projects and Import**

- A pinned module's row opens its board filtered by it (W1 went to Labels and modules).
- Alt+Up and Alt+Down move a pin or a project (M6: dragging only).
- Manage Projects isn't offered to guests (M6 offered it, then toasted).
- Delete Project… is off while offline, and says why when pointed at.
- Import refuses a file that isn't an export, or is more than the server takes (20 MB), before any
  dialog. If its dialog was closed before the server answered, the answer comes as a toast.
- Cmd-K says "Archive Website", "Restore Website" and "Delete Website…".
- Settings has a Data group with Import…, for the owner and admins.
- Keys: Import… Alt+Shift+O, Manage Projects… Shift+P, Archive or Restore Project Alt+Shift+A,
  Delete Project… Alt+Shift+D (M6: Cmd-O, Opt-Cmd-P, Opt-Shift-Cmd-A, Opt-Shift-Cmd-D), since the
  browser keeps most Cmd keys.

## Not verified

- **Firefox and WebKit** (Safari's engine) aren't available here. CI runs every browser test in
  them too, but GitHub Actions has been off since 2026-12-06.
- **A Mac**: Safari, the keys with a Mac keyboard, and the look next to the Mac app's (the colors
  and grain follow M6's numbers, checked by unit tests and by eye on the screenshots).
- **A real touch screen**: dragging pins and projects with a finger was tried with Chromium's touch
  emulation only.
- **Replace All against the server from the browser**: the browser tests check what it sends and
  show the answer the test gives, but never let it reach the server, where it would delete every
  project the other tests use. The server's own tests cover replacing (since M1).
- **A large export imported through the browser**: the tests import small files; the demo's
  export is made through the API.
- **The speed numbers** come from headless Chromium in a Linux container, at 60 frames a second,
  with a debug build of the server; and see above for the slower run after a restart.
- **Screen readers** weren't run; names, roles and focus are checked by the browser tests only.

## Choices made

- **Settings are kept per browser**, as M6 kept them per computer, and a browser's other tabs
  follow a change at once.
- **Lucide's drawings stand for the Mac app's symbols**, whose license keeps them on Apple's
  systems. The drawings load the first time an icon needs one (6.0 KB compressed), and the emoji
  with the picker.
- **Each new screen and dialog is a chunk of its own**, loaded the first time it opens: Settings
  1.6 KB, the Overview 2.8 KB, Pinned 1.9 KB (and 1.5 KB for dragging rows, shared with Manage
  Projects), Project Settings and the icon picker with the emoji 12.4 KB, the theme editor 4.1 KB,
  and Manage Projects, the Delete question and Import 3.3 KB.
- **The first load** grew from 85.0 KB to 92.5 KB of script, and from 5.4 KB to 6.2 KB of styles:
  the settings and the look they give the page, the Display menu and the List, a project's look on
  every screen, and the new actions in the menus and Cmd-K.
- **Rows are dragged as the desktop app dragged them**: the row stays, a copy follows the pointer,
  and a line shows where it would land. Cards on the board still lift, as before.

## Still waiting on you

- The three defaults from the prototype in W4's report are still as built: guests have no
  workspace pages, guests message only people they can see, and members make public and private
  channels. Say if any of them should change.

## Next: W6

M7 on the web: API tokens, closing safely, an installable app, `try.sh`, the self-hosting guide and
a release.
