# Trying OpenBoard Online

On 2026-12-08 the desktop app was dropped for a web version (`docs/web-plan.md`).
`scripts/try.sh` builds the server and the web app, starts them with the demo workspace and opens
the web app in your browser. It installs nothing: data and logs stay in
`~/.openboard-online-try`, the web app's packages in `online/web/node_modules`, and everything
listens on 127.0.0.1 only.

What the web app does so far (W0): sign in, stay signed in across reloads and tabs, show who you
are and whether the live connection is up, and sign out. The board, chat and pages come in the
next milestones (W1 to W6 in `docs/web-plan.md`). `ob` and its MCP server work with the whole
demo workspace already.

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

## The server in Docker

As a team would run it (needs Docker Desktop), beside the demo:

```sh
cd online/deploy && cp .env.example .env
# in .env: OB_DB_PASSWORD=<letters and digits>, OB_PUBLISH=127.0.0.1:8788
docker compose up -d --build                     # the first build takes several minutes
docker compose logs server | grep "setup token"
```

The image holds the web app: `http://127.0.0.1:8788` opens it. The setup token sets up the
workspace (First-time setup in the web app comes in W1; until then through the API, as in
[self-hosting.md](self-hosting.md)). That guide has the rest: HTTPS, invites, backups, updates.
`docker compose down -v` removes it all again.

## Settings

`OB_TRY_DIR` (data folder), `OB_TRY_PORT` (server, 8787), `OB_TRY_PG_PORT` (database, 55433),
`PGBIN` (folder of the Postgres programs), `OB_TRY_SKIP_BUILD=1`, `OB_TRY_EMPTY=1` (no demo
data: set the server up yourself with the setup token it prints), `OB_TRY_NO_BROWSER=1`.

To work on the web app with instant reloads: with `try.sh` running, `cd online/web && npm run dev`
and open `http://localhost:5173`; Vite sends `/api` and the live connection on to the server.
