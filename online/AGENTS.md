# Working with OpenBoard Online work items

OpenBoard Online is a team's projects, work items, chat and pages, kept on the team's own server.
You can read and change work items with the `ob` command, or with its MCP server (`ob mcp`). Both
act as the person whose API token they use, with that person's access, and follow the same rules
as the app: every change shows in everyone's app at once and is kept in the work item's History
under that person's name.

## Signing in

The person makes an API token in the app: Account > API Tokens > New API Token…. A token can read
and change, or only read, and it expires when they chose. The app's token dialog shows where `ob`
is on this computer.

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

After `ob login`, add it to Claude Code with `claude mcp add openboard-online -- ob mcp` (with
`ob`'s full path if it isn't on the PATH). Tools: `list_projects`, `list_tasks`, `get_task`,
`search_tasks`, `create_task`, `update_task`, `archive_task`, `restore_task`. They take the same
fields as the command, in snake_case (`append_notes`, `add_labels`, `include_done`, `archived`,
`assignee`). There is no delete tool: archive instead, which can be undone in the app.

## Good habits

- Read before you write: `show` the item, or `tasks` the lane, so you don't duplicate work.
- Keep titles short and put detail in notes. Add what you did with `append_notes`.
- Move an item to `doing` when you start it and to `done` when it's finished.
- The work is the team's. Assign people only when asked. To get rid of a duplicate or dropped
  item, archive it; delete only when the person asks.

<!-- The built-in guide (`ob help`, the MCP server's instructions) ends above this line. -->

# Working on OpenBoard Online

OpenBoard Online is the team version of OpenBoard: a Rust + Postgres server (`ob-server`), a GPUI
desktop client (`openboard-online`) and an agent command (`ob`). It lives in `online/`, a Cargo
workspace of its own. The Mac app and `core/` are not changed by work here.

The plan and design reference are in `docs/design.md`. Read it before changing a rule.

## Layout

- `crates/ob-shared` types, rules, the access function, search scoring and wire types. No I/O, no clock.
- `crates/ob-server` axum + sqlx. `migrations/` are only appended, never edited.
- `crates/ob-sdk` the REST + WebSocket client used by the app, the command and the scenario tests.
- `crates/ob-app` the GPUI client. User text is shown only through `src/text/` (label, wrapped
  text, field, Markdown view, Markdown editor); `scripts/check-text-wrappers.sh` enforces it.
- `crates/ob-cli` the `ob` command and its MCP server, as the person whose API token they use:
  `src/agent.rs` the tools (names people see, through the server's API; each call reads the
  workspace as the person sees it now), `src/command.rs` command lines, `src/mcp.rs` MCP over
  stdio, `src/config.rs` the sign-in (`ob.json`), `src/cli.rs` runs them. The first part of this
  file (above its marker line) is the guide built into `ob` (`ob help`, the MCP instructions), so
  keep it in step with the tools. `tests/` run the tools and the binary against a real server.

## Build and check

```
eval "$(scripts/pg-dev.sh start)"        # Postgres 16, C.UTF-8, prints DATABASE_URL
cargo fmt --check
cargo clippy --locked --workspace --exclude ob-app --all-targets -- -D warnings
cargo test --locked --workspace --exclude ob-app
cargo test --locked -p ob-app            # needs scripts/gpui-deps.sh on Linux
```

To use the app by hand: `scripts/try.sh` starts a database and server of its own with the
prototype's demo workspace and opens the app (`docs/try.md`). The demo is made through the API by
`crates/ob-sdk/src/demo.rs`; add each milestone's data there (chat in M4, docs in M5).

Every server test gets a database of its own, cloned from a migrated template (`ob_server::testing`),
and leaves it behind; `scripts/pg-dev.sh clean` drops them.

## Rules

- A test first for every rule. `cargo fmt` and no clippy warnings.
- Migrations are only appended.
- The server decides; every change writes its event in the same transaction.
- Access is one rule: `ob_shared::access` and its SQL twin `ob_project_level`; a test checks they
  agree on every combination. Hidden things answer 404.
- Every action has a menu item, a shortcut and a command. One thing open over the window at a time.
