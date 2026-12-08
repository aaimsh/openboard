# W1 report: M2's screens on the web

Date: 2026-12-08. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W1 is done and was checked here in Chromium. The web app has every screen M2 had, with the
prototype's look: sign-in and the setup, invite and reset links; the sidebar, Home, Assigned to
me and Pinned; the board with its filters, dragging and New work item; the work item sheet; New
project, Labels and modules, and the archive; Cmd-K with the menus and shortcuts; Arabic on every
screen. It stays live with the server and keeps working offline as a read-only page.

The plan's speed targets are met here, on a board of 1,000 work items (numbers below), and a
test fails the build if one is missed. Firefox, WebKit (Safari's engine), a Mac and CI have not
run: GitHub Actions is still off for the repository (see "Not verified").

Tests: 245 unit tests and 65 browser tests pass (plus the setup that makes their workspace).
`svelte-check`, both `tsc` checks and the size budget are clean: the first load is 57.3 KB of
script, 4.7 KB of styles and 18.7 KB of fonts, compressed (limits 100, 25 and 50). Of 310 faults
planted on purpose from step 1.4 on, the tests caught 307; the other three are explained under
"How it was checked".

## What was built

| Step | What | Commit |
|---|---|---|
| 1.1 | Client state in TypeScript: the replica of the workspace and its events, changes shown at once and settled by their own event, refusals taken back, the queries. The Rust client's tests, ported (75), and golden cases the Rust side writes | `abe6962` |
| 1.2 | The live session: snapshot, live connection, catching up, retries after 1 to 30 s, signed out on 401, changes sent in order | `25c5e18` |
| 1.3 | Addresses (`/w/<workspace>/…`, back and forward) and the sign-in, first-time setup, invite and reset screens | `504cd88` |
| 1.4 | The shell: sidebar, Home, Assigned to me, Pinned, Not found, the offline line with its countdown, toasts, IBM Plex Sans Arabic | `dbce8f0` |
| 1.5 | The board: lanes and cards, four filters, dragging with a mouse, pen or finger, New work item and Add work item | `ea1bd20` |
| 1.6 | The work item sheet at `?item=KEY-N` over any screen (fields, notes in Markdown, history, pin, archive, a notes save that crosses another's); New project; Labels and modules; the archive | `bd51eb0`, `19ba82e` |
| 1.7 | Cmd-K (search and commands), the workspace and work item menus, and single-key shortcuts, all from one table of actions | `c048b27` |
| 1.8 | Arabic on every screen, the speed checks and what they needed, screenshots, this report | the commit with this report |

## Speed

Measured by `web/tests/e2e/speed.spec.ts` in headless Chromium here, against a debug build of
the server, on the demo's projects and on a project of 1,000 work items (four lanes of 300, 300,
100 and 300 cards; labels, modules, people, Arabic and two-line titles on some).

| Target | Measured here |
|---|---|
| A change someone else makes shows within 50 ms of reaching the browser | 3 to 21 ms on the demo's board; 9 to 34 ms on 1,000 work items |
| A board of 1,000 work items draws in under 150 ms | 30 to 61 ms from the click to the board on screen; every card is in the page 180 to 280 ms after the click |
| Dragging on it keeps the display's frame rate | no frame missed, in six runs of about 250 frames each at 60 frames a second |
| First load at most 100 KB of script and 25 KB of styles | 57.3 KB and 4.7 KB |

These are from six runs: four of the speed tests alone and two of the whole suite. "On
screen" means the frame that shows it has been drawn. Opening the page at the board, which
fetches every work item first, takes 325 to 425 ms until all 1,000 cards are in it.

What it took, found by measuring:

- **Only the cards in sight slide.** When a change moves cards, those on screen slide to their
  new place (as before); Svelte's own animation measured every card of the lane, and a change on
  the big board took up to 260 ms. Now a change costs one layout: 9 to 34 ms.
- **The browser skips cards out of sight** (`content-visibility`): it doesn't lay them out or
  draw them until they come near the screen. Until a card has shown once, its height is a guess
  (a usual card's), so a long lane's scroll bar can shift a little as you scroll down it.
- **A long lane draws in batches**: 50 cards at once, which fills any screen, and 25 more after
  each frame. The board shows in about 40 ms and fills in over the next 150 to 200 ms, with most
  frames on time (the longest 17 to 46 ms).
- **Moving the slot redraws only the slot.** A lane's cards keep their objects when only the slot
  or the dragged card changes; before, every card of the lane was redrawn at each step of a drag.
- **Lifting a card changes nothing else on the page.** The drag's cursor used to be set on every
  element, which cost a frame on 1,000 cards. Now the lifted card, always under the pointer,
  shows it.

## Arabic

`web/tests/e2e/arabic.spec.ts` goes through every W1 screen with Arabic names and titles: joining
with an Arabic name, the sidebar, Home, Assigned to me, Pinned, the board, the sheet and its
notes, New work item, Labels and modules, the archive, the delete question, Cmd-K and New
project. It checks, by measuring the page:

- Arabic reads right to left and mixed text keeps its order (`راجع WEB-12 اليوم`).
- A title or name on one line in a row starts at the row's start, like the English ones, and
  keeps its beginning when it is cut short. A card's title, notes and fields align to their own
  direction.
- The fields take the direction of what is typed.
- Harakat are drawn by IBM Plex Sans Arabic, and Arabic in code too (IBM Plex Mono has no Arabic,
  so it fell back to the system's font).

33 faults planted in these rules were all caught.

## How it was checked

- **Rules first.** Each rule has a unit test seen failing before its code: the client state (the
  Rust tests, ported), addresses, the board's rules (slots, anchors, edge scrolling, batches, the
  wheel while dragging), the sheet, Markdown, New project, labels, the table of actions and keys.
- **Browser tests in Chromium** against a real server on a new database (`web/tests/e2e/`):
  sign-in and links, the shell, two browsers in step, the board and dragging (mouse and finger),
  the sheet, New project and the tabs, Cmd-K and shortcuts, Arabic, and speed. Most also fail on
  any console error or Content-Security-Policy violation.
- **Planted faults.** For each step from 1.4, a script changed the code in one place at a time
  (a wrong rule, a missing check, a style removed) and ran the tests that should notice: 1.4 13,
  1.5 32, 1.6 112, 1.7 103 and 1.8 50 (33 in the Arabic rules, 17 in the speed work). Where one
  wasn't caught at first, a test was added. Three in 1.8 still aren't, and can't be:
  - Two make the board slower without missing a target here: drawing every card at once (the
    board then shows in 85 to 112 ms instead of about 40) and laying out the cards out of sight
    (every card is then in the page after about 250 ms instead of 200, and one drag in three
    missed a frame). The tests hold the targets, not the way they are met.
  - One isn't a fault in Chromium: a press on a link can't start a text selection there, with or
    without the rule that stops it. Firefox and Safari need the rule, and CI checks it there.
- **By hand**, on the demo workspace in Chromium, light and dark: the screens in `docs/w1/`.

## Differences from the prototype

Where the prototype draws nothing (New project, Labels and modules, the archive, menus), M2's
design was followed. These differ from the prototype, or from M2:

**Sign-in and links**

- "First-time setup" shows only while the server isn't set up, and a new server opens on it.
- Sign-in has "I have an invite or reset link". Password fields say "(at least 10 characters)";
  a reset adds "Your other sessions are signed out."
- "This reset link no longer works", and "Couldn't check this link" with Try again. Signed in, a
  link screen offers "Back to <workspace>". Pasted links that aren't web addresses are refused.

**The shell**

- Toasts last 5 s and a click closes them (M2; the prototype 4.5 s).
- Before the workspace arrives the page says "Loading the workspace…" instead of a banner.
- Offline, the line counts down to the next try (the prototype says "Reconnecting…").
- Assigned to me says "Open work in projects you can see." (M2). Pinned is one list (M2);
  grouping and reordering come in W5.
- A project without a theme tints its head with its color (the prototype is gray).
- No Account button in the sidebar until W2. Each screen names the browser tab.

**The board**

- Four filters (assignee, label, module, priority, as M2), kept per project, with Clear filters.
  The prototype has one assignee filter for all projects.
- Dragging is our own: the card lifts and follows the pointer, a slot opens, the card glides into
  it, and lanes and the board scroll near their edges and with the wheel. A finger holds the card
  a moment first. The prototype uses the browser's drag and drop with a lane outline.
- A lane shows its status only when its name doesn't say it, and cards show their module (M2).
- A new work item shows `KEY-…` until the server numbers it.
- Offline, cards can't be dragged and Add work item and New work item are off.

**The work item sheet**

- Archiving keeps the sheet open with an Archived chip and Restore (M2; the prototype closes it).
  Pin is hidden on archived items. An archived project's items say "This project is archived:
  read-only."
- Closing a notes conflict without choosing keeps both texts (M2). The conflict shows "Saved
  (current)", since the server doesn't say who saved.
- History: no "N edits folded" line (the server doesn't count them); times show the year when it
  isn't this year, and the full time on hover. "No changes yet." and "Couldn't load the history."
- Markdown: only http(s) links are made from bare addresses; a checklist box replaces the bullet
  (M2); work item ids link to the item.
- The due date saves when you leave the field or press Return; half a date shows an error.
- Mentions and "Mentioned in" come with chat, in W3. On a narrow window the sheet scrolls as one
  column.

**New project, Labels and modules, the archive**

- The key hint is the key the server would make, and it is sent, so the new board opens at once
  at its address. The name, key and a key in use are checked before sending.
- "Who can see it" is a choice of two (M2 had two buttons).
- Deleting a label or module that work items use asks first and says what they lose (M2 deleted
  at once). Module descriptions aren't shown or edited (as M2).

**Cmd-K, menus and shortcuts**

- Single keys when you aren't typing (for example C for a new work item, / to search, G then H
  for Home), and Cmd-K, since the browser keeps Cmd-N, T, W, Q and 1 to 9.
- The workspace menu opens from the workspace's name (File, Go, View, Account), and the work item
  menu from ⋯ in the sheet. Items that can't be used show as off; offline ones say why.
- Commands are in Title Case and show their shortcut. The open item's Pin and Archive are in
  Cmd-K ("Pin WEB-1"). Cmd-K does nothing over a dialog (the prototype replaced the dialog).

**Arabic and speed (1.8)**

- A one-line name or title in a list starts at the row's start whatever its language (M2), so a
  list's titles start in one column; the prototype right-aligned Arabic ones.
- The board keeps every card in the page, so Tab, screen readers and find in page reach them all;
  the plan said to draw only the cards on screen (with virtua). The browser skips drawing those
  out of sight instead, and long lanes draw in batches.
- While a card is dragged the pointer shows a closed hand everywhere, and cards it passes over
  don't light up.

## Not verified

- **Firefox and WebKit** (Safari's engine) aren't available here. CI runs every browser test in
  them too, the speed tests included, but GitHub Actions has been off since 2026-12-06.
- **A Mac**: Safari, a trackpad, and `try.sh` with Node from Homebrew. The finger drag was
  tested with Chromium's simulated touches, not a real screen.
- **The speed numbers** come from headless Chromium in a Linux container with a debug build of
  the server. A Mac will differ, usually faster. How they fare on CI's machines and in the other
  browsers is unknown until CI runs.
- **Screen readers** weren't run; names, roles and focus are checked by the browser tests only.
- **Moving a card without a pointer** works between lanes (the sheet's Status field) but not
  within a lane, which needs dragging (accessibility guideline WCAG 2.5.7). It isn't in a step of
  the plan yet.

## Choices made

- **Svelte 5, as recommended.** Your answer on the stack is still open; everything in W1 is built
  on it.
- **Every card stays in the page** (above), instead of virtua. Chat (W3) will still use virtua,
  where 10,000 messages make it worth it.
- **Changes show at once and settle when the server answers**, as in the desktop app; a refused
  change goes back and a toast says why.

## Still waiting on you

- The stack: Svelte 5 is recommended and in use.
- Three defaults from the prototype, built in M4 and M5 and coming back in W3 and W4: guests have
  no workspace pages; guests can message only people they can see; members can make public and
  private channels.

## Next: W2

Members, invites, roles, access, assignees and Assigned to me (M3's screens), on the web.
