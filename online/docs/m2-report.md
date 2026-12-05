# M2 report: the desktop client

Date: 2026-12-05. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

M2 is done on Linux. The GPUI app signs in, opens the workspace live, and has the sidebar, Home,
Assigned to me, Pinned, the Kanban board with drag, filters, the task sheet, new work item, new
project, labels and modules, the archive, and the Cmd-K command bar. Screens, wording and behaviour
follow the prototype.

Tests: 171 pass in the server, shared rules and client state (`cargo test --workspace --exclude
ob-app`), and 48 pass in the app, plus 5 screenshot tests run with `--ignored`. `cargo fmt`,
`clippy -D warnings` and the text-wrapper check are clean.

The two exit checks:

- **Two apps stay in sync.** `ob-server/tests/client.rs` runs two real clients against a real
  server: a change in one shows in the other; a refused change is taken back; a stale notes save
  keeps both texts; an app catches up after its connection drops; a deactivated person is signed
  out. In the app, `an_event_from_someone_else_moves_the_card_on_screen` checks the board redraws.
  Also run by hand: the real app binary on Linux, against a real server, showed a work item another
  client created within 3 s (`docs/m2/app-live-update-linux.png`).
- **Arabic title and notes on screen.** Screenshots of the board, task sheet, Home and command bar
  with Arabic work items (`docs/m2/`): titles read right to left, mixed Arabic and Latin keep their
  order, and the notes show formatted (heading, bold, list, checklist, quote) right to left. A
  screen test types an Arabic title into New work item and the command bar finds Arabic text.

## What was built

| Part | Where | Tests |
|---|---|---|
| Client state: replica, pending changes, queries, live session | `crates/ob-client` | 20 unit tests; 5 two-client tests against the server |
| Each change settles on its own event | server answers `x-ob-seq` | `a_change_answers_with_the_seq_of_its_event`, `only_the_changes_own_event_settles_it` |
| Sign in, invite or reset link, first-time setup, saved session | `ob-app/src/views/auth.rs`, `app.rs`, `state/prefs.rs` | prefs file is `0600`; link parsing; workspace choice |
| Shell, sidebar, Home, board, drag, filters, sheet, new item, archive, labels and modules, command bar | `ob-app/src/views/` | 19 in `tests/screens.rs` |
| Menus, shortcuts and commands from one table | `views/actions.rs` | `every_command_has_a_menu_item_a_shortcut_and_a_place_in_the_command_bar` |

The screen tests click, drag and type on a real window with the real text system: board lanes and
cards, drag to another lane and within a lane (anchors sent, shown at once), a viewer can't drag or
add, card opens the sheet and Escape closes it, priority picker, Cmd-N creates an item with its own
id, an empty title is refused, offline banner and changes held back, command bar finds Arabic and
runs commands, one overlay at a time, Home sections, sidebar navigation, a guest sees only their
project, archive Restore, filters.

## Decisions made while building

- The client state is its own crate, `ob-client`, so the server's tests drive real clients.
- A change is settled only by its own event (the seq in the server's answer). Settling by "any
  event touching this task" let an earlier change's event clear a later one, and the window flicked
  back; a test caught it.
- In the command bar, Sign Out comes last, so a stray Return never signs you out. Search isn't
  listed in the bar (it opens the bar).
- A lane's status is shown next to its name only when the name differs.

## Not verified

- **macOS**: CI is green on a Mac: the 19 screen tests pass and the 4 screenshots render. You sent
  the Mac screenshots (the proxy blocks artifact downloads here) and I checked them: Arabic titles,
  notes, harakat and mixed text read correctly. They showed two details, now fixed with a test each:
  the command bar wrote shortcuts as ⌘⇧N instead of Apple's ⇧⌘N (and Alt+Ctrl+1 instead of
  Ctrl+Alt+1 elsewhere), and a numbered item in Arabic notes showed "1." with the period on the
  far side instead of ".1" as a browser draws it. Please still try the app itself on your Mac: sign
  in, drag, Cmd-K, an Arabic title and notes.
- **Windows**: not checked, as you asked (its CI job happens to pass).
- The sign-in screens are checked by rendering and by the server's tests, not by clicking through
  them in a test.
- Task history in the sheet comes from the server; the screen tests have no server, so they show
  "Loading…". The live run on Linux did not open a sheet.
- In the notes editor (raw Markdown), a line's direction comes from its first letter, so
  `- [x] كتابة` starts left to right because of the `x` (the platform's text layout decides a line's
  direction, and the editor can't tell it otherwise yet). The formatted view below it is right. The
  live-preview editor in M5 lays out its own lines and will skip Markdown markers when it picks a
  line's direction.
- The session token is kept in a `0600` file, not yet the system keychain.

## Still waiting on you

The three prototype defaults: guests don't see workspace pages; guests can DM only people they can
see; members can create public and private channels. They matter from M4.
