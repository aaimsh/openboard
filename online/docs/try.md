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

Not in the app yet: members, invites and project access screens (M3), chat (M4), docs (M5), the
Mac app extras such as the list view and themes (M6), and the `ob` command (M7).

## Settings

`OB_TRY_DIR` (data folder), `OB_TRY_PORT` (server, 8787), `OB_TRY_PG_PORT` (database, 55433),
`PGBIN` (folder of the Postgres programs), `OB_TRY_NO_APP=1` (server only), `OB_TRY_SKIP_BUILD=1`,
`OB_TRY_EMPTY=1` (no demo data: set the server up in the app with the setup token it prints).
