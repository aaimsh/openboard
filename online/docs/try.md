# Trying OpenBoard Online

`scripts/try.sh` builds the server, the web app and `ob`, starts them with the demo workspace and
opens the web app in your browser. It installs nothing: data and logs stay in
`~/.openboard-online-try`, the web app's packages in `online/web/node_modules`, `ob` in
`online/target/try/`, and everything listens on 127.0.0.1 only.

The web app does what the Mac app did, made for browsers: milestones W1 to W6 in
[web-plan.md](web-plan.md), whose reports say where it differs.

## On a Mac

1. Once: `brew install postgresql@16 node` (no need to start Postgres as a service). Rust comes
   from rustup, as for the Mac app (`brew install rustup` if `cargo` isn't there).
2. Get the branch:
   `git fetch origin claude/project-thread-pnz3up && git checkout claude/project-thread-pnz3up`
3. Run `online/scripts/try.sh`. The first run builds the server (a few minutes) and the web app,
   starts them with the demo workspace, prints who can sign in and opens
   `http://127.0.0.1:8787` in your browser.

To be two people at once, sign in as the second in a private window or another browser.

After pulling new code, run `try.sh` again: it rebuilds both and restarts the server. `try.sh open`
opens the browser again. `try.sh stop` stops the server and the database; the next `try.sh` starts
them again with your changes kept. `try.sh reset` deletes the demo data, so the next start makes
it anew. `try.sh people` lists the accounts.

## The demo workspace

Acme Studio, as in the prototype. Everyone's password is `openboard-demo`.

| Email | Name | Role | Projects |
|---|---|---|---|
| maya@acme.test | Maya Chen | owner | all |
| omar@acme.test | Omar Haddad | admin | all |
| lina@acme.test | Lina Saleh | member | OB editor, WEB manager, JP viewer |
| jonas@acme.test | Jonas Weber | member | OB manager, HOME manager |
| rami@contractor.test | Rami Kassem | guest | WEB editor |
| noura@client.test | نورة العتيبي | guest | HOME viewer |
| tom@acme.test | Tom Price | member, deactivated | can't sign in |

The five projects and 56 work items of `samples/sample-data.json`, with the prototype's assignees,
plus its three Arabic and mixed-direction items (WEB-14, WEB-15, HOME-13). WEB and HOME are
private; OB, JP and the archived BLOG are open to members. Due dates move with the day the demo is
made, so they are as near or overdue as the prototype showed them. Maya has OB-1 and the module
Board pinned; Rami has WEB-14. One invite (Omar's, for a guest) is still unused.

The prototype's chat comes too: #general and #random (public), #leadership (private: Maya and
Omar), one channel per project (#ob, #web, #home, #jp, #blog), five direct messages, and its 31
messages in order, with Markdown, mentions of people and work items, Arabic, and one edited
message. Each person has the prototype's unread messages, except those before a message of their
own (posting reads what came before). Messages carry the time the demo was made.

And its nine pages: in the workspace, the Team handbook with Onboarding and How we use OpenBoard
under it, and an Arabic page; in OB, the Release checklist and Architecture notes; in WEB, the
Content plan (a table) with an Arabic About draft under it; in HOME, the Kitchen budget. Maya made
each, and Lina (Rami on WEB, Jonas on HOME) added its last paragraph, so each page's History has
two versions. Messages and pages that mention a page link to it.

The server makes all of it through its own API, as the person who would do it
(`crates/ob-sdk/src/demo.rs`); `crates/ob-server/tests/demo.rs` checks it against the prototype.

## What to try

Every action is in the workspace menu (the workspace's name at the top of the sidebar) and in
search (Cmd-K), with its keys beside it. A key of its own (C) or two in a row (G, then H) works
while you aren't typing in a field. On Windows and Linux, Cmd is Ctrl and Option is Alt.

### Work items

- The board: drag cards between and within lanes, open one, change its fields, archive it (E) and
  restore it from the project's Archive tab (4).
- C for a new work item (an Arabic title works), Cmd-K or / to find anything (try `ترجمة`), the
  filters, Home (G H), Assigned to me (G A) and Pinned (G P).
- Two people at once: Maya here and Lina in a private window. A change in one shows in the other
  within a second.
- Guests: Rami sees only WEB and can edit it; Noura sees only HOME and can only read.
- Offline: stop just the server (`kill $(cat ~/.openboard-online-try/server.pid)`). The page says
  it is disconnected, keeps showing what you saw and tries again by itself; nothing can be changed
  until the connection is back. `try.sh` starts the server again.

### People and access

As Maya (or Omar, the admin):

- Members (G M): change someone's role, deactivate them and reactivate them, make a reset link.
- Invite a guest: Invite People (Shift-I), pick a project and its role, Create link, copy it, and
  open it in a private window: the page says who invited them and to which projects, and once
  they join they see only those.
- A project's Members & access tab (6 on the project): add the guest to another project or change
  their role; their page follows within a second.
- Assign them a work item: it shows under Assigned to me in their window.
- Deactivate them: their page goes back to sign-in, saying they were signed out, and their open
  work items are unassigned.
- Invites (G I) and the Audit Log (G L): every change of access, with who made it.
- Account (G U, or your name at the bottom of the sidebar): rename yourself, change your password,
  sign out your other sessions.

### Chat

As Maya:

- The sidebar lists channels, then direct messages: bold with a count when something is unread, a
  red @ count when someone mentioned you, a green dot for people who are online.
- Open #general: what is new shows under a red "New" line, the message that mentions you is
  highlighted, and the work item WEB-14 shows with its Arabic title. Click it to open it.
- Write: Return sends, Shift-Return starts a new line. `@` suggests people who can read the
  channel, work items and pages; the arrows move, Return or Tab picks, Esc closes the list.
- Point at one of your messages to edit or delete it.
- New Channel (N C), New Direct Message (N M); in a private channel, Channel Members (Shift-U) and
  Edit Channel (Shift-R).
- Cmd-K finds channels, people and messages (try `office`).
- A work item's sheet lists where it is mentioned: messages, and other items' notes. `@` works in
  its notes too.

With Rami in a private window: Rami's page shows only #web and Rami's own direct messages, and
Cmd-K finds nothing from #general. Mention Rami from Maya's window: the message arrives at once,
highlighted. While one of them types, the other sees who is typing.

### Pages

As Maya:

- The sidebar's Docs lists the workspace's pages as a tree: Team handbook with Onboarding and How
  we use OpenBoard under it, and the Arabic writing guide. A project's pages are on its Docs tab
  (3).
- Open Team handbook: the editor is beside the page as it reads. Type: it saves a moment after
  you stop ("Saving…", then "Saved · v3"). View (Shift-E) shows only the page.
- History (Shift-H) lists who saved when; Restore puts an older text back as a new version.
- New Page (N P) makes "Untitled" with its title selected: type a title, press Return, then write.
  Move (Shift-M) puts a page under another; Archive (Shift-A) makes it read-only, and Restore
  brings it back.
- `@` offers pages after people and work items, in messages, notes and pages. A page chip opens
  the page, and each page lists where it is mentioned at its end.
- The Arabic page "دليل الكتابة بالعربية": each paragraph reads in its own direction, in the editor
  and on the page. Cmd-K finds it with `الكتابة`.
- Lina in a private window, both on Team handbook, Maya typing: Lina sees the text as it is typed
  and who is editing; 30 s after Maya stops, Lina can edit.

### Projects, themes and settings

As Maya:

- Open OpenBoard App: its theme (violet to pink, with grain) tints the sidebar and, faintly, the
  page. Each demo project has the sample file's icon and theme; Old Blog's is dark.
- The Overview tab (2): open, in progress, overdue and done; progress; due soon; recently
  completed; each lane; each person's open work; labels and modules.
- The board's Display menu: Kanban or List (also Shift-L), what cards show, density, and how much
  of the Done lane shows (try Last 7 days).
- Settings (G S): Light, Dark or System, the accent, where new work items go, how far project
  themes reach. They are kept in this browser.
- On a project you manage: Project Settings (Shift-S), Change Icon (Shift-O: emoji with search, or
  symbols), Edit Theme (Shift-T: colors, Light or Dark, intensity and grain; each change shows at
  once).
- Pinned (G P): Maya's pins under their project; drag one to move it, Unpin to remove it. Pin a
  module from Labels and modules (5) or from the Overview.
- Manage Projects (Shift-P): drag a project to change everyone's order; archive, restore, and
  delete (it asks first: try it on a project you imported, not the demo's).
- Import (Option-Shift-O, or Settings > Data): pick an export file from the Mac app, then Merge.
  Replace All deletes every project first and asks again; `try.sh reset` brings the demo back.

### Agents, signing out, and the app in its own window

As Maya:

- Account (G U) > API Tokens > New API Token (N T): name it, keep Read and change, pick when it
  expires, Create Token. The next dialog shows the token once and the two lines to use it with.
- In Terminal, from the repository's folder, put `ob` on the path for this window:
  `export PATH="$PWD/online/target/try:$PATH"`. Run the first line
  (`ob login http://127.0.0.1:8787`) and paste the token when it asks (it isn't shown). Then
  `ob whoami`, `ob projects`, `ob tasks WEB`, `ob show WEB-12`, `ob search icon`: each prints
  JSON. `ob help` explains them.
- Change work from Terminal and watch the board: `ob add OB "Try ob" --assignee "Lina Saleh"`,
  then, with the id it printed, `ob move OB-… doing`, `ob edit OB-… --append-notes "Checked."`,
  `ob done OB-…` and `ob archive OB-…`. Each shows in the page within a second, and the item's
  History says "by Maya Chen".
- An agent: `claude mcp add openboard-online -- "$PWD/online/target/try/ob" mcp` (the second line,
  with where `ob` is), then ask Claude Code something like "What's open in WEB? Add a work item to
  OB for checking the release notes, assign it to Lina and move it to In Progress." It can
  archive but not delete.
- A second token with Read only (run `ob login` again with it): `ob` and the agent still read, and
  every change is refused with "This token can only read."
- Revoke a token in Account (it asks first): the next `ob` command, or the agent's next call, says
  the token no longer works.
- Sign Out (Option-Shift-Q) right after typing in a page: the page signs out once the words have
  reached the server ("Saving…" shows if that takes a moment). With the server stopped, it waits
  for the connection instead, and says whether changes are still on their way.
- Install it as an app: in Chrome or Edge, the Install button at the right of the address bar (in
  Chrome also More > Cast, save, and share > Install page as app); in Safari, File > Add to Dock.
  It opens in a window of its own with the prototype's mark as its icon, and its title bar follows
  Settings' Light or Dark.

## The server in Docker

As a team would run it (needs Docker Desktop), beside the demo:

```sh
cd online/deploy && cp .env.example .env
# in .env: OB_DB_PASSWORD=<letters and digits>, OB_PUBLISH=127.0.0.1:8788
docker compose up -d --build                     # the first build takes several minutes
docker compose logs server | grep "setup token"
```

The image holds the web app: `http://127.0.0.1:8788` opens it, on setup, which asks for the
setup token. [self-hosting.md](self-hosting.md) has the rest: HTTPS, invites, backups, updates.
`docker compose down -v` removes it all again.

## Settings

`OB_TRY_DIR` (data folder), `OB_TRY_PORT` (server, 8787), `OB_TRY_PG_PORT` (database, 55433),
`PGBIN` (folder of the Postgres programs), `OB_TRY_SKIP_BUILD=1`, `OB_TRY_EMPTY=1` (no demo
data: set the server up yourself with the setup token it prints), `OB_TRY_NO_BROWSER=1`.

To work on the web app with instant reloads: with `try.sh` running, `cd online/web && npm run dev`
and open `http://localhost:5173`; Vite sends `/api` and the live connection on to the server.
