# M7 report: agents and shipping

Date: 2026-12-06. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

M7 is done on Linux, except that the Mac and Windows packages have never been built: GitHub
Actions has been turned off for the repository since the M6 report, and those packages can only
be built on those systems. Everything else in the plan ("M7 steps" in `docs/design.md`) works and
was checked here:

- **API tokens.** Account > API Tokens > New API Token… (Cmd-Option-T) makes one: a name, Read
  and change or Read only, and an expiry (30 days, 90 by default, a year, or never). The token
  shows once, with the two lines that put it to use and where this app's `ob` is. The list says
  when each was made, last used and expires; Revoke ends one at once. The audit log records
  both. A token acts as its person, with their access, in its own workspace only. A read-only
  token only reads, and no token manages people, invites, access, passwords or other tokens.
- **`ob`**, the Mac app's command for agents and scripts, against the server: `projects`,
  `tasks`, `show`, `search`, `add`, `edit`, `move`, `done`, `archive`, `restore`, `delete --yes`,
  JSON out, errors in plain words on stderr. It signs in with `ob login SERVER` (the token is
  asked for and not shown), `ob whoami` and `ob logout`, and adds assignees. Names are what
  people see: `WEB-12`, lane names, labels and modules, people by name or email; an unknown name
  is refused with the list of real ones, and nothing changes.
- **The MCP server**, `ob mcp`: the Mac app's eight tools (no delete), with the guide as its
  instructions. In Claude Code: `claude mcp add openboard-online -- <path>/ob mcp`. Every change
  an agent makes is its person's, live in every app and in the work item's History.
- **Quit, Sign Out and closing the window save first.** The app waits, showing "Saving…", until
  the last changes reach the server (at most 10 seconds), and asks "Quit anyway?" when they
  can't (offline, refused, no answer). This ends M6's limit, where the last 0.7 seconds of typing
  in a page could be lost.
- **The server in Docker** (`online/deploy/`): Postgres 16, the server, nightly backups
  (`pg_dump`, kept 14 days) with `backup.sh` and `restore.sh`, and HTTPS through Caddy if you want
  it. A new server prints its setup token in its log; the image runs without privileges and has
  a health check. `docs/self-hosting.md` is the guide for a team setting it up.
- **Packages and the release workflow, written but not run**: the app icon (the prototype's "O"
  on its violet to pink square, on Apple's grid for macOS 26), a Mac DMG (Apple silicon and Intel
  in one, macOS 12 or newer, `ob` inside, signed ad hoc), a Windows installer for one person (no
  administrator, `ob` on the PATH) and zips, `ob` alone for Mac, Windows and Linux, and the
  server image for amd64 and arm64. A tag `online-v<version>` would build, check and publish them
  all in a GitHub release; `packaging/README.md` says how to build each by hand.

Tests: 373 pass in CI's `server` job (335 at M6) and 222 in the app (199 at M6), plus 48
screenshot tests run with `--ignored` (43 at M6) and the 2 end-to-end tests against a real
server (1 at M6). `scripts/compose-check.sh` (the new CI job `compose`) passes here end to end.
`cargo fmt`, `clippy -D warnings` and the text-wrapper check are clean. None of this has run on
GitHub since M6 (see "Not verified" below).

It was checked three ways:

- **Rules first.** Each rule in the plan has a test that failed before its code: tokens and what
  they may do (`ob-server/tests/tokens.rs`, `tests/auth.rs`); the server program itself, run as a
  process (`tests/process.rs`: the setup token in a plain-text log, the health check, a clean stop
  on SIGTERM); `ob` (the Mac app's command-line and MCP tests, ported as the spec; the Mac app's
  tool tests run against a real server in `ob-cli/tests/agent.rs`, plus tokens, guests and
  assignees; `ob-cli/tests/command.rs` runs the binary: login, errors, MCP over stdio); the app
  (Account and page screens, the quit and sign-out rules in `state::ui`); and end to end
  (`ob-app/tests/guest_flow.rs`: a token made in the app works as its person until revoked, and
  Quit and the close button save a page first).
- **Docker, end to end** (`scripts/compose-check.sh`, with the image built from source): the
  server prints a setup token and runs without privileges; setup through the API; an API token
  used with the `ob` inside the image; a backup; the database wiped and the backup restored, with
  the work back; HTTPS through Caddy; a bad backup time refused; a clean stop.
- **By hand**, with the real app on one Linux desktop, against `try.sh`'s server and demo
  workspace, as Maya (`docs/m7/run-*.png`):
  1. New API Token…: the dialog offers the name, Read and change or Read only, and the expiry
     (`run-1`). The next dialog showed the token once, the `ob login` and `claude mcp add` lines
     with this build's `ob`, and where it is (`run-2`; the token is hidden in the screenshot).
  2. `ob login http://127.0.0.1:8787` at a real terminal prompt asked for the token without
     showing it, checked it and answered Maya Chen, owner of Acme Studio, token "Hand run agent"
     until Mar 6.
  3. An agent through `ob mcp` (a small MCP client speaking the protocol over stdio, as Claude
     Code does) listed the projects and Maya's work, then added OB-23 "Check the packages on a
     Mac and a PC", which appeared at the bottom of To Do at once (`run-3`). Moving it to In
     Progress, assigning Lina and adding a line to its notes showed live as well (`run-4`), and
     its History shows the new lane and assignee "by Maya Chen" (`run-5`). Assigning Rami (a
     guest, not in OB) and a label "Nope" were refused, each naming who or what would work, and
     nothing changed. Archiving took it off the board; Restore in the app's Archive tab brought
     it back.
  4. A Read only token (`run-6`): `ob` listed and showed work, and every change was refused with
     "This token can only read."
  5. Revoke (`run-7`): "API token revoked. Anything using it stops working now." The next `ob`
     command and the next MCP call both said "This API token no longer works: it was revoked or
     has expired. Make a new one in OpenBoard Online (Account > API Tokens) and run `ob login`
     with it."

## What the tests and trying it found

- **The server's log was full of color codes under Docker** (`docker compose logs` showed raw
  escape sequences). It is plain text now unless it goes to a terminal, and `NO_COLOR` is still
  followed. Test first in `tests/process.rs`; `compose-check.sh` checks it too.
- **The app and `ob` each had their own copy of where the app's files live and of the
  server-address rule**, so an empty `OB_APP_DIR` or a relative `XDG_CONFIG_HOME` could send them
  to different folders. Both use one rule now (`ob-client/src/place.rs`).
- **The system gives an app 0.2 seconds to quit**, too short to wait for a save. So the app's own
  Quit (Cmd-Q, the menu, Sign Out, the close button) does the waiting before it quits. A quit
  from the Dock or a shutdown still can't wait (below).
- **The first icon had a shadow and plain rounded corners.** The Mac app learned that macOS 26
  puts such icons in a gray box, so the macOS icon now sits on Apple's grid (824 in 1024) with
  Apple's continuous corners and no shadow, as the Mac app's does.

The hand run found no new bugs. It did show that Account's Last used column is only as fresh as
when Account was opened: right after `ob` used a token it still said "never", and "just now"
once Account was opened again.

## What was built

| Part | Where | Tests |
|---|---|---|
| API tokens: making, listing, revoking, read only, what tokens may not do, audit | `ob-shared/src/rules/tokens.rs`; `ob-server/src/service/tokens.rs` and the session check | `ob-server/tests/tokens.rs`, `tests/auth.rs` |
| The server program: setup token in the log, `ob-server check`, SIGTERM, plain log | `ob-server/src/main.rs`, `health.rs` | `ob-server/tests/process.rs` |
| `ob` and its MCP server; the sign-in file | `crates/ob-cli`; `ob-client/src/place.rs` | unit tests; `ob-cli/tests/agent.rs`, `tests/command.rs` |
| API Tokens on Account, the token dialog; Quit, Sign Out and closing save first | `ob-app`: `views/tokens.rs`, `views/leaving.rs`, `state/ui.rs`, `app.rs` | `tests/people_screens.rs`, `tests/docs_screens.rs`, unit tests, `tests/guest_flow.rs` |
| The guide for agents (`ob help`, the MCP instructions) | `online/AGENTS.md`, above its marker line | `ob-cli` unit tests |
| Docker Compose, backups, restore, HTTPS | `deploy/` | `scripts/compose-check.sh` (CI job `compose`) |
| The app icon; Mac and Windows packages | `packaging/` (`make-icons.py`, `macos/`, `windows/`), `ob-app/build.rs` | `packaging/macos/check.sh`, `packaging/windows/check.ps1` (not run yet) |
| Release workflow | `.github/workflows/online-release.yml` | actionlint and shellcheck here (not run yet) |
| Guides | `docs/self-hosting.md`, `docs/try.md` "What to try (M7)", `packaging/README.md` | |
| Screenshots | `docs/m7/run-*` (7, by hand), `docs/m7/m7-*-linux` (5) | `tests/screen_shots.rs` (the `m7-*` ones) |

New menu item and shortcut: New API Token… (Cmd-Option-T, also in Cmd-K). Quit, Sign Out and
the close button keep their places and now wait for the save.

## Defaults

New tokens can read and change and expire in 90 days. Backups run at 03:00 UTC and are kept 14
days. Without the `https` profile the server answers plain HTTP on port 8787. All of these are in
`.env` or the token dialog.

## Where it differs from the Mac app and the prototype

The prototype has no API tokens or command; these follow the plan and the Mac app's `openboard`
command (`core/src/agent.rs`), with these differences:

- **It is called `ob` and signs in** (`login`, `logout`, `whoami`), since it talks to a server.
- **It knows about people.** `--assignee` and `--no-assignee` on `add`, `edit` and `tasks`, the
  assignee in the JSON, who made each change in `show`'s history, and in `projects` each
  project's access and who can be assigned there.
- **People are named by full name, email or `me`.** A first name alone ("lina") is refused with
  the list of people who can be assigned.
- **Names match exactly first, then ignoring case and accents**; `--archived` keeps the other
  filters; the MCP server calls itself `openboard-online`.
- **Tokens belong to one workspace.** Someone in two workspaces makes one in each.
- **Closing the window quits the app**, as the Mac app does.

## Not verified, and known limits

- **GitHub Actions is off**, so nothing from M7 has run on GitHub's machines: the Online checks
  (they pass here on Linux), the Mac jobs (app screens, `try.sh` on a Mac), the new `compose` job
  (passes here) and the release workflow. You can turn it back on in the repository's Actions
  settings; I would then run the release workflow by hand (no tag, no release) and fix what it
  finds.
- **The Mac DMG and the Windows installer have never been built.** Checked here: actionlint and
  shellcheck over the workflow and scripts, the image checks against a locally built image,
  `ob`'s Linux release build (6.3 MB) and its archive, and the icons. The PowerShell scripts
  couldn't even be parsed here (no PowerShell in this environment).
- **M7 on a Mac**: the token dialog and the saving on Quit haven't run on macOS. `docs/try.md`
  has a "What to try (M7)" list, including building the DMG on your Mac with
  `packaging/macos/package.sh`.
- **Claude Code itself** wasn't connected; the hand run's agent was a small MCP client, and
  `tests/command.rs` runs `ob mcp` over stdio. The `claude mcp add` line is Claude Code's
  documented form.
- **Real HTTPS**: Caddy was checked with its own certificate for `localhost`. A real domain with
  Let's Encrypt, and the app's live connection through Caddy, weren't tried.
- **Docker Desktop on a Mac or PC**: checked with Docker Engine on Linux only.
- **Quitting from the Dock, or the computer shutting down**: the app sends what is typed at once
  but can't wait for the answer (the system allows 0.2 seconds).
- **On Linux with GNOME, Ctrl+Alt+T opens a terminal**, so New API Token… may need the menu or
  Ctrl+K there.
- **In Windows PowerShell, a quoted path needs `&` in front** to run; the token dialog says so
  when `ob`'s path has spaces.
- **Account's Last used** is as fresh as when Account was opened.
- **Unsigned packages**: a downloaded DMG needs Open Anyway in System Settings > Privacy &
  Security the first time, and the Windows installer may need SmartScreen's More info > Run
  anyway. Signing needs an Apple Developer ID and a Windows code-signing certificate.
- **macOS 12 to 15**: the app is built for macOS 12 and newer (the check reads it from both
  architectures), but only GitHub's current macOS would run it.
- **The server image is private on GitHub after the first release** until you make the package
  public (`packaging/README.md` says where). `ob` for Linux needs glibc 2.35 or newer (Ubuntu
  22.04, Debian 12).

## Next, and still waiting on you

M7 is the plan's last milestone. What is left:

- **GitHub Actions**: turn it back on (the question in the thread), and I'll run the release
  workflow without a tag and fix what the Mac and Windows runs find. A real release is a tag
  `online-v0.1.0`; I won't push one until you say so.
- **Your Mac**: the M7 list in `docs/try.md`, and the DMG if you'd like to see the app as people
  will get it.
- The three prototype defaults and the differences in this and the M3 to M6 reports stay as they
  are unless you say otherwise. When you want this on the main branch, I can open a pull request.
