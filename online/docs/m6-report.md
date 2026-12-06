# M6 report: the Mac app's extras

Date: 2026-12-05. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

M6 is done on Linux. The app now has what the Mac app has beyond the prototype's screens, built
from the Mac app's sources, with the prototype's Overview cards, header tint and Pinned:

- **Settings** (Cmd-,), for this computer: open at launch, where new work items go, Light, Dark or
  System, the accent color, card density, how far a project's theme reaches, and the board's
  display defaults. Owners and admins also get Data > Import.
- **The board's Display menu**: Kanban or List (Cmd-Option-L), what cards show, the backlog
  column, density, and how much of a Done lane shows (last 7 days, last 30 days, or all).
- **The Overview tab**: Open, In progress, Overdue and Done; progress by status; Due soon; Recently
  completed; each lane; open work per person; each label's and module's done of total.
- **Project icons and themes**: an icon is nothing, one emoji, or one of the Mac app's 111
  symbols; a theme is up to three colors, Auto, Light or Dark, intensity and grain. The open
  project's theme tints the sidebar and the window as in the Mac app. Project Settings
  (Cmd-Option-E), Change Icon (Cmd-Option-I, the Mac app's picker with emoji search) and Edit Theme
  (Cmd-Shift-T, the Mac app's editor, shown live and saved on close).
- **Pinned**, by project: drag a pin to move it among its project's pins, Unpin to remove it.
  Modules are pinned from Labels and modules and from the Overview.
- **Manage Projects** (Cmd-Option-P): drag to change the workspace's project order (everyone but
  guests), archive and restore, and delete, which asks first.
- **Import** (Cmd-O, or Settings > Data): an OpenBoard export file, merged or replacing every
  project (asked twice), new projects open or private, then a summary; every window reloads.

Tests: 335 pass in CI's `server` job (319 at M5) and 199 in the app (148 at M5), plus the
end-to-end guest flow (CI job `e2e`) and 43 screenshot tests run with `--ignored` (29 at M5).
`cargo fmt`, `clippy -D warnings` and the text-wrapper check are clean. CI results for the last
commit are under "Not verified" below.

The milestone's goal was these screens working against the real server, which was checked three
ways:

- **Rules first.** Each rule in the plan ("M6 steps" in `docs/design.md`) has a test that failed
  before its code: the icon rule on the server, the Overview numbers and done window in the
  client, and 27 screen tests in the app (`tests/display_screens.rs`,
  `tests/project_screens.rs`), which drive a real window: drag, keys, the Open dialog.
- **The demo.** The demo workspace takes its icons, themes and pins from the sample file, through
  the same import. `ob-server/tests/demo.rs` checks each project's icon and theme, Maya's pins in
  their order and the project order. CI's `try` job checks the icons in their order, a theme and
  the pins on a Mac, through the API.
- **By hand**, with the real app in two windows (Maya and Lina) on one Linux desktop, against
  `try.sh`'s server and demo workspace (`docs/m6/run-*.png`):
  1. Maya opened OpenBoard App: its violet to pink theme tints the sidebar, with grain, and
     faintly the window. The Overview said 15 open, 4 in progress, 0 overdue, 7 done, 32 % done,
     with what is due soon and what was finished last (`run-1`).
  2. Ctrl+Alt+L showed the List layout. With "Last 7 days" in the Display menu, Done said "7 older
     hidden · last 7 days shown" (`run-2`, `run-3`).
  3. Ctrl+O and a one-project export file: the sheet asked Merge or Replace All, and open or
     private. Merge said "Imported 1 project and 4 work items." Garden showed with its leaf icon,
     green theme and #gdn channel, and Lina's window reloaded with it (`run-4` to `run-6`).
  4. In Manage Projects (Ctrl+Alt+P), dragging a project shows a line where it will land. Lina's
     sidebar took the new order within a second (`run-7`, `run-8`). Ctrl+Alt+Shift+A archived
     Learning Japanese ("Archived: read-only") and restored it.
  5. On Pinned, the Board module dragged above OB-1 moved there (`run-9`).
  6. Project Settings, Change Icon and Edit Theme: picking Dark in the theme editor turned the
     sidebar dark while editing, and Auto turned it back. The emoji search found 🌸 for
     "cherry", which showed in the header and the sidebar at once (`run-10`, `run-11`, `run-14`).
  7. Dark in Settings, with Personal Website's blue to teal theme (`run-12`).
  8. Delete Project… (Ctrl+Alt+Shift+D) on Garden asked first, then took it and its channel from
     both windows (`run-13`).
  9. Replace All with the sample file asked again ("Replace every project in Acme Studio?"), then
     said "Imported 5 projects and 56 work items. Cycles aren't part of OpenBoard Online: 3 were
     left out." Both windows reloaded (`run-15`, `run-16`).

  On Linux the Open dialog comes from the desktop's file chooser service. The bare test display
  has none, and the app said so ("The Open dialog couldn't be shown: …"). For the run I used a
  small stand-in for that service; a normal Linux desktop has the real one.

## What the tests, the screenshots and trying it by hand found

While building, the screen tests found:

- **A click outside a sheet closed it and also reached what was under it.** The dimmed area now
  takes the click (a test in `tests/screens.rs`).
- **The filter menus and the new Display menu were drawn under the board's cards.** They are now
  drawn above everything, like the other menus.

The screenshots found that Manage Projects' Done button stuck out of the sheet, and that an
archived project's Restore button looked disabled. Both were fixed.

The hand run found four, each fixed with a test written first, which failed before the fix:

- **On a project theme, the sidebar's grey text could vanish.** On OpenBoard App's violet, the
  counts beside Assigned to me and Pinned were grey on violet at 1.05:1 contrast. Over a theme,
  grey text, lines and hover are now the text color, partly transparent, as the Mac app's
  secondary text is. The test checks at least 3:1 for notes and 2:1 for counts on every demo
  theme, light and dark.
- **A dragged project or pin gave no sign of where it would land.** A line now shows above the
  row it goes before, or below the last one.
- **In Dark, the name a drag carries was black on dark**, for cards (since Dark came in this
  milestone) and for pins and projects. A screenshot test reads the pixels.
- **Settings' Import… button stretched across its row.**

And one I missed: **CI's end-to-end job had failed since the Settings step.** The guest flow test
still pressed Cmd-, to open Account, which now opens Settings. It uses Account's new shortcut now,
and passes against a real server.

## What was built

| Part | Where | Tests |
|---|---|---|
| A project's icon: nothing, one emoji, or a symbol name; checked on create, update and import | `ob-shared/src/rules/icon.rs`; `ob-server` store and import | `project_icons_are_nothing_an_emoji_or_a_symbol_name`; `tests/store.rs`, `tests/import.rs` |
| Overview numbers, the done window, List sections, where new items go, moving projects and pins, deleting a project, a project's look, the import call | `ob-client`: `query.rs`, `ops.rs`, `calls.rs` | 13 in `src/tests/m6_tests.rs` |
| Settings (`settings.json` beside the session), Light and Dark, accent, Display menu, List layout | `ob-app`: `state/settings.rs`, `views/settings.rs`, `views/style.rs`, `views/project.rs` | 8 in `tests/display_screens.rs`; unit tests |
| Overview tab, icons (Lucide drawings for the 111 symbols, the emoji catalog), the project's look (glyph, header tint, sidebar and window tint, grain), Project Settings, the icon picker, the theme editor, the Project menu | `ob-app`: `views/overview.rs`, `icons.rs`, `views/look.rs`, `views/project_settings.rs`, `views/icon_picker.rs`, `views/theme_editor.rs` | `tests/project_screens.rs`; unit tests in `look.rs`, `icons.rs`, `theme_editor.rs` |
| Pinned by project, module pins, Manage Projects, the delete dialog, Import | `ob-app`: `views/pinned.rs`, `views/manage_projects.rs`, `views/reorder.rs`, `views/import.rs` | `tests/project_screens.rs` (19 in all) |
| The sample's icons, themes and pins in the demo | `ob-sdk/src/demo.rs` (already imported the sample) | `ob-server/tests/demo.rs`; CI's `try` job on a Mac |
| Screenshots | `docs/m6/m6-*-linux` (14), `docs/m6/run-*` (16) | `tests/screen_shots.rs` (also run on macOS in CI) |

Menus and shortcuts (Cmd is Ctrl and Option is Alt on Linux and Windows):

- App: Settings… Cmd-, and Account… Cmd-Option-U (Account had Cmd-, until now).
- File: Import… Cmd-O.
- View: Board, Overview, Docs, Archive, Labels and Modules, Members & Access are Cmd-Option-1 to 6
  (Overview is new, so Docs moved from 2 to 3 and the rest by one); Kanban or List Cmd-Option-L.
- Project (new): Project Settings… Cmd-Option-E, Change Icon… Cmd-Option-I, Edit Theme…
  Cmd-Shift-T, Manage Projects… Cmd-Option-P, Archive or Restore Project Cmd-Option-Shift-A,
  Delete Project… Cmd-Option-Shift-D. Delete isn't on a text-editing key such as Cmd-Delete,
  which would fire while typing (the Mac app's rule).

Each is in Cmd-K too. `docs/try.md` has a "What to try (M6)" list for your Mac.

## Defaults

Where the Mac app and the prototype differ, or neither says:

- **New work items go to the bottom of their lane**, as in the Mac app and the prototype. Until
  now they went to the top; Settings can put them there again.
- **Done lanes show all work items**, as the prototype does. The Mac app shows the last 30 days.
- Open at launch: Home. Accent: indigo, the prototype's. Project themes: on the sidebar and
  window. Appearance: System, with the prototype's dark colors for Dark.

## Where it differs from the Mac app and the prototype

- **Icons are drawn with Lucide's icons**, not SF Symbols, which only Apple's systems may show.
  Projects keep the Mac app's symbol names, so a file moves between the two apps as it is; the
  drawings differ a little. A name the app has no drawing for shows the key's first letter.
- **The emoji picker offers emoji up to Unicode 12**, so every system has them.
- **A three-color theme blends as two halves** (first to second, then second to third), since the
  app's gradients take two colors. It looks the same as the Mac app's three-stop blend.
- **A theme's Light or Dark turns the sidebar** (and the theme editor), not the window behind the
  page, which follows the app's appearance. The Mac app also darkens the frame around its page
  card, which this app doesn't have.
- **Settings is a page in the window**, with what applies here. The Mac app's settings for its
  own window (sidebar hiding and swiping, the page frame, full screen, glass cards, the app icon),
  its data folder and backups (the server's job, M7), "Ask before deleting" (work items are
  archived here, not deleted) and Export… aren't in it. Export isn't in the plan; I can add it if
  you want it.
- **Project Settings** has name, key, notes, icon and theme. Labels stay on their tab, and there
  is no color row: a theme's colors do that. Its gear button sits in the project's header.
  Archive Project moved from the header to the end of Members & access, where the prototype has
  it. Managers can change an archived project's settings, as the access rule lets them.
- **Pinned is one page, grouped by project** (the prototype's page), not a section in each
  project's sidebar page as in the Mac app.
- **The project order is the workspace's**, the same for everyone, and guests can't change it.
  The Mac app has one person.
- **Import asks twice before Replace All**, asks whether new projects are open or private, and
  ends with a summary. Every window in the workspace reloads.
- **Pins are buttons** (Pin, Unpin) rather than the Mac app's menus.
- **Delete Project says pages and the channel go too**, which the Mac app doesn't have.

## Not verified, and known limits

- **macOS**: the screen tests, the M6 screenshots and `try.sh` with the new demo checks pass in CI
  on a Mac; the hand run was on Linux only. Please try it on your Mac with `try.sh` (the M6 list in
  `docs/try.md`). If you send the Mac screenshots (artifact `rtl-macOS`), I'll check them.
- **CI**: the last commits were still running when this was written; the reply that brings this
  report says how they ended.
- **On Linux, some emoji are black and white**: the system's DejaVu Sans font has them and comes
  before the color emoji font, and the app can't choose the emoji font itself. Macs and Windows
  draw them in color.
- **Flags show as two letters on Windows**, which has no flag emoji. Windows not checked by eye,
  as you asked.
- **The icon picker marks the current symbol only by its exact name**, as the Mac app does. Four
  demo projects use older names the picker doesn't list (`hammer`, `house`, `graduationcap`,
  `doc.text`), so their picker marks nothing until you pick one; Personal Website's `globe` is
  marked.
- **Unpinning a pin within a moment of making it** can be refused, since the server names the
  pin; the pin stays, and Unpin works again a moment later.
- **Typing in the last 0.7 s before quitting or signing out can still be lost** (from M5). I'd
  make both wait for the save in M7.

## Next, and still waiting on you

M7 is next: the `ob` command and MCP server with API tokens, Docker Compose with backups, macOS
and Windows packages, and the release workflow. Nothing blocks it. The three prototype defaults
and the differences listed in this report and the M3 to M5 reports stay as they are unless you
say otherwise.
