# OpenBoard Online on the web: stack and plan

Date: 2026-12-08. Status: W0 to W6 are done (`docs/w0-report.md` to `docs/w6-report.md`), built
with Svelte 5 as proposed below; you confirmed the stack on 2026-12-10. Next: the page editor like
Notion's that you approved on 2026-12-11.

You asked to drop the desktop app and make a web version, with performance first and the stack
chosen on merit. The server, its rules and its tests stay; the app becomes a web page that the
same Rust server sends.

## The stack

- **Svelte 5 with TypeScript**, built by Vite into plain static files. Svelte compiles each
  component into direct DOM updates: when a work item, a message or a page changes, only the
  nodes that show it are touched, with no virtual DOM to compare.
- **Served by the Rust server itself**, from the same address as the API: no Node.js in
  production, still one server and one Docker image. Files are named by their content, so a
  browser keeps them for a year and only downloads what changed in a release, and they are
  sent compressed (brotli).
- **The board's dragging is our own**, with pointer events and a live card that glides into its
  slot, as the Mac app learned: the browser's built-in drag and drop drops its picture on release,
  which reads as a jump.
- **Long lists** (a channel's messages, search results) draw only the rows on screen, with
  [virtua](https://github.com/inokawa/virtua) (about 3 KB; chat-style scrolling from the bottom).
  A big board keeps every card in the page instead, so Tab, screen readers and find in page reach
  them all: the browser skips drawing the cards out of sight (`content-visibility`), and a long
  lane draws in batches (W1: a board of 1,000 work items shows in about 40 ms).
- **The page editor is [CodeMirror 6](https://codemirror.net)**, loaded only when a page is
  opened: it stays fast on very long documents, handles input methods, and reads each line's
  direction on its own, so Arabic and English lines sit together correctly.
- **Markdown** for notes, chat and pages: [markdown-it](https://github.com/markdown-it/markdown-it)
  with raw HTML turned off, plus our chips for people, work items and pages.
- **The look is the prototype's**: it is already HTML and CSS, so its styles move over almost as
  they are, split per component (Svelte scopes each component's CSS), with CSS logical properties
  so layouts mirror correctly around Arabic text.
- **Types come from Rust**: the TypeScript types for the API are generated from the server's own
  Rust types ([ts-rs](https://github.com/Aleph-Alpha/ts-rs)), and CI fails if they drift.
- **Tests**: Vitest for the client's store and rules (the Rust client's tests ported as the spec,
  as `ob` ported the Mac app's), and Playwright for end-to-end runs and screenshots in Chromium,
  Firefox and WebKit (Safari's engine).

## Why this one

| | Svelte 5 | SolidJS 2 | Rust in the browser (Leptos) | React 19 | Pages from the server (htmx) |
|---|---|---|---|---|---|
| Download before app code | a few KB to about 15 KB | a few KB | WebAssembly: several times larger than the JS options | about 60 KB | about 15 KB |
| Speed of updates | close to hand-written JS | close to hand-written JS, a little ahead | close, but every DOM change crosses from WebAssembly to JS | slower: compares a virtual DOM | each click waits for the server |
| Live chat, board, typing | only the changed nodes update | only the changed nodes update | only the changed nodes update | re-renders components | needs a server round trip per change; no instant (optimistic) changes |
| Arabic | the browser's own shaping and direction | same | same | same | same |
| Maturity | stable since October 2024 (5.57 in September 2026) | 2.0 came out on 19 November 2026; its libraries are still catching up | before 1.0 | very mature | mature |
| Reuses our Rust client code | no: ported, types generated | no: ported, types generated | yes | no | partly |

Svelte 5 gives near the best speed with small downloads and two years of stable releases. Solid 2
would be a little smaller and faster, but it is three weeks old and few of its libraries support
it yet. Leptos would reuse our Rust client code but makes the first visit download much more and
builds much slower. React is the common choice and the heaviest. Server-rendered pages can't keep
a board, a chat and an editor live and instant. Vue's new mode without a virtual DOM (Vapor) is
still a release candidate.

What decides speed in practice is mostly outside the framework, and the plan covers it: send
little (the editor and chat code load on first use), draw only what is on screen, keep the
workspace in memory and patch it from the live connection, and never wait for the server to show
a change (changes appear at once and settle when the server answers, as in the desktop app).

## What carries over

- **The server, unchanged in its rules**: every API, access rule, event, import, API token, the
  setup token, Docker Compose, backups, HTTPS through Caddy, and its tests (373 with `ob`'s).
  Added for browsers: sign-in with a cookie that scripts can't read, checks that refuse requests
  from other sites, and serving the web app's files.
- **`ob` and its MCP server**, as they are. The token dialog shows `ob login <your server>` and
  where to download `ob`; releases keep `ob` for Mac, Windows and Linux.
- **The Rust types and rules** (`ob-shared`), the Rust client (`ob-sdk`, used by `ob`, the demo
  and the tests), the demo workspace and `try.sh` (which will open the browser).
- **Every product decision** from M2 to M7: the screens, defaults and differences in the reports.
  The features the Mac app inspired (list view, Overview, pins, themes, icons, settings, import)
  come to the web too, since the server keeps them.

## What goes

- **The desktop app** (`crates/ob-app`, built on GPUI), its vendored GPUI patches for Arabic, the
  Arabic lab app, its 222 tests and 48 screenshot tests (redone in Playwright), and the Mac and
  Windows app packages (DMG, installer, app icon files) with their release jobs.
- **Desktop-only behavior**: the menu bar (the app gets its own menus in the page, and Cmd-K),
  waiting on Quit (a tab asks before closing with unsaved typing, and sends it as it closes), the
  Dock icon and window tint.

## What changes for people

- **Open a link instead of installing**: `https://board.example.com`. Chrome and Edge can also
  install it as its own window, and Safari can add it to the Dock.
- **Shortcuts**: the browser keeps Cmd-N, Cmd-T, Cmd-W, Cmd-Q, Cmd-1 to 9 and several Cmd-Option
  keys (Cmd-Option-U shows the page source in Chrome). So the web app uses Cmd-K for everything
  plus single keys when you aren't typing (for example C for a new work item, / to search), and
  every action stays in a menu.
- **Arabic** in titles, notes, chat and pages takes its direction paragraph by paragraph, as in
  the desktop app; the browser draws harakat and mixed text itself.

## Speed targets, checked in CI

- First load, from sign-in to the board: at most 100 KB of JavaScript and 25 KB of CSS,
  compressed. The editor and chat load when first opened. The fonts are the server's own files,
  split by script so a page fetches only what it shows; the page preloads at most 50 KB of them
  (the Latin regular face, 19 KB).
- A change made by someone else shows within 50 ms of reaching the browser.
- A board with 1,000 work items draws in under 150 ms, and dragging keeps the display's frame rate.
- A channel with 10,000 messages scrolls smoothly.

Playwright measures these on the demo workspace and on a generated large one; a build that misses
one fails.

## Milestones

| | What | Like |
|---|---|---|
| W0 | The desktop app removed; the server serves the web app and signs browsers in with a cookie; the web project, generated types, tests and speed checks in CI | |
| W1 | Sign in, join, setup and reset links; sidebar; Kanban board with dragging; work item details; new work item; labels and modules; filters; search and Cmd-K; Home; archive; live updates; Arabic | M2 |
| W2 | Members, invites, roles, access, assignees, Assigned to me | M3 |
| W3 | Chat: channels, direct messages, Markdown, unread and mentions, presence, search | M4 |
| W4 | Docs: page tree, editor with autosave, one editor at a time, live view, history, conflicts | M5 |
| W5 | List view, Overview, pins, themes and icons, settings, manage projects, import | M6 |
| W6 | API tokens, safe closing, installable app, `try.sh`, self-hosting guide, release; report | M7 |
| W7 | Pages edited in place, like Notion: the formatted page is the editor (`/` for blocks, Markdown shortcuts, handles, `@`, tables, checklists); still stored as Markdown | |

Each milestone ends with a report, as before: a test first for every rule, the hand run, and what
couldn't be checked.

### W1 steps

The screens of M2 on the web, with the prototype's markup, styles and wording. The client's
rules are ported from `crates/ob-client` and `crates/ob-shared`, with their tests as the spec.

| Step | What | Checked by |
|---|---|---|
| 1.1 | Client state in TypeScript (`web/src/lib/state/`): the access rule, Arabic folding, positions, the replica and its events, the changes (work items, lanes, labels, modules, projects, pins) shown at once and settled by the `x-ob-seq` of their own event, refusals taken back, and the queries (board, Home, Assigned to me, Pinned, archive, search, filters) | the Rust tests, ported to Vitest; a check against a real server that a snapshot plus the later events equals the later snapshot |
| 1.2 | The live session: snapshot, live connection, resume from the last seq or reload, retries after 1 to 30 s, signed out on 4401 or 401, changes sent in order | unit tests with a fake server; two browsers stay in sync |
| 1.3 | Addresses and sign-in screens: sign in, first-time setup, invite link, reset link; `/w/<workspace>/…` addresses, back and forward | browser tests against the server |
| 1.4 | The shell: sidebar, Home, Assigned to me, Pinned, not found, the offline banner (read-only), toasts; IBM Plex Sans Arabic | browser tests |
| 1.5 | The board: lanes and cards, filters, dragging with the pointer (mouse, pen or a finger held still; within and between lanes; the server gets anchors; the card glides into place; lists scroll near their edges), New work item and Add work item; viewers can't drag; one overlay at a time, which comes with New work item | unit tests for anchors, slots and edge scrolling; browser tests that drag with a mouse and a finger, add, filter and refuse, and planted faults they must catch |
| 1.6 | The work item sheet (fields, notes in Markdown, history, pin, archive) at `?item=KEY-N` over any screen, cards and rows that open it, a notes save that crosses another's, New project, labels and modules, the archive | unit tests for the Markdown and the sheet's rules; browser tests, and planted faults they must catch |
| 1.7 | Cmd-K: search and commands; one table of actions gives each its menu item, shortcut and place in Cmd-K | a test that every action has all three; browser tests |
| 1.8 | Arabic on every screen, the speed checks (a remote change on screen within 50 ms, a board of 1,000 work items within 150 ms), screenshots, the W1 report | browser tests and the hand run |

### W2 steps

The screens of M3 on the web, with the prototype's markup, styles and wording, and M3's choices
where the prototype draws nothing. The rules are ported from `crates/ob-client`, with its tests
(`src/tests/members_tests.rs`) as the spec.

| Step | What | Checked by |
|---|---|---|
| 2.1 | People in the client state: the changes (someone's role, deactivating and reactivating, adding, changing and removing someone in a project, one's own name, revoking an invite) shown at once, and refused before sending where the server would refuse; the queries (Members, a person's projects, open invites, the access tab's rows and why, who can be added); the calls that answer with something (an invite link, a reset link, the audit log a page at a time, the sessions, ending one, a new password); the audit log in words | the Rust tests, ported to Vitest |
| 2.2 | Members, for the owner and admins (the sidebar's Workspace section): roles, deactivate and reactivate, reset links; a link is shown once, with Copy | browser tests: the other person's page follows a role change and a deactivation at once |
| 2.3 | Invites and the invite dialog (role, projects with their role, how many uses); the link shown once; revoking | unit tests for the dialog's rules; browser tests: someone joins from the link and sees only those projects |
| 2.4 | A project's Members & access tab: open or private, everyone with what they can do and why, adding, changing and removing people, archiving or unarchiving the project | unit tests for the add row; browser tests, and planted faults they must catch |
| 2.5 | The audit log (100 rows at a time, Show older) and Account (name, password, sessions) | browser tests |
| 2.6 | M3's exit check, the guest flow, end to end in two browsers: invited to one project, joins, gets a work item, is added to a second project and removed again, is deactivated and signed out, comes back with a reset link | a browser test, and planted faults it must catch |
| 2.7 | Cmd-K and the menus get the new screens and Invite People; Arabic on the new screens; screenshots; the W2 report | browser tests and the hand run |

### W3 steps

The screens of M4 on the web, with the prototype's markup, styles and wording, and M4's choices
where the prototype draws nothing. The rules are ported from `crates/ob-client`, with its tests
(`src/tests/chat_tests.rs`) as the spec, and from `crates/ob-shared/src/chat.rs`, with cases the
Rust code writes (`web/tests/spec/chat.json`).

| Step | What | Checked by |
|---|---|---|
| 3.1 | Chat in the client state: channel names, topics, message bodies and mentions, as stored and as the composer shows them; the sidebar's channels and direct messages, who is in them, who can post, rename, let people in and take them out, unread and @ counts; a channel's messages a page at a time, kept current by events (an older copy never replaces a newer one); who is online and who is typing; the changes (post, edit, delete, read, new channel, rename, direct message, add and remove people) shown at once and refused before sending where the server would refuse; what @ offers | the Rust tests and the Rust code's cases, ported to Vitest |
| 3.2 | The live session for chat: message pages fetched between frames, so pages and events meet without gaps; who is online and who is typing, from live frames; "typing" sent at most every 3 s; after a reload, open channels ask for their newest page again, and a page lost with the connection is asked for again once back | unit tests with a fake server; people's sessions against a real server, without a page; planted faults they must catch |
| 3.3 | The sidebar's Channels and Direct messages, with unread and @ counts and who is online; a channel at `/w/<workspace>/c/<channel>`: its header, Markdown messages with mention chips, the New line, edited and deleted messages, older pages when scrolled up, the composer (Enter sends, Shift+Enter starts a new line), read marks; a long channel drawn a screen at a time; chat's code loads when chat is first opened | browser tests in two browsers, and planted faults they must catch |
| 3.4 | @ in the composer (people who can read the channel, then work items), editing and deleting one's own messages, who is typing, who is online | unit tests for the picker; browser tests |
| 3.5 | New channel, New direct message, a channel's members (add, leave, take out), Edit channel, the channel menu; guests make none | browser tests, and planted faults they must catch |
| 3.6 | Cmd-K finds channels, people and messages (the server's search); a work item's "Mentioned in"; @ in a work item's notes | browser tests |
| 3.7 | M4's exit check, a guest can't see or find other channels, in the browser and against the server; a channel of 10,000 messages scrolls smoothly; Arabic on the new screens; screenshots; the W3 report | browser tests and the hand run |

### W4 steps

The screens of M5 on the web, with the prototype's markup, styles and wording, and M5's choices
where the prototype draws nothing. The rules are ported from `crates/ob-client` (`src/docs.rs`),
with its tests (`src/tests/docs_tests.rs`) as the spec, and from `crates/ob-shared/src/docs.rs`,
with cases the Rust code writes (`web/tests/spec/docs.json`).

| Step | What | Checked by |
|---|---|---|
| 4.1 | Pages in the client state: titles and text as the server takes them; a place's pages as a tree, the pages above one and where it can move; who may read, edit, make, move, archive and restore a page; who is editing one, and the text they are typing; this person's editing (the whole text sent at most every 250 ms, saved 700 ms after the last key, one save at a time naming the version it started from; a save that crossed someone else's keeps both texts; text that can't be saved is kept for the person); the changes (new page, rename, move, archive, restore, save, restore a version) shown at once and refused before sending where the server would refuse; History and "Mentioned in" asked of the server | the Rust tests and the Rust code's cases, ported to Vitest |
| 4.2 | The live session for pages: the text goes out as frames, others' frames and leases come in, and frames and saves go out on time while a page is being edited; offline, typed text waits and is saved once back; leaving a page, or signing out, saves first and then lets the page go | unit tests with a fake server; two people's sessions against a real server, without a page: one sees the other's typing within 2 s, and a forced conflict keeps both texts |
| 4.3 | The sidebar's Docs (the workspace's pages as a tree) and a project's Docs tab; a page at `/w/<workspace>/d/<page>`: where it is, its title and version, its formatted text, who is editing it with their text as they type, "Mentioned in"; page chips open their page; the pages' code loads when a page first opens | browser tests in two browsers |
| 4.4 | Editing a page: the editor (Markdown text, each line in its own direction, `@` for people, work items and pages), the title, autosave and what the header says about it, the end of the lease, the conflict dialog | unit tests for the editor's rules; browser tests, and planted faults they must catch |
| 4.5 | History with Restore; New page, Move, Archive and Restore; the page menu, its keys and Cmd-K (pages found by title and text, the page commands); `@` offers pages in messages and notes | browser tests, and planted faults they must catch |
| 4.6 | M5's exit check in two browsers (typing seen within 2 s; a forced conflict keeps both texts); a long page edits without dropped frames; Arabic on the new screens; screenshots; the W4 report | browser tests and the hand run |

### W5 steps

The screens of M6 on the web: the prototype's where it draws them (the Overview's per lane and per
person cards, the project header's tint, Pinned), and M6's elsewhere (the Mac app's screens as M6
built them: Settings, the Display menu, the List layout, the Overview's numbers, Project
Settings, the icon picker, the theme editor, Manage Projects, Import). The rules are ported from
`crates/ob-client`, with its tests (`src/tests/m6_tests.rs`) as the spec; W1 already ported most
of them (the done window, where new work items go, moving projects and pins, deleting a project,
a project's look and icon).

| Step | What | Checked by |
|---|---|---|
| 5.1 | The rest of M6 in the client state: the Overview's numbers; who may import, the import call and its summary; this browser's settings, kept in the browser (a missing or unknown value takes its default) | the Rust tests, ported to Vitest; unit tests for the settings |
| 5.2 | Settings, a page: open at launch, where new work items go, Light, Dark or System, the accent, density, how far a project's theme reaches, the board's display defaults; the board's Display menu (Kanban or List, what cards show, the backlog column, density, how much of a Done lane shows, and how many older items it hides); the List layout, a section per lane | unit tests for the settings' rules; browser tests, and planted faults they must catch |
| 5.3 | The Overview tab: Open, In progress, Overdue and Done, progress by status, Due soon, Recently completed, per lane, open work per person, each label's and module's done of total; modules pinned from it and from Labels and modules | browser tests, and planted faults they must catch |
| 5.4 | Project icons and themes: icons drawn (Lucide's drawings for the Mac app's symbols, and emoji), the project's glyph and header tint, and its theme on the sidebar and the window; Project Settings (name, key, notes, icon, theme), the icon picker with emoji search, the theme editor (shown live, saved when it closes); the Project menu, its keys and Cmd-K; icons and the emoji list load when first used | unit tests for the look's rules (colors, contrast over a theme); browser tests, and planted faults they must catch |
| 5.5 | Pinned by project, a pin dragged among its project's pins, Unpin; Manage Projects: the workspace's order by dragging, archive and restore, delete (asked first); Import for the owner and admins: an export file, Merge or Replace All (asked twice), new projects open or private, the summary, and every browser of the workspace reloads | browser tests in two browsers, and planted faults they must catch |
| 5.6 | Arabic on the new screens; the speed targets and the first load's budget still met; screenshots; the W5 report | browser tests and the hand run |

### W6 steps

M7 on the web: the app's part of M7 (API Tokens on Account and the token dialog; signing out saves
first) made for browsers, and the shipping around it (installing the page as an app, `try.sh`,
the self-hosting guide, releases without the desktop packages). The server's tokens, `ob` and its
MCP server, Docker Compose and backups are M7's and don't change. First, the room the W5 report
asked for: typing on a page of 256 KB missed a frame now and then on this machine, in W4's build
too.

| Step | What | Checked by |
|---|---|---|
| 6.1 | A long page's formatted text in runs of about 16 blocks that the browser skips out of sight (`content-visibility`; each block alone was slower), runs that stay as the text changes so a key touches one, with the same spacing around quotes and lists, and nothing clipped (Arabic marks included; a wide table scrolls in a box of its own) | the long page's speed test, passing run after run; unit tests of the runs; browser tests of the spacing, the marks and the table; planted faults |
| 6.2 | API tokens in the client state (the person's tokens, read when Account opens; one made heads the list and one revoked leaves it once the server answers, as M7's did) and Account > API Tokens: New API Token… (name, Read and change or Read only, when it expires), the secret shown once with Copy and the `ob login <this server>` line, where to get `ob`, and Revoke asked first; the Account menu, keys and Cmd-K | M7's rules as unit tests; browser tests (a token made in the page works through the API until revoked); planted faults |
| 6.3 | Signing out saves first: what is typed in a page goes at once, "Saving…" shows while changes are on their way (Cancel), and "Sign out anyway?" asks once one was refused or the server hasn't answered in 10 s (Stay, Sign Out Anyway); offline it waits for the connection, as only the server ends a browser's sign-in; a dialog showing the person words of theirs that weren't saved keeps them signed in, saying why; closing the tab asks then too | unit tests for the rules; browser tests with a slow server, a refusal, offline and a page's typed text; planted faults |
| 6.4 | Installing the page as an app: a web app manifest (it opens at `/`, in a window of its own), the prototype's mark as its icons (rounded at 192 and 512 px, one edge to edge that systems cut to their shape, and the iPhone's), drawn by a script of ours, and the page's background as its theme color, light or dark as Settings' Theme says | unit tests of the drawing and the files; browser tests of the manifest, the icons and the theme color; Chromium's install check |
| 6.5 | What to try in the web app, W1 to W6 (`docs/try.md`; the demo already has W5's icons, themes and pins); the self-hosting guide for the finished web app, installing it as an app included; the Docker check and the release's image check that the manifest and icons are there; the release workflow (the server image and `ob` for Mac, Windows and Linux) | `try.sh` from an empty data folder as a user without privileges, then the guide's steps in Chromium and with `ob`; `scripts/compose-check.sh`; actionlint and shellcheck; the workflow can't run while Actions is off |
| 6.6 | Arabic on the new screens; the speed targets and the first load's budget; screenshots; the W6 report | browser tests and the hand run |

### W7 steps

The page editor you approved on 2026-12-11 after its demo: editing a page edits the formatted page
itself, as in Notion, instead of its Markdown beside a formatted copy. ProseMirror (and
`prosemirror-tables`) replaces CodeMirror, in the chunk that loads when editing first starts.
What stays: pages are stored as Markdown (the server, History, `ob` and the reading view don't
change), and everything W4 wired around the editor (one editor at a time, the text others see as
it is typed, saving after a pause, conflicts that keep both texts, offline, signing out and
closing the tab). A block the person didn't touch keeps its Markdown as written, so opening a page
and typing in one paragraph changes only that paragraph's text.

| Step | What | Checked by |
|---|---|---|
| 7.1 | The editor's document: every block and mark the app's Markdown shows (headings, paragraphs with their line breaks, lists, checklists, quotes, code with its language, rules, tables, bold, italic, strikethrough, code, links), people and pages mentioned as one piece each (`@[Name](user:…)`, `@[Title](doc:…)`) and work items as `@WEB-12`; Markdown in, and out with each untouched block's own text, only changed blocks written again (a 256 KB page's text each key without writing it all) | unit tests: every construct in and out, the app's pages and the 256 KB page unchanged when nothing is typed, a changed block written as the app reads it again, escaping; planted faults |
| 7.2 | Editing in place: the page's editor becomes the formatted page (its look is the reading view's), with the keys of a text box and Undo, Markdown shortcuts as typed (`#`, `-`, `1.`, `[ ]`, `>`, ```` ``` ````, `---`, `**`, `*`, `` ` ``), Backspace at a block's start making it text again, each block in the direction of its first letter (worked out again only for changed blocks), pasted Markdown read as Markdown; wired to the page as the editor is today | browser tests from `docs-edit.spec.ts` for in-place editing (typing seen by others and saved, one editor at a time, a lease running out, crossed saves, offline, signing out right after typing); planted faults |
| 7.3 | The block menu on `/` (with Arabic words to find each block), `+` and the handle beside each block (drag to move, click to choose), the bar over chosen text (bold, italic, strikethrough, code, link), ticking a checklist's box, and `@` with the app's picker (people, work items, pages), writing mentions as today | unit tests for the menus' rules; browser tests by mouse and keyboard, in English and Arabic; planted faults |
| 7.4 | Tables: made from `/`, Tab and Shift-Tab between cells, rows and columns added and removed (the handle's menu and keys), Markdown's pipe tables in and out, a table's direction from its first letter | unit tests in and out; browser tests; planted faults |
| 7.5 | Arabic on the editor; the speed targets (a page of 256 KB opened to edit and typed in at its end and its top at the display's frame rate, for the person typing and someone reading; the first load's budget unchanged); the exit check in two browsers; screenshots; the W7 report | browser tests and the hand run |

## Risks

- The screens are rebuilt from M2 to M7. The server, the rules and their tests don't change, so
  each milestone is mostly the web page.
- This environment has Chromium only; Firefox and WebKit run in GitHub Actions, which is off for
  the repository at the moment.
- The browser's own shortcuts limit the shortcut scheme, as above.
- W7's editor draws the whole page as it edits (the reading view draws it in runs it can skip). The
  demo typed in a page of 256 KB in 3 to 7 ms a key; if the app's page misses frames, the editor
  skips blocks out of sight too. Markdown written back must read as it did, or a page would change
  where nobody typed: untouched blocks keep their own text, and tests read every block back.
