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
- `crates/ob-cli` the `ob` command and MCP server.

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
