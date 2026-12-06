# Trying OpenBoard Online

`scripts/try.sh` runs everything on one computer: a Postgres 16 and a server of its own, filled
with the requirements prototype's demo workspace, and the desktop app. It installs nothing; data
and logs stay in `~/.openboard-online-try`, and everything listens on 127.0.0.1 only.

## On a Mac

1. Once: `brew install postgresql@16` (no need to start it as a service). Rust comes from rustup,
   as for the Mac app (`brew install rustup` if `cargo` isn't there).
2. Get the branch:
   `git fetch origin claude/project-thread-pnz3up && git checkout claude/project-thread-pnz3up`
3. Run `online/scripts/try.sh`. The first run builds the server and the app (several minutes),
   then opens the app at its sign-in screen with the server and Maya's email filled in.
4. Sign in with the password `openboard-demo`.

Someone else in a second window: `online/scripts/try.sh open lina` (any first name below). Each
person's window remembers its own session.

After pulling new code, run `try.sh` again: it rebuilds, restarts the server, and reopens the open
windows on the new build, still signed in. `try.sh stop` closes those windows and stops the server
and the database; the next `try.sh` starts them again with your changes kept. `try.sh reset`
deletes the demo data, so the next start makes it anew. `try.sh people` lists the accounts.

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

## What to try (M2)

- The board: drag cards between and within lanes, open one, change its fields, archive and restore.
- Cmd-N for a new work item (an Arabic title works), Cmd-K to find anything (try `ترجمة`), the
  filters, Home, Assigned to me, Pinned.
- Two windows, two people: a change in one shows in the other within a second or two.
- Guests: Rami sees only WEB and can edit it; Noura sees only HOME and can only read.
- Offline: stop just the server (`kill $(cat ~/.openboard-online-try/server.pid)`); the app says
  it's offline and holds changes back. `try.sh` starts the server again.

## What to try (M3)

As Maya (or Omar, the admin):

- Members (Cmd-4): change someone's role, deactivate them and reactivate them, make a reset link.
- Invite a guest: Invite People (Cmd-Shift-I), pick a project and its role, Create link, Copy.
  Open a window for the new person, `online/scripts/try.sh open sara@client.test` (any new
  email), choose "I have an invite or reset link", paste, Continue, and join. The join screen
  says who invited them and to which projects; they see only those.
- A project's Members & Access tab (Cmd-Option-6 on it): add the guest to another project or
  change their role; their window follows within a second or two.
- Assign them a work item: it shows under Assigned to me (Cmd-2) in their window.
- Deactivate them: their window goes back to sign-in and says why; their open work items are
  unassigned. Reactivate them, make a reset link, and paste it in their window: it says whose
  password it sets.
- Invites (Cmd-5) and the Audit Log (Cmd-6): every change of access, with who made it.
- Account (Cmd-Option-U, or your name at the bottom of the sidebar): rename yourself, change your
  password, sign out your other sessions.

## What to try (M4)

As Maya:

- The sidebar lists channels, then direct messages: bold with a count when something is unread, a
  red @ count when someone mentioned you, a green dot for people who are online.
- Open #general: what is new shows under a red "New" line, the message that mentions you is
  highlighted, and the work item WEB-14 shows with its Arabic title. Click it to open it.
- Write: Return sends, Shift+Return starts a new line. `@` suggests people who can read the channel
  and work items; the arrows move, Return or Tab picks, Escape closes the list.
- Point at one of your messages to edit or delete it.
- New Channel (Cmd-Shift-C), New Direct Message (Cmd-Shift-M); in a private channel, Channel
  Members (Cmd-Shift-U) and Edit Channel (Cmd-Shift-R).
- Cmd-K finds channels, people and messages (try `office`).
- A work item's sheet lists where it is mentioned: messages, and other items' notes. `@` works in
  its notes too.

With a second window for Rami, the guest (`online/scripts/try.sh open rami`):

- Rami's window shows only #web and Rami's own direct messages, and Cmd-K finds nothing from
  #general (try `general` or `office`).
- Mention Rami from Maya's window: the message arrives in Rami's window at once, highlighted. While
  one of them types, the other sees "… is typing…".

## What to try (M5)

As Maya:

- The sidebar's Docs lists the workspace's pages as a tree: Team handbook with Onboarding and How
  we use OpenBoard under it, and the Arabic writing guide. A project's pages are on its Docs tab
  (Cmd-Option-3).
- Open Team handbook: the editor is on the left, the page as it reads on the right. Type: it
  saves 0.7 s after you stop ("Saving…", then "Saved · v3"). View (Cmd-Shift-E) shows only the
  page.
- History (Cmd-Shift-H) lists who saved when; Restore puts an older text back as a new version.
- New Page (Cmd-Option-N) makes "Untitled" with its title selected: type a title, press Return,
  then write. Move… (Cmd-Option-M) puts a page under another; Archive (Cmd-Option-A) makes it
  read-only, and Restore brings it back.
- `@` offers pages after people and work items, in messages, notes and pages. A page chip opens
  the page, and each page lists where it is mentioned at its end.
- The Arabic page "دليل الكتابة بالعربية": each paragraph reads in its own direction, in the editor
  and on the page. Cmd-K finds it with `الكتابة`.

With a second window for Lina (`online/scripts/try.sh open lina`):

- Open Team handbook in both windows and type in Maya's: Lina's window shows the text as it is
  typed, with "Maya Chen is editing … (30 s)" and no editor. 30 s after Maya stops, both windows
  say so, and Lina can edit.
- On OpenBoard App's Docs tab, the page someone is typing in says "… is editing".

In a window for Rami, the guest (`online/scripts/try.sh open rami`): no workspace pages, and
Personal Website's Docs tab has its two pages.

## What to try (M6)

As Maya:

- Open OpenBoard App: its theme (violet to pink, with grain) tints the sidebar and, faintly, the
  window. Each demo project has the sample file's icon and theme; Old Blog's is dark.
- The Overview tab (Cmd-Option-2): open, in progress, overdue and done; progress; due soon;
  recently completed; each lane; each person's open work; labels and modules.
- The board's Display menu: Kanban or List (also Cmd-Option-L), what cards show, density, and how
  much of the Done lane shows (try Last 7 days).
- Settings (Cmd-,, or Settings at the top of the sidebar): Light, Dark or System, the accent,
  where new work items go (the bottom of their lane, unless you pick the top), how far project
  themes reach.
- The Project menu on a project you manage: Project Settings (Cmd-Option-E), Change Icon
  (Cmd-Option-I: emoji with search, or symbols), Edit Theme (Cmd-Shift-T: colors, Light or Dark,
  intensity and grain; you see each change at once, and it saves when it closes).
- Pinned (Cmd-3): Maya's pins under their project; drag one to move it, Unpin to remove it. Pin a
  module from Labels and modules or from the Overview.
- Manage Projects (Cmd-Option-P): drag a project to change everyone's order; archive, restore, and
  delete (it asks first: try it on a project you imported, not the demo's).
- Import (Cmd-O, or Settings > Data): pick an export file from the Mac app (File > Export… there),
  then Merge. Replace All deletes every project first and asks again; `try.sh reset` brings the
  demo back.

With a second window for Lina (`online/scripts/try.sh open lina`): Maya's project order, an import
or a deleted project show in Lina's window within a second or two.

Not in the app yet: the `ob` command and MCP server with API tokens (M7).

## Settings

`OB_TRY_DIR` (data folder), `OB_TRY_PORT` (server, 8787), `OB_TRY_PG_PORT` (database, 55433),
`PGBIN` (folder of the Postgres programs), `OB_TRY_NO_APP=1` (server only), `OB_TRY_SKIP_BUILD=1`,
`OB_TRY_EMPTY=1` (no demo data: set the server up in the app with the setup token it prints).
