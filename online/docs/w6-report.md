# W6 report: M7 on the web

Date: 2026-12-11. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

W6 is done and was checked here in Chromium, and with it the web plan: the web app has M2's to M7's
screens. W6 added M7's part: Account's API Tokens, for agents and scripts that work through `ob` as
the person (New API Token…, the token shown once with the lines that sign `ob` in, and Revoke), and
signing out that saves first, as the desktop app's Quit did. The page installs as an app of its own,
with the prototype's mark as its icon. `docs/try.md` says what to try in the web app, and the
self-hosting guide covers the web app as it now is.

Every speed target holds in the full run, the page of 256 KB's included: W5's report asked for room
there, and typing on it now misses no frame (6.1). The first load is 92.6 KB of script, 6.2 KB of
styles and 18.7 KB of fonts, compressed (limits 100, 25 and 50).

Tests: 612 unit tests pass, and all 162 browser tests (with the setup that makes their workspace),
in 7.9 minutes: less than half the time of earlier runs, since the browser tests now close what
each of them opened. The server's 366 tests pass. `svelte-check`, both `tsc` checks, clippy and
the size budget are clean. Of 157 faults planted on purpose, the tests caught 152; 4 change nothing
that can show, and the fifth now has a unit test that catches it (see "How it was checked").
Firefox, WebKit (Safari's engine), a Mac, installing on real systems and CI have not run (see "Not
verified").

One thing found at the end is fixed too: on a big workspace the server was slow to work out whom
each guest can see, which it does each time access changes. On the tests' workspace that took 1.2
to 2.3 s; it now takes about 40 ms (see "Found and fixed on the way").

## What was built

| Step | What | Commit |
|---|---|---|
| 6.1 | A long page's formatted text in runs of about 16 blocks that the browser skips out of sight, runs that stay as the text changes, so a key touches one; quotes and lists spaced the same in runs and out; marks above an Arabic first line drawn whole; a table wider than the text scrolls in a box of its own | `77e7daa` |
| 6.2 | API tokens: Account > API Tokens lists the person's tokens (made, last used, expires; an expired one stays, in red); New API Token… (a name, Read and change or Read only, 30 days, 90, a year or never); the token shown once, with Copy and the lines that sign `ob` in to this server and add it to Claude Code; Revoke, asked first; the Account menu, N T and Cmd-K, from any screen | `35d862c` |
| 6.3 | Signing out saves first: what is typed in a page goes at once, "Saving…" shows while changes are on their way (Cancel), and "Sign out anyway?" asks once one was refused or the server hasn't answered in 10 s (Stay, Sign Out Anyway); offline it waits for the connection; a dialog holding words of the person's that weren't saved keeps them signed in, saying why | `399db07` |
| | The browser tests close the browser contexts each test opened (see "Found and fixed") | `ca4a19d` |
| 6.4 | Installing the page as an app: a web app manifest (it opens at `/`, in a window of its own), the prototype's mark as its icons (rounded at 192 and 512 px, one edge to edge that systems cut to their shape, and the iPhone's), drawn by a script of ours; the title bar takes the page's background, light or dark as Settings' Theme says | `d3db727` |
| 6.5 | `docs/try.md`'s What to try for the web app, by area, with its keys; the self-hosting guide for the finished web app, installing it as an app included; the Docker check and the release's image check look for the manifest and icons | `0210b2c` |
| 6.6 | Arabic on the token screens; a table's words kept whole; the speed targets and the first load's budget; screenshots; this report | `52371ff` |
| | The server works out whom each guest can see reading the guest's projects once (see "Found and fixed") | the commit with this line |

## Speed

Measured by `web/tests/e2e/speed.spec.ts` in headless Chromium here, against a debug build of the
server, in the full run.

| Target | Measured |
|---|---|
| A change someone else makes shows within 50 ms of reaching the page | 6.7 to 13.2 ms on the demo's board, 13.7 to 25.9 ms on 1,000 work items |
| A board of 1,000 work items draws within 150 ms | 50 to 82 ms as Kanban, 35 to 51 ms as the List |
| Dragging a card on it misses no frame | 243 frames, none late |
| A channel of 10,000 messages scrolls at the display's frame rate | 1,600 frames, none late; scrolled up through it as older pages load, the longest frame was 16.8 ms; it opens in 20 to 69 ms |
| What one person types on a page shows in the other's browser within 2 s | 264 to 324 ms |
| A page of 256 KB edits at the display's frame rate | Met: no frame late, typing at its end or at its top, for the person typing or the reader (not met in W5) |

**The page of 256 KB.** Each key made the browser style, lay out and paint all of the formatted
text beside the editor (8,588 lines). That text now comes in runs of about 16 blocks, each one the
browser skips while it is out of sight, and the runs stay as the text changes, so a key touches the
run it changes and those in sight. Run on its own after 6.1, the test passed 5 times in 5 with no
late frame, opening the page in 316 to 476 ms (it was 551 to 1,030); W5's build, run in turn on the
same machine, had late frames in 3 runs of 5 and failed once. In the full run, typing at its end
(48 frames) and at its top (45) had no late frame, for the person typing or the reader; opening it
to edit took 669 ms there.

## Arabic

`web/tests/e2e/arabic.spec.ts` has a new test for the token screens, signed in as a member with an
Arabic name ("نوف السبيعي") who has a token named in Arabic and Latin letters ("وكيل التقارير v2")
beside an English one. It checks, by measuring the page, that in Account's list the Arabic name
starts at the column's edge as the English ones do and its words read in order; that New API
Token's name field writes an Arabic name right to left from its first letter; that the sheet with
the new token ("مساعد Claude الليلي") keeps the name apart from its sentence, with the token and
the commands left to right; and that Revoke's question keeps the name apart too. Of 6 faults
planted in what it covers, it caught 5. The sixth, `dir="auto"` on the name's cell, changes
nothing: a browser skips what an isolated name (`<bdi>`) holds when it works out a direction.

6.1's runs reach half a line past the text on every side, because a run shows nothing past its
edges: without that, a pixel of the marks above an Arabic first line (shadda, fatha) was cut off.
The long page's test compares the ink of the lines at runs' edges, skipped and drawn.

The sign-out dialogs' own words name nothing; a refusal they show is the toast's words, which keep
names apart as before. The manifest's name and the icons have no Arabic.

## How it was checked

- **Rules first.** Each rule has a unit test seen failing before its code: the runs (which run a
  block keeps, takes or joins as the text changes); the token rules and words, with the server's
  own cases (`tests/spec/tokens.json`, from `web_spec.rs`: names and lifetimes answered alike in
  Rust and TypeScript); the token list (made, read again and revoked, in any order); M7's rules for
  signing out (saved, slow, refused, offline, and given up on); and the icons (the drawing, the
  PNG writer and reader, the Paeth guess, what a system may cut off) and the theme color.
- **Browser tests in Chromium** against a real server on a new database: the long page
  (`docs.spec.ts`: the runs, spacing as one text, the ink at runs' edges, the wide table),
  `account.spec.ts` (a token made in the page works through the API as its person until revoked;
  a guest's read-only token only reads and may never expire; offline; refusals; a token made after
  its dialog closed; N T from Home), `sign-in.spec.ts` (Saving… until the server has the last
  change, Cancel, the question after 10 s and Sign Out Anyway, a refusal, offline both ways, a lost
  sign-out request), `docs-edit.spec.ts` (text typed offline saved once back, before signing out),
  `install.spec.ts` (below), `settings.spec.ts` (the theme color) and the Arabic test. They also
  fail on any console error or Content-Security-Policy violation.
- **Installing.** `install.spec.ts` runs Chromium itself, as the headless shell the other tests use
  can't install and reports nothing missing whatever the page. With a profile on disk, Chromium's
  install check finds nothing missing (in a private window it says that is what it misses, so the
  check does run). Chromium also decodes each icon and it matches our drawing, pixel for pixel
  where opaque.
- **The full run** of the browser tests: all 162 tests (with the setup) passed, in 8.9 minutes, and
  again in 7.9 minutes on the server with the faster query below, with no slow statement in its
  log (earlier runs logged 31 to 38).
- **Planted faults.** For each step, a script changed the code in one place at a time and ran the
  tests that should notice: 6.1 32, 6.2 37, 6.3 31, 6.4 34, 6.6 6 and the server's query below
  17, so 157 in all, about 30 a step where W5 had 518 (as the question in the thread proposes).
  The tests caught 152. Of the rest:
  - 1 got a unit test that catches it (6.2): a token listed twice when reading the list crossed
    its making.
  - 4 change nothing that can show: `pa < pb` for `pa <= pb` in the PNG writer's Paeth guess
    (6.4) gives the same guess for every one of the 16.7 million byte triples, checked one by one;
    `dir="auto"` on an Arabic token's name (6.6, above); and in the server's query, an archived
    project counted as archived (archiving never hides anyone) and repeats kept by its first
    `UNION ALL` (the second `UNION` removes them).

  Some were caught only after a test was made stronger: in 6.1, a run's side padding, once the ink
  comparison was made exact; in 6.4, two of the PNG filters swapped in both the writer and the
  reader, which every unit test passed: only Chromium decoding the icons sees it.
- **Found and fixed on the way:**
  - The browser tests left open every browser context they opened, each signed in and following
    every change, for the rest of the run. Late in a run, tests ran out of their 30 s and the
    system stopped Chromium for its memory (the failures in W5's and 6.1 to 6.3's runs). Each test
    now closes what it opened: a full run takes 9 minutes, was 17 to 19, and both full runs
    since passed every test.
  - A table's words were cut across lines (6.6, seen on a screenshot): since W4, a table wider than
    the page squeezed its columns by breaking words anywhere, as the page's text does for a long
    link. A table's words now stay whole, a column is as wide as its longest word, and a table too
    wide scrolls in its box. The long page's test checks that no word of its table is cut.
  - Whom each guest can see (seen in the server's log): the server works it out before and after
    every change of access (a person's role, a project's people or visibility, a private channel's
    members), inside the change's transaction, and when someone comes online, for each guest
    connected. It read the guest's projects again for each person in the workspace, so it grew
    with guests, people and projects together: on the tests' workspace at the end of a run (153
    people, 27 guests, 156 projects) it took 1.2 to 2.3 s each time, and the log had shown it in
    every full run since W5's. A new migration reads a guest's projects once: there it now takes 37
    to 46 ms for all the guests, 3 to 4 ms for one guest (was 77 to 99), and a member's view, which
    reads no projects, about 3 ms (was 2: the query takes a little longer to plan). Two server
    tests check it: whom each person sees, against the Rust access rule on a varied workspace
    (guests on open, private and archived projects, taken off every project, deactivated, in
    channels, and in a second workspace), and the time on a big workspace (180 people, 30 guests,
    150 projects: 4.0 s before, 58 to 82 ms now; the test allows 250, and 30 for one person's
    view). Before the change, the new query gave the same answer as the old for every person in
    every workspace of the databases earlier test runs left.
- **By hand.** `try.sh` from an empty data folder as a user without privileges, then the guide's
  steps in Chromium itself (signed in as Maya, its install check finding nothing missing, a work
  item made with C, Account's API Tokens) and with `ob` (sign-in on a terminal, `whoami`,
  `projects`, `tasks`, `show`, `search`, `add`, `move`, `edit`, `done`, `archive`); stopped and
  started again, the changes were kept. `scripts/compose-check.sh`: all good, with its new part
  fetching the manifest and every icon from the image's server. actionlint and shellcheck: clean.
  And on a fresh demo workspace in Chromium, the screens in `docs/w6/`: a long page with its table,
  API Tokens, New API Token, the token shown once (its secret hidden in the picture), Revoke's
  question, "Saving…", "Sign out anyway?", "Waiting for the connection", API Tokens with Arabic
  names in dark, and the icons, light and dark.

## Differences from the prototype and M7

Where the prototype draws nothing (API tokens, signing out, installing), M7's desktop screens were
followed. These differ from the prototype, or from M7:

**Long pages**

- Quotes, and lists with blank lines between their items, are spaced as other blocks are (0.6em),
  as in the prototype; since W4 they took 1em.
- A table wider than the text scrolls in a box of its own, with its words whole.
- A run not yet drawn counts as 800 px in the scrollbar until it is first drawn, so on a long page
  the scrollbar's thumb can change a little as runs come into sight.
- A line's text may sit a pixel from where it would be without runs (the run's place is rounded).

**API tokens**

- Revoke asks first (M7 revoked at once).
- New API Token… is N T (M7: Cmd-Opt-T).
- The commands say `ob` (M7 showed the path of the app's own `ob`), with a note that `ob` comes
  with each release.
- A date shows its year when it isn't this year (M7 showed the month and day only).
- Guests can make tokens, as in M7: a guest's token can reach only what the guest can.

**Signing out**

- Offline, the web app waits for the connection rather than asking "Sign out anyway?" as M7 did:
  only the server can end a browser's sign-in (an HttpOnly cookie). Sign Out Anyway, offline,
  waits for the connection too.
- There is no Quit or Close Window: closing the tab with words not yet saved, the browser asks
  first (since W4).

**Installing and releases**

- The installed app's title bar takes the page's background, light or dark, not a project's
  theme. The splash screen on phones is light only: a manifest has one background.
- Chrome and Edge offer installing only over HTTPS (or on `localhost`); Firefox only on Windows;
  Safari with File > Add to Dock on a Mac and Share > Add to Home Screen on iPhone and iPad.
- A release is the server's image and `ob` for Mac, Windows and Linux; the desktop app's DMG and
  installer went with it.

## Not verified, and known limits

- **Firefox and WebKit** (Safari's engine) aren't available here. CI runs every browser test in
  them too, but GitHub Actions has been off since 2026-12-06.
- **A Mac**: Safari, the keys with a Mac keyboard, and Add to Dock.
- **Installing on real systems**: Chromium's install check here finds nothing missing, but the app
  was never installed into a Dock, a Start menu or a Home Screen, so the icons there and the
  title bar's color were seen only as pictures.
- **The release workflow** can't run while Actions is off. Its new image check is the test
  `compose-check.sh` ran here; the workflow itself passes actionlint only.
- **Claude Code** wasn't connected to `ob mcp` (as in M7: `ob`'s own tests run `ob mcp` over
  stdio, and the `claude mcp add` line is Claude Code's documented form).
- **Real HTTPS**, which installing needs: Caddy with Let's Encrypt on a real domain wasn't tried.
- **Slow networks** for signing out were made in the tests (a slow, refused or lost request, and
  offline), not met on a real network.
- **The speed numbers** come from headless Chromium in a Linux container, at 60 frames a second,
  with a debug build of the server.
- **Screen readers** weren't run; names, roles and focus are checked by the browser tests only.
- Account's Last used is as fresh as when Account was opened, as in M7.
- Signing out offline and then closing the tab leaves the browser signed in: only the server can
  end it, once the connection is back.

## Choices made

- **Runs of 16 blocks.** Each block skipped on its own was slower: thousands of elements for the
  browser to track. Cutting runs where the text's content says was tried and dropped: the block
  being typed in changes every key, which would move every cut after it.
- **The token screens load when used**: Account (2.8 KB compressed) and the token rules (1.0 KB)
  the first time Account opens, the dialogs (1.6 KB) the first time one opens. The sign-out
  dialogs are in the first load, since they must show offline.
- **The new token's sheet shows even when New API Token… was closed** before the server answered,
  since the token is never shown again.
- **The icons are drawn by a script of ours** (`web/scripts/icons.mjs`), with its own PNG writer,
  so they come out the same on every machine: 43 KB for the four, where Chromium's screenshots of
  the mark were 172 KB and dithered.
- **The first load** grew from 92.5 KB to 92.6 KB of script: the token list and the sign-out
  dialogs came in, Account went out.

## Still waiting on you

- The question in the thread on the checks I run at each step is still open; W6 planted about 30
  faults a step meanwhile.
- The three defaults from the prototype in W4's report are still as built: guests have no
  workspace pages, guests message only people they can see, and members make public and private
  channels. Say if any of them should change.
- GitHub Actions, if you turn it back on: CI would run the browser tests in Firefox and WebKit, and
  I'd run the release workflow without a tag and fix what it finds. A release (the tag
  `online-v0.1.0`) only when you say. When you want all this on the main branch, I can open a pull
  request.

## Next

The page editor like Notion's that you approved (ProseMirror), as a milestone of its own: the
demo's editor with tables, task checkboxes, and leases, conflicts and History working as they do
now; a block's direction kept only when it changes; pages still kept as Markdown. Arabic, speed,
two browsers and a report, as for W1 to W6.
