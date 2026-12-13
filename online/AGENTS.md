# Working with OpenBoard Online work items

OpenBoard Online is a team's projects, work items, chat and pages, kept on the team's own server.
You can read and change work items with the `ob` command, or over MCP: the server's own endpoint
(`https://<server>/mcp`) or `ob mcp`. Over MCP you can also read and write pages (Docs) and chat.
All of them act as the person whose API token they use, with that person's access, and follow the same rules
as the app: every change shows in everyone's app at once and is kept in the work item's History
under that person's name.

## Signing in

The person makes an API token in the app: Account > API Tokens > New API Token…. A token can read
and change, or only read, and it expires when they chose. The token dialog shows the line that
signs `ob` in.

```
ob login https://board.example.com     asks for the token, checks it and keeps it for this account
ob whoami                              who the token acts as, in which workspace, and until when
ob logout                              forgets the token on this computer
```

`OB_SERVER` and `OB_TOKEN`, when set, are used instead of what `ob login` kept. A token that was
revoked or has expired stops working: make a new one in the app and run `ob login` again.

## Names

- Projects have a key: `WEB`. Use it wherever a project is asked for (the name works too).
- Work items have an id: `WEB-12` (project key, dash, number). Ids never change.
- Status is a lane. Use the lane name ("In Progress", "Review") or a status word:
  `backlog`, `todo`, `doing`, `done`. A project may have several lanes of one status.
- Labels and modules are named per project. Unknown names are refused with the list of real ones;
  run `ob projects` to see them. Agents can't create labels or modules.
- People are named by name or email, or `me` for the token's person. Only people who can change a
  project can be assigned in it; `ob projects` lists them.
- Priority: `none`, `low`, `medium`, `high`, `urgent`. Type: `task`, `bug`, `feature`, `improvement`.
- Due dates are `YYYY-MM-DD`.

## What a token may do

What its person may: see the projects they can see, and change work items where they can change
them (`ob projects` gives each project's `access`: `view`, `edit` or `manage`). A read-only token
only reads. No token manages people, invites, access or other tokens; that stays in the app.

## Command

Every command prints JSON. Errors go to stderr with exit code 1 and say what to fix.

```
ob projects                                  projects you can see: keys, access, task counts,
                                             lanes, labels, modules, who can be assigned
ob tasks WEB [--status doing] [--label Bug] [--module Launch] [--assignee me | --no-assignee]
             [--all] [--archived]            open work items in board order (--all adds done,
                                             --archived lists the archived ones instead)
ob show WEB-12                               one item with notes and change history
ob search "header bug" [--limit 20]          search every project
ob add WEB "Title" [--notes …] [--status todo] [--priority high] [--type bug] [--due 2026-12-01]
       [--label Bug] [--label Design] [--module Launch] [--assignee me] [--top]
ob edit WEB-12 [--title …] [--notes …] [--append-notes …] [--status doing] [--priority …]
       [--type …] [--due 2026-12-01 | --no-due] [--label …]… [--add-label …] [--remove-label …]
       [--module … | --no-module] [--assignee … | --no-assignee]
ob move WEB-12 "In Progress"                 same as edit --status
ob done WEB-12                               move to the Done lane
ob archive WEB-12                            hide it from the board; kept, with its history
ob restore WEB-12                            bring an archived item back to its lane
ob delete WEB-12 --yes                       delete for good (no undo); prefer archive
ob mcp                                       run as an MCP server on stdin and stdout
```

New work items go to the bottom of the first To Do lane; `--status` picks another lane and `--top`
puts them on top. Notes are Markdown (headings, lists, `- [ ]` checklists, quotes, code, bold,
italic, links); the app shows them formatted.

`--label` repeats; on `edit` it replaces all labels, while `--add-label` and `--remove-label`
change some. `--append-notes` adds a paragraph to the notes; prefer it to rewriting `--notes`.

## MCP

Two ways, with the same tools:

- **The server's endpoint**, nothing to install: `https://board.example.com/mcp` (Streamable HTTP)
  with the API token as a bearer header. For Claude Code:
  `claude mcp add --transport http openboard https://board.example.com/mcp --header "Authorization: Bearer obo_…"`.
- **`ob mcp`** on stdin and stdout, after `ob login`:
  `claude mcp add openboard-online -- ob mcp` (with `ob`'s full path if it isn't on the PATH).

Work items: `list_projects`, `list_tasks`, `get_task`, `search_tasks`, `create_task`,
`update_task`, `archive_task`, `restore_task`. They take the same fields as the command, in
snake_case (`append_notes`, `add_labels`, `include_done`, `archived`, `assignee`). There is no
delete tool: archive instead, which can be undone in the app.

Comments: `get_task` returns the item's comments too (author, time, text). `add_comment` (`id`,
`text` in Markdown) comments on it, as people do under its notes; `@Full Name` mentions someone.
Comment only when asked to. Images and files people attached show by their file name.

People: `list_people` (names, emails, roles). A read-only token is offered only the tools that
read.

## Pages

Pages (Docs) are Markdown, in the workspace or in a project, and can sit under other pages.
`list_pages` (all places in tree order, or one: `project` WEB or `workspace`; `archived`),
`get_page` (by id, or by title when only one page has it: content, version, path, `can_edit`,
who is editing it now), `search_pages`, `create_page` (`title`, `content`, `project` or `parent`),
`update_page` (`title`, `content` for the whole text, or `append` to add at the end: prefer it).
A page someone is editing in the app can't be saved until they stop: try later. Agents don't
archive, move or delete pages.

## Chat

`list_channels` (channels and direct messages you can see, with unread counts), `read_messages`
(`channel`: a name like `general`, an id, or a person's name or email for your direct messages;
the newest 30, or `limit` up to 100; `before` a seq for older ones), `search_messages`,
`post_message` (`channel`, `text` in Markdown). Write `@` and someone's full name to mention them
(`@Lina Haddad`), and `@WEB-12` to link a work item. Post only when the person asked you to:
messages notify people and can't be taken back by you.

## Good habits

- Read before you write: `show` the item, or `tasks` the lane, so you don't duplicate work.
- Keep titles short and put detail in notes. Add what you did with `append_notes`.
- Move an item to `doing` when you start it and to `done` when it's finished.
- The work is the team's. Assign people only when asked. To get rid of a duplicate or dropped
  item, archive it; delete only when the person asks.

<!-- The built-in guide (`ob help`, the MCP server's instructions) ends above this line. -->

# Working on OpenBoard Online

OpenBoard Online is the team version of OpenBoard: a Rust + Postgres server (`ob-server`), a web
client that the server sends to browsers, and an agent command (`ob`). It lives in `online/`, a
Cargo workspace of its own. The Mac app and `core/` are not changed by work here.

The plan and design reference are in `docs/design.md`. Read it before changing a rule. The desktop
client (GPUI, M2 to M7) was removed on 2026-12-08 for the web client: `docs/web-plan.md`.

## Layout

- `crates/ob-shared` types, rules, the access function, search scoring and wire types. No I/O, no clock.
- `crates/ob-server` axum + sqlx. `migrations/` are only appended, never edited.
- `crates/ob-sdk` the REST + WebSocket client used by the command, the demo and the scenario tests.
- `crates/ob-client` a client's state without a screen (replica, optimistic changes, queries);
  `ob` reads through it, and its tests are the spec for the web client's store.
- `crates/ob-agent` the agent tools and MCP, shared by `ob` and the server's `/mcp`: `src/agent.rs`
  the work item tools (names people see, through the server's API; each call reads the workspace
  as the person sees it now) and the list of tools, `src/pages.rs` and `src/chat.rs` pages, chat
  and people (`@Full Name` written by an agent becomes a mention), `src/mcp.rs` MCP messages
  (`step` answers one or names the tool to run; versions; read-only tokens see the reading tools
  only). `Api` is how the tools reach the API: `ob_sdk::Client` over the network, or the server's
  own router in process (`ob-server/src/http/mcp.rs`, the Streamable HTTP endpoint: one message
  per POST, no sessions, API tokens only). The first part of this file (above its marker line) is
  the guide built into both (`ob help`, the MCP instructions), so keep it in step with the tools.
- `crates/ob-cli` the `ob` command and `ob mcp` (stdio), as the person whose API token they use:
  `src/command.rs` command lines, `src/config.rs` the sign-in (`ob.json`), `src/cli.rs` runs them.
  `tests/` run the tools, the binary and `/mcp` against a real server.
- `web/` the web app: Svelte 5 and TypeScript, built by Vite into `web/dist/`, which the server
  sends (`OB_WEB_DIR`, `crates/ob-server/src/http/web.rs`). `src/lib/` the code without screens
  (`api.ts` requests, `session.ts` the live session: the snapshot, the WebSocket, resuming, retries,
  changes sent in order, a page's text sent live as it is typed and saved after a pause (time passes
  ten times a second while a page is being edited; a save goes so it outlives the tab), and
  `saveAllNow`, which signing out and closing the tab call first; `route.ts` the addresses,
  `/w/<workspace>/…` and the links' `/join#TOKEN`, and `router.svelte.ts` following them without
  loading the page again (`closeItem` closes a work item's sheet: Back when the app opened it, else
  the address without it); `view.ts` a workspace's screens and their addresses, and `?item=WEB-12`,
  the work item open
  over any of them (a project's key that changed while the page is open still finds it, and the
  address follows the new key); `auth.ts` what the sign-in screens ask the server; `shell.ts` the
  shell's words (and the dialogs that keep the person from signing out), `leaving.ts` signing out
  as M7 did: "Saving…" while the last changes are on their way, then whether to sign out anyway
  once they can't arrive (a change refused, no answer in 10 s), and offline waiting for the
  connection, since only the server ends a browser's sign-in; `toasts.ts` the toasts;
  `settings.ts`
  this browser's settings (Settings and the board's Display menu), kept in its storage: a value
  that is missing or not understood takes its default, and another tab's changes are read again;
  `prefs.svelte.ts` those settings as state the screens follow, and the look they give the page
  (light or dark, the accent's colors, made by `colors.ts` as M6 made them, and the theme color an
  installed app's title bar takes); `board.ts` the
  board's rules: where a dropped card goes and what the server is told, the slot, scrolling near
  edges and with the wheel, the filters' choices, a new work item (at the top or bottom of its lane,
  as Settings say), the lanes Kanban shows, how many cards a long lane (or rows a List section)
  draws each frame; `drag.svelte.ts` dragging cards with the pointer, as the Mac app's
  `BoardDrag.swift` does (it measures the page and moves things; the rules stay in `board.ts`);
  `motion.ts` cards a change moves sliding to their new place, only those in sight, and none for
  people who ask their system for less motion; `search.ts` searching by halving, so the slot and the
  cards in sight are found reading a few cards of a long lane; `filters.svelte.ts` each project's
  filters; `sheet.ts` the work item sheet's rules: when a field's text is saved (the notes with
  people by name, stored as mentions), the choices it offers, its history's words;
  `mentioned-in.ts` a work item's "Mentioned in" messages, read again when messages change, one
  request at a time;
  `new-project.ts` New project's rules: the key an empty field gives (the server's suggestion, which
  knows every project's key), what is wrong with the form; `structure.ts` the Labels and modules
  tab's rules: label colors in turn, renames, what deleting one costs, a module's pin (taken away
  only once the server has made it); `overview.ts` the Overview tab's rules (the progress bar's
  parts, each a share of the whole) and its own icons; `look.ts` a project's look as M6 made it:
  its icon's tile and drawing, its header's tint, and its theme over the sidebar and behind the page
  as Settings' Project themes say; `grain.svelte.ts` the grain over a theme, drawn once for light and
  once for dark into an image the page keeps; `theme-preview.svelte.ts` the theme editor's colors,
  shown everywhere the project's look shows while it is open; `project-settings.ts` Project
  Settings' rules (what Save sends, why it refuses, who may change a project's look, when its
  dialogs close); `icon-picker.ts` the icon picker's (Emoji searched by name or by category, the
  Mac app's symbols); `theme-editor.ts` the theme editor's (handles, swatches, the wave and the
  dial); `drawings.ts` the symbols' drawings (Lucide's, ISC) and `emoji-list.ts` the emoji and
  their names (unicode-emoji-json's, MIT), made by `scripts/drawings.mjs` and `scripts/emoji.mjs`
  (tests check they are up to date): the drawings load the first time an icon needs one, the emoji
  with the picker; `pinned.ts` Pinned's rules (what a pin's row is called, and which pins move: not
  one the server hasn't made yet); `reorder.ts` moving a row of a list to a new place (a project's
  pins on Pinned, the active projects in Manage Projects): where a row dropped on another lands, a
  step with Alt and an arrow, and where the line shows meanwhile; `reorder.svelte.ts` dragging those
  rows with the pointer, as the desktop app did (the row stays, a copy of it follows the pointer, a
  line shows where it would land); `manage-projects.ts` Manage Projects' and deleting a project's
  rules (who reorders, archives and deletes, and which of these dialogs stay open as the workspace
  changes under them, Import's too); `import.svelte.ts` Import: a picked file read as an export
  (one that isn't, or is more than the server takes, is refused before any dialog), the dialog's
  steps (Merge, or Replace All asked twice) and the answer, in the dialog or as a toast once it is
  closed; `people.ts` the owner's and
  admins' screens' rules: who sees them, and Members' rows (who can be changed there, to which
  roles, which projects each person sees); `invite.ts` the invite dialog's rules (a guest invite
  names a project, a guest is never a manager, a role picked for a project picks it) and Invites'
  rows; `project-access.ts` a project's Members & access tab's rules (the add row offers the first
  person who can be added; a guest picked as manager is added as editor, and told so);
  `audit.ts` the audit log read a page at a time, and who each row names; `account.ts` Account's
  rules (the name Save sends, when a password can be sent, a session's last use); `tokens.ts` API
  tokens' rules (a name as the server takes it, what New API Token… offers and asks for, the lines
  that sign `ob` in to this server, Account's rows: an expired token stays listed) and
  `token-list.svelte.ts` the person's tokens, read each time Account opens (one made heads the
  list, one revoked leaves it, once the server answers);
  `clipboard.ts` copying a link, the older way where the page can't use the Clipboard API (a
  plain-http server); `markdown.ts` notes, messages and pages as HTML
  (markdown-it with HTML off: each block's direction from its first letter, checklists, links that
  open outside, work item ids that open their sheet, mentions as chips: people by their names now,
  work items and pages the reader can see, "Hidden work item" or "Hidden page" for the others,
  tables in a box that scrolls them when wide; a page's text a block at a time, so a key makes only
  its block's HTML again, in runs that stay as the text changes (`Chunker`), each an element the
  browser skips while it is out of sight), loaded the first time notes, a channel or a page show,
  by `notes.svelte.ts`, the channel page and the page (its markdown-it, checklist boxes and
  mentions are `page-doc.ts`'s too, its chips and directions the page editor's);
  `reader.ts` what the person can see, for Markdown; `icons.ts` the icons, for `parts/Icon.svelte`
  (which also draws a path of a screen's own, so an icon only a lazy screen uses loads with it)
  and HTML made in code; `lazy.svelte.ts` a screen's code loaded when first opened, tried again
  after a failed load; `channel.ts` the channel page's rules (the composer's words, which key
  sends, what a message or an edit sends, when what is shown counts as read, where the New line
  goes, how the list follows what changes in it); `mention-picker.ts` what `@` offers while
  someone writes (the composer, a work item's notes, a page's editor), which keys choose, what
  picking writes, and where the list goes by the caret; `page-editor.ts` a page's editor (W7:
  ProseMirror, in a chunk of its own with its style sheet, loaded when a page is first edited):
  the page formatted as it reads, edited in place with a text box's keys and Undo, on the page's
  Markdown (each change written back, as `page-doc.ts` writes it), people and pages mentioned as
  their chips, pasted Markdown read as Markdown (a code editor's plain text too; in a table's
  cell, cells go over its cells and anything else is a line), copied text written as Markdown
  (cells chosen as a table of them), a checklist's box ticked with a click, a table's menu under
  the cell it is for; `page-rules.ts` what typing does
  there beyond letters (Markdown typed at a block's start or around words makes what it stands
  for, Backspace right after takes it back, Backspace at a block's start makes it text again,
  Return and Tab in lists, Return after ```, a table's keys: Tab and Shift-Tab from cell to
  cell, Return and Shift-Return to the cell under and over, a row more after the last, Cmd-Return
  a row under; Notion's keys: Cmd-B, Cmd-I, Shift-Cmd-S and Cmd-E mark text, Cmd-Return ticks a
  box, Cmd-D duplicates a block, Shift-Cmd-Up and Down move it);
  `page-menus.ts` the editor's menus as rules without the editor (what `/` offers, found by
  English or Arabic words, which no long word after a `/` slows; where the bar over chosen text
  goes; the address a link typed there goes to), which the page uses before the editor's code is
  there; `page-commands.ts` what the menus do to the document: a line turned into another kind
  of block (lists parted or joined around it), a divider or `@` put in, a block added, duplicated,
  moved, deleted or dragged beside a block of its level (a list's item among items), a table made
  (three columns: the header's row and two rows), a row or a column added beside the cell its menu
  is for or that cell's row or column deleted, the caret from cell to cell, each table kept as
  Markdown has it (its first row the header's, each column lined up one way), a box ticked, the
  chosen text marked or linked (never a mention's); `page-handles.ts` the handle beside each
  block (`+` and the grip: by the block the mouse is over, on the side it reads from; the grip
  drags it, with a line where it would go, and opens its menu, the block shown as chosen, and a
  table's cell its menu is for);
  `page-blocks.ts` what the editor draws on blocks beyond their text, as the formatted page draws
  it: each block's direction (the block's own, worked out again only when it changes), a table in
  its box that scrolls it when wide (an empty cell wide enough to click in), a checklist item's
  box, the work items its text names (a mention as a chip around its id, which stays text to
  edit), worked out again only for the blocks a change touched; `page-doc.ts` a page as a
  document to edit in place (W7): the blocks and marks a page shows as ProseMirror's model, read
  from its Markdown as `markdown.ts` reads it, and written back with each block not changed as it
  was read, to the letter, and a changed one afresh, in Markdown that reads back as that block
  (`canonical` makes a block what its Markdown will read back as: no spaces inside bold's edges,
  lists side by side with different bullets, and so on);
  `channel-forms.ts` chat's dialogs' rules (what a new channel or an edit sends, or which field is
  wrong; where a direct message opens, and where the page goes when a new one crossed the other
  person's or was refused; when a dialog closes because what it is about went); `actions.ts` the
  table of actions:
  each one's name, menu, shortcuts and place in Cmd-K, where it makes sense and what it does, so
  the menus, the shortcuts and Cmd-K are made from one list; `keys.ts` the shortcuts: the table's
  notation, how they read on a Mac and elsewhere, and which presses make them on any keyboard
  layout; `palette.ts` what Cmd-K lists: commands, and the projects, work items, modules, channels,
  people and pages found here (a page by its title or its text as it reads), then the messages the
  server finds, each on one line; `page.ts` a page's
  screen's rules: the lists of pages (the sidebar's, a project's Docs tab), what shows under a
  page's header (who is editing it and for how long, or why it can only be read), the text it
  shows, and where it is mentioned; and editing it: when the editor shows, whom `@` offers, how the
  text stands, saving the title, what the person is told when a lease ends or a save crosses
  someone else's; and keeping pages in order: History's rows and who may restore a version, where
  Move can put a page, why a page can't be made somewhere, when a page's dialog closes),
  `src/lib/state/` the client's state, ported from `ob-client` and `ob-shared` with their tests (the
  replica, changes shown at once, queries, the access rule, Arabic folding, positions; `chat.ts`
  channels, a channel's messages a page at a time, who is online and typing, what @ offers (people,
  work items and pages),
  `chat-rules.ts` channel names, message text and the mentions in it, `docs.ts` pages: what the
  person may do with one, the tree, who is editing which page and the text they type (kept beside
  the snapshot, so a lease or a frame redraws only that page), and the person's own editing (the
  text sent live, autosave, the lease, conflicts that keep both texts), `docs-rules.ts` page titles
  and text as the server takes them, leases and the tree, `time.ts` times as the server reads and
  writes them),
  `src/lib/types/` generated from the Rust types (never edit: `scripts/web-types.sh`),
  `src/screens/` the screens (`Shell.svelte` the signed-in page: the session, the shortcuts, the
  sidebar, the theme of the project on screen over the sidebar and behind the page, new pages
  (which open with their title chosen to type over), closing the tab and signing out, which ask
  or wait while changes are on their way, the
  screens in `screens/shell/` (`Members.svelte` the owner's and admins' list of people,
  `Invites.svelte` the links that still work, `Audit.svelte` the audit log, `Account.svelte` the
  person's name, password, sessions and API tokens, loaded the first time it opens,
  `Settings.svelte` this browser's settings (and Data's Import… for the owner and admins), loaded
  the first time it opens, `Pinned.svelte` the person's
  pins by project, each dragged or moved with Alt and the arrows among its project's pins, and
  Unpin, loaded the first time it opens, `Channel.svelte` a channel or direct message: its header
  (a private channel's members, Edit),
  its messages drawn a screen at a time (virtua) with older pages coming in as it is scrolled up,
  the New line, the composer with what `@` suggests, editing and deleting one's own messages, who
  is typing, read marks; loaded the first time a channel opens, `Page.svelte` a page: where it is,
  its title (a field while editing) and how its text stands, Edit and View, History, Move and
  Archive or Restore (the Page menu's, with their keys), who is editing it
  (their text shows as they type it) or why it can only be read, the page edited in place,
  formatted as it reads (the formatted text in runs of blocks to read, and while the editor's code
  loads), with what `@` offers by the caret, and where it is mentioned; a page opens to edit for
  people who can edit it; loaded the first time a page opens) with
  a project's tabs in `screens/shell/project/` (the board: `Board.svelte` its filters, Kanban's
  lanes (`Lane.svelte`) or the List (`List.svelte`, a section per lane in `ListSection.svelte`),
  and `Display.svelte` the Display menu; `Overview.svelte` its description, numbers, progress,
  what is due soon and what was finished, its lanes and people, and its labels and modules (each
  opens the board filtered by it; a module is pinned there too), loaded the first time it opens;
  `Docs.svelte` its pages and New page, the archive, labels and modules (Pin and Unpin in
  `Structure.svelte`), `Access.svelte` who can do what in it and why),
  and the one thing open over the page, from `screens/overlays/` in `parts/Overlay.svelte`:
  `TaskSheet.svelte` the work item, which saves its fields when they are left and when it closes,
  with what `@` offers in its notes and where it is mentioned,
  `NotesConflict.svelte` a notes save that crossed someone else's, `PageConflict.svelte` a page's
  save that crossed someone else's (keep theirs, or both), `PageUnsaved.svelte` a page's text that
  couldn't be saved, to copy, `NewProject.svelte`,
  `ConfirmDelete.svelte` the question before deleting a label or module that work items use,
  `Palette.svelte` Cmd-K, `Invite.svelte` inviting people, `LinkReady.svelte` a new invite or reset
  link, shown once, with Copy, `Leaving.svelte` signing out while changes are on their way (with
  the page's own code: it shows offline); chat's dialogs, a chunk of their own (`chat-dialogs.ts`)
  loaded the first time one opens: `NewChannel.svelte`, `NewDm.svelte` whom to message,
  `ChannelMembers.svelte` a private channel's members, `EditChannel.svelte` a channel's name and
  topic; a page's dialogs, also a chunk of their own (`page-dialogs.ts`): `PageHistory.svelte` its
  versions, newest first, with Restore, `MovePage.svelte` where it goes; a project's, too
  (`project-dialogs.ts`): `ProjectSettings.svelte` its name, key, notes and icon, saved together,
  and `ChangeIcon.svelte` the picker under its icon in its header, each pick saved at once, both
  with `IconPicker.svelte`; and `ThemeEditor.svelte`, a chunk of its own: beside the sidebar,
  shown live, saved when it closes; the workspace's, a chunk of their own too
  (`manage-dialogs.ts`, which also reads a picked file to import): `ManageProjects.svelte` every
  project the person can see, the active ones dragged into the workspace's order, archived,
  restored and deleted by their managers, `DeleteProject.svelte` the question before a project goes
  with everything in it, `Import.svelte` an export file merged into the workspace or replacing every
  project in it; and API tokens', a chunk of their own (`token-dialogs.ts`): `NewToken.svelte` its
  name, what it may do and when it expires, `TokenReady.svelte` the new token shown once, with Copy
  and the lines that sign `ob` in, even when New API Token was closed before the server answered,
  `RevokeToken.svelte` the question before a token stops working), `src/parts/` pieces they
  share (`Popover.svelte` a panel over a page that isn't dimmed, which a click beside it closes,
  `ProjectGlyph.svelte` a project's icon on its colors, `Menu.svelte` a menu of the table's
  actions, as the workspace's name and the work item's ⋯ show them, `Suggestions.svelte` the list
  `@` offers above the text it writes into, under a work item's notes, or by the caret in a page's
  editor, `BlockKinds.svelte` what `/` offers by the caret in a page's editor, `BlockMenu.svelte` a
  block's menu there (turn into, duplicate, move, delete; a table's rows and columns instead of
  turn into), `TextBar.svelte` the bar over chosen
  text there (bold, italic, strikethrough, code, and a link's field), `CardFace.svelte` what a card
  shows, `TaskChips.svelte` a work item's chips as Settings
  show them, on cards and List rows, `Choices.svelte` one of a few choices as radio buttons, in a
  row or a column), `src/fonts/` IBM Plex
  Sans Arabic and IBM Plex Mono (OFL), served by the server itself. `public/` files sent as they
  are: the tabs' icon (`favicon.svg`) and what installing the page as an app takes
  (`manifest.webmanifest` and the PNGs in `icons/`), all written by `scripts/icons.mjs` from the
  prototype's mark (it draws the PNGs itself, so they come out the same everywhere).
  `tests/spec/` the cases the Rust rules answer (`crates/ob-shared/tests/web_spec.rs`), which the
  ports must answer alike. `scripts/` compresses the build and checks its size budget. `tests/e2e/`
  the browser tests (Playwright), run against a real ob-server on a database of their own
  (`tests/e2e/server.mjs`), each importing `test` from `fixtures.ts`, which closes the browser
  contexts a test opened (left open, their pages stay live on the shared workspace all run long);
  `speed.spec.ts` measures the plan's speed targets on the demo's
  projects, a board of 1,000 work items (as Kanban and as the List), a channel of 10,000 messages
  and a page of 256 KB edited while someone reads it, `arabic.spec.ts` every screen in Arabic
  (chat's, pages', the page's editor, M6's and API tokens' included: names that mix Arabic and
  Latin letters keep their order in sentences), `guest.spec.ts` M3's exit check, a guest's whole
  path from invite to reset link in two browsers, and M4's, a guest seeing and finding only their
  project's channel and their own conversations, in the page and from the server,
  `chat-session.spec.ts` people's chat sessions (`session.ts` and the store) run under Node against
  the server, without a page (`sessions.ts` runs them for pages), `docs-session.spec.ts` M5's exit
  check the same way, two people's sessions on one page
  (what one types reaches the other within 2 s, one editor at a time, a save that crossed another
  keeps both texts), `sign-in.spec.ts` signing in and out, and closing the tab or signing out while
  a change is on its way, and `chat.spec.ts` the sidebar's channels and a channel's page,
  including one of 230 messages scrolled both ways, what `@` suggests, who is typing, and editing
  and deleting one's own messages; `chat-dialogs.spec.ts` New channel, New message, a private
  channel's members and Edit channel; `chat-find.spec.ts` Cmd-K's channels, people and messages, a
  work item's "Mentioned in", and `@` in its notes; `docs.spec.ts` the sidebar's Docs and a
  project's Docs tab, a page's header, someone else's text as they type it with who they are and
  for how long, where a page is mentioned, who can see which page, and a page's text in runs
  (spaced as one text, nothing cut off at their edges, a wide table scrolling, its words whole);
  `docs-edit.spec.ts` editing a page in place: typing seen by others and saved after a pause,
  Markdown formatted as it is typed, Backspace making a block text again, pasted and copied
  Markdown, one editor at a time, View and Edit (the text staying where it reads as they swap), the
  title, `@` by the caret (a work item drawn as its chip), Arabic paragraphs, Undo, a lease running
  out, crossed saves, text that can't be saved, offline, and signing out or closing the tab right
  after typing; `docs-blocks.spec.ts` a page's blocks as in Notion: `/` in English and Arabic, the
  handle beside each block (adding, dragging, its menu and Cmd-/), a box ticked with a click, and
  the bar over chosen text (marks, a link, Cmd-K, all of it drawn on the bar); `docs-tables.spec.ts`
  a page's tables: made with `/`, filled in by keys, rows and columns from the table's menu (its
  grip or Cmd-/) by the cell it is for, an Arabic table from the right, a wide one scrolling in its
  box, Markdown's tables pasted and copied, and what is pasted in a cell; `docs-manage.spec.ts`
  keeping pages in order: New page, History and Restore, Move, Archive and Restore, the Page menu's
  keys, and pages in Cmd-K and after `@` in the composer and notes; `docs-exit.spec.ts` M5's exit
  check in two browsers (what one types shows in the other's page within 2 s, one editor at a
  time, and a save that crossed another's after a dropped connection keeps both texts) and W7's
  (what one makes in place with `/`, a table, a block's menu and the bar shows formatted in the
  other's page within 2 s, and the blocks nobody touched keep their Markdown);
  `settings.spec.ts` M6's Settings (each choice shown at once, in the browser's other tabs too, and
  kept; the theme color following Theme), the board's Display menu, and the List layout;
  `install.spec.ts` the page installed as an app: the manifest and its icons as Chromium reads
  them, and Chromium's own check that it can be installed; `overview.spec.ts` a project's Overview
  (its numbers following changes, the board filtered from it, modules pinned there and in Labels
  and Modules, an empty project, and what a viewer sees); `look.spec.ts` a project's look:
  Project Settings (what Save sends, refusals, the address following a new key), Change Icon, the
  theme editor shown live and saved once, who may change them, and Settings' Project themes;
  `pinned.spec.ts` Pinned (pins dragged with the mouse and with a finger, moved with Alt and the
  arrows, unpinned, a pin the server hasn't made yet, offline); `manage-projects.spec.ts` Manage
  Projects (the order dragged or moved by keys, everyone's sidebar following it, archiving,
  restoring and deleting asked first, a project deleted while on screen, guests); `import.spec.ts`
  Import (from Settings and File > Import…, Merge with private projects and everyone's workspace
  reloading, Replace All asked twice and answered by the test, never the server, files refused,
  offline, an admin made a member while picking a file), with `rows.ts` dragging rows by mouse.

## Build and check

```
eval "$(scripts/pg-dev.sh start)"        # Postgres 16, C.UTF-8, prints DATABASE_URL
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
```

The web app, in `web/` (Node.js 22.12 or newer):

```
npm ci
npm run check            # svelte-check and tsc, warnings fail
npm test                 # unit tests (Vitest)
npm run build            # dist/, compressed; fails past the size budget or with an inline script
npx playwright test      # browser tests: needs DATABASE_URL and dist/; builds ob-server with cargo
npm run dev              # Vite with instant reloads; /api goes to the server on :8787
```

Chromium runs here; CI adds Firefox and WebKit (`OB_E2E_EVERY_BROWSER=1`). After changing a Rust
type the web app uses, or a rule in `ob-shared` the web app ports, run `scripts/web-types.sh` and
commit `web/src/lib/types/` and `web/tests/spec/`: CI fails when they differ. A rule changed in
`ob-client` or `ob-shared` changes in `web/src/lib/state/` too, test first, as on the server.

To try it by hand: `scripts/try.sh` starts a database and server of its own with the prototype's
demo workspace and opens the web app (`docs/try.md`). The demo is made through the API by
`crates/ob-sdk/src/demo.rs`; add each milestone's data there (chat in M4, docs in M5).

Every server test gets a database of its own, cloned from a migrated template (`ob_server::testing`),
and leaves it behind; `scripts/pg-dev.sh clean` drops them.

## Rules

- A test first for every rule. `cargo fmt` and no clippy warnings.
- Migrations are only appended.
- The server decides; every change writes its event in the same transaction.
- Access is one rule: `ob_shared::access` and its SQL twin `ob_project_level`; a test checks they
  agree on every combination. Hidden things answer 404. Whom a person sees (`ob_visible_people`)
  is checked against the Rust rule on a varied workspace, and must stay quick on a big one: it is
  worked out for every guest before and after each change of access.
- Every action has a menu item, a shortcut and a command, all from its one entry in
  `web/src/lib/actions.ts`. One thing open over the page at a time.
- The web app stays small and fast: at most 100 KB of scripts and 25 KB of styles, compressed,
  and 50 KB of preloaded fonts on first load (`web/scripts/budget.mjs`); code for the editor and
  chat loads when first used. A change from someone else shows within 50 ms of reaching the page,
  a board of 1,000 work items draws within 150 ms, dragging on it misses no frame, a channel of
  10,000 messages scrolls at the display's frame rate, and a page of 256 KB edits at it, for the
  person typing and someone reading (`web/tests/e2e/speed.spec.ts`). On long lists, work only on
  what is in sight or what changed: the browser skips cards out of sight (`content-visibility`), a
  long lane (or a List section) draws in batches, a channel draws only the messages in sight
  (virtua), a change touches only the cards it changes, and a page's text is drawn a block at a
  time, in runs of blocks the browser skips out of sight (a run reaches .5em past the text, as it
  shows nothing past its edges, and a table scrolls in a box of its own, its words kept whole).
- No inline scripts and nothing from other sites: the Content-Security-Policy allows only the
  server's own files. Browsers sign in with an HttpOnly cookie, so the page never holds a token.
- Pages and API answers come from the same address; the server refuses changes and live
  connections that other sites' pages start (`web::same_origin`).
