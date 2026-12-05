# M1 report: server core

Date: 2026-12-05. Branch `claude/project-thread-pnz3up`, folder `online/`.

## Result

M1 is done. The server covers auth, invites, roles, access, projects, lanes, labels, modules, work
items, history, pins, search, the event log with live updates, snapshots, the audit log and import
of Mac app export files. 144 tests pass on Linux against Postgres 16: 90 server integration tests,
28 shared-rule tests and 26 unit tests. `cargo fmt` and `clippy -D warnings` are clean, and the
server job is green on GitHub Actions.

The plan's M1 exit check holds: a guest invited to one project cannot reach another project by list,
get, by-reference, search, polled events, live events or the snapshot. Hidden things answer 404,
exactly like things that do not exist (`scenario.rs`, `owner_invites_guest_restricted_to_one_project`).

## Steps

| Step | What | Tests |
|---|---|---|
| 1.1 | Shared rules: models, keys, status, history folding, access, order keys, Arabic folding, search scoring, legacy file parsing, wire and reducer | 28 in `ob-shared` |
| 1.2 | Schema, setup, login with rate limit, sessions, password reset | `schema.rs` 8, `auth.rs` 6 |
| 1.3-1.4 | Members, invites, roles, access, projects, lanes, labels, modules, tasks, history, pins | `access.rs` 8 |
| 1.5 | The Mac core's store tests, ported | `store.rs` 37 |
| 1.6 | Event log and WebSocket | `events.rs` 9 |
| 1.7 | Snapshot, workspace settings, audit log, search checks | `snapshot.rs` 4 |
| 1.8 | Import of OpenBoard export files | `import.rs` 10 |
| 1.9 | SDK replica, `ob-server` binary, scenarios and limits | `scenario.rs` 4 |

## Decisions made while building (not in the plan's text)

- **Delivery.** Each live connection reads new events through one SQL filter of the person's access
  at delivery time, instead of one dispatcher per workspace keeping access in memory. A revoked
  project stops at once and a granted one starts with its next event. A guest receives `member.*`
  events only about people they can see.
- **Slow readers.** A frame waits for room in the connection's queue up to the send timeout (10 s).
  A healthy reader catching up on a long gap is never cut off; a stalled one is closed with code
  4008 and resumes from its cursor. A deactivated person's connections close with 4401.
- **Pruning.** Events older than 7 days are pruned by seq, hourly, so the kept log has no holes. A
  cursor before the pruned part, or past the head, gets `resync` (410 on the polling endpoint).
- **Import ids.** A file's ids become UUIDv5 names under the workspace id. Importing the same file
  again updates the same items; two workspaces never share an id.
- **Import modes.** `merge` (default) adds and overwrites by id and keeps the server's own items
  after the file's. `replace` deletes every project in the workspace first. Owner and admins only;
  audited; one `import.done` event makes clients reload. Cycles and cycle pins are counted and
  skipped. Pins in the file become the importer's. A file with two Backlog lanes in one project
  is refused.
- **Imported projects** are open to members unless the request says `visibility=private`.
- **Store test port.** The server has no export, so the ported export/import tests read the workspace
  back and compare it with the file. An unknown lane answers 422 (not 404), a deleted task's history
  404, and index-based moves are anchor-based.

## Not verified

- Nothing in M1 touches a screen; the desktop app has no screens yet (they wait on the Arabic gate).
- Load: the delivery query runs once per connection per commit. That is fine for team sizes; it has
  not been measured beyond the tests.
- The server has not run in Docker yet (M7).

## Arabic gate (M0), updated

Running the checks on the real macOS and Windows text systems in CI found two bugs in GPUI's own
platform backends, both now fixed by small vendored patches (`vendor/README.md`):

- Windows: DirectWrite runs were laid out left to right regardless of direction, so Arabic words
  were drawn with their letters reversed. Fixed in `gpui-pre-windows`.
- macOS: Core Text's vertical glyph offsets were used with the wrong sign, so harakat (fatha,
  damma, shadda, sukun) were drawn down inside their letters. The owner saw this on a Mac. Fixed in
  `gpui-pre-apple`, with a new check, D9, that runs on every platform.

That is two patches beyond the plan's rung 2 (wrappers, gpui-bidi, gpui-base). Both are a few lines
in GPUI's platform text code, not a fork of the kit's text stack, so this stays well short of
rung 3. The owner's look on a Mac and on a PC is still the final check.

## Open asks

- Confirm the three prototype defaults: guests don't see workspace pages; guests DM only people
  they can see; members can create public and private channels.
- The Arabic check on the Mac and on a PC (`docs/rtl-spike.md`, 12 steps).
