# OpenBoard Online: design reference

The approved plan for OpenBoard Online, a team version of OpenBoard with members, project access,
Docs and Chat, on a Rust + Postgres server and a web client. The clickable prototype that fixed the
screens, wording and behaviour is the reference for anything this file leaves open.

On 2026-12-08 the person dropped the desktop client (GPUI, built in M2 to M7) for a web version,
with performance first and the stack chosen on merit: `docs/web-plan.md` has the stack, what
carries over and the web milestones (W0 to W6). Below, what describes the desktop client is the
record of M2 to M7; the web client keeps the same screens and rules.

## Decisions

| Topic | Decision |
|---|---|
| Where | Folder `online/`, its own Cargo workspace. The Mac app and `core/` stay untouched |
| Audience | One team, self-hosted with Docker Compose. First account is the owner; others join by invite link; no email service. Data is modelled per workspace |
| Docs | Markdown pages that autosave; one editor at a time; others see changes live and who is editing. Real-time co-editing later, on the same data model |
| Arabic | Essential. The browser shapes Arabic and sets each paragraph's direction (until 2026-12-08: GPUI, proved by the Arabic gate in M0) |
| Platforms | A web app for current Chrome, Edge, Firefox and Safari, sent by the server (Docker, Linux). `ob` for macOS, Windows and Linux (until 2026-12-08: macOS and Windows desktop apps) |
| Client | Web, performance first, stack chosen on merit (2026-12-08; `docs/web-plan.md`) |
| Order | Foundation, then members and access, Chat, Docs, then the Mac app's extras, then agents and shipping |

Defaults:

- **Roles:** owner, admin, member, guest. A guest sees only the projects they were added to ("restrict
  a member to a project"). Projects are open (all members) or private (chosen people). Per-project
  role: manager, editor or viewer.
- **Assignee:** one per task.
- **Sign-in:** email and password. An admin creates a one-time reset link for someone who forgot theirs.
- **Font:** IBM Plex Sans Arabic, sent with the web app (it covers Latin too).
- **Interface:** English, left to right. Text direction is per paragraph, from its first strong letter.
- **Names:** product "OpenBoard Online"; binaries `ob-server` and `ob` (the desktop app's
  `openboard-online` went with it).
- **Not included:** task comments, threads, reactions, attachments, notifications, real-time
  co-editing, an Arabic interface, Linux packaging, cycles.

Defaults set by the prototype review (to confirm):

- Guests don't see workspace-level doc pages (only pages of projects they can view).
- Guests can start a DM only with people they can see.
- Members can create public and private channels.
- @mentions cover people, work items and doc pages, in chat, task notes and docs. Suggestions are
  filtered by access; a mention of something the reader cannot see shows as "Hidden work item" or
  "Hidden page". Each task and page has a "Mentioned in" list, filtered by access. Only person
  mentions count toward the @ badge.

## Design rules

Each one gets tests before the code that depends on it.

1. **The server decides.** Online only. The client keeps a copy of what the user may see and shows
   changes at once, but a change is real when the server accepts it. While disconnected the app is
   read-only with a banner.
2. **Events are an ordered log.** Every change writes its event in the same transaction, with a
   per-workspace sequence number. A reconnecting client replays what it missed or reloads.
3. **One access rule.** A pure function in `ob-shared` and its SQL twin, tested to agree on every
   combination. Lists, search and event delivery all filter in SQL. Hidden things answer 404.
4. **Moves touch one row.** Order is a fractional key (`text COLLATE "C"`), set by the server from
   "before this / after that".
5. **Creates carry their id.** The client makes the UUID, so a retry returns the same row.
6. **All user text goes through five wrappers** in `ob-app/src/text/` (label, wrapped text, field,
   Markdown view, Markdown editor). No screen passes user text to a kit component directly, and a CI
   check enforces it. (Desktop client; the web client's rule is in `docs/web-plan.md`.)

## Schema (migrations in order)

Ids `uuid`; times `timestamptz`; enums `text` with CHECK; order keys `text COLLATE "C"`; `*_norm`
columns hold the folded search text, written by the server.

- **0001** `pg_trgm`. The database must have a UTF-8 ctype, or trigrams drop Arabic letters; the
  server checks this at boot.
- **0002 identity:** `app_user` (email_norm unique, name, password_hash, color); `workspace` (name,
  slug, `event_seq`, settings); `workspace_member` (role owner|admin|member|guest, deactivated_at;
  one owner per workspace; the owner cannot be deactivated).
- **0003 auth:** `auth_token` (kind session|api, 32-byte SHA-256 hash only, label, scope read|write,
  expires_at, revoked_at); `password_reset` (hashed, 24 h, single use); `invite` (hashed token, role,
  expiry, max_uses); `audit_log` (append-only; a trigger rejects update and delete).
- **0004 events:** `event` (workspace_id, seq, at, actor_id, scope all|staff|admins|project|channel|user,
  scope_id, kind, data jsonb). PK (workspace_id, seq). Pruned after 7 days.
- **0005 projects:** `project` (key `^[A-Z][A-Z0-9]{0,4}$`, unique per workspace; notes, icon, color,
  theme jsonb, visibility open|private, position, next_number, archived_at); `project_member` (role
  manager|editor|viewer); `invite_project`; `lane` (status backlog|todo|doing|done, position; at most
  one backlog per project); `label`; `module`.
- **0006 tasks:** `task` (project_id, lane_id, number unique per project, title, notes, notes_version,
  kind, priority, due_date date, position, module_id, assignee_id, created_by, completed_at,
  archived_at; no status column); `task_label`; `task_change` (actor_id, field, old_value, new_value);
  `pin` (per user; a task or a module).
- **0007** SQL functions `ob_visible_projects(ws, user)` and `ob_visible_people(ws, user)`.
- **0008** event pruning (`events_pruned_seq`).
- **0009 chat (M4):** `channel` (kind public|private|project|dm, name, topic, project_id, dm_key,
  message_seq; a trigger keeps one channel per project, named after its key); `channel_member`
  (grants access; private and dm only); `channel_read` (last_read_seq; never grants access);
  `message` (seq per channel, body, body_norm, edited_at, deleted_at); `message_mention`;
  `ob_channel_visible` (twin of `ob_shared::access::channel_visible`), `ob_visible_channels`;
  `ob_visible_people` also counts the people in a guest's private channels and DMs.
- **0010** `event_message` index: an edit or deletion rewrites its message's earlier events, so
  the old text doesn't stay in the log clients catch up from.
- **0011 docs (M5):** `doc` (workspace_id, project_id nullable, parent_id, title, content,
  content_version, position, archived_at, editing_user_id, editing_until); `doc_revision`.

Enforced in SQL: tenant consistency through composite foreign keys; one owner; key format and
uniqueness; task numbers unique per project; a task's lane, module and labels belong to its project;
at most one backlog; a lane with tasks cannot be deleted; one project channel per project; one DM per
pair; audit rows immutable.

Enforced in code, each with a test: a backlog exists and stays first; completion time; task numbers
never reused; history folding; access (Rust and SQL agree); a guest invite names a project; a guest
cannot be a manager; the doc tree has no cycles; lock order (project, lanes, then the event counter
last, with nothing after it but COMMIT).

## Access

| Workspace role | Project role | Open project | Private project |
|---|---|---|---|
| owner, admin | any or none | manage | manage |
| member | manager / editor / viewer | manage / edit / view | manage / edit / view |
| member | none | edit | none |
| guest | editor / viewer | edit / view | edit / view |
| guest | none | none | none |
| deactivated | any | none | none |

- **view:** read the project, post in its channel, pin for self. **edit:** tasks, lanes, labels,
  modules, project docs; can be assigned. **manage:** settings, visibility, members, delete.
- An archived project caps edit at view.
- Invite, revoke, reset links, audit, import: owner and admin. Create a project or channel: not guests.
- Channels: public for owner, admin and member; project channels follow project view; private and DM
  by membership rows only.
- A guest sees only the owner, admins, and people who share a visible project, channel or DM.
- Restricting someone: invite as guest with chosen projects and a role for each; accepting creates
  the account, the membership and the project rows in one transaction. Removing a project row
  unassigns their open tasks there, removes their pins, and sends them an access event.
- Deactivating: tokens revoked, sockets closed, open tasks unassigned; their history and messages
  stay, shown as deactivated.

## API (`/api/v1`, bearer token; errors `{"error":{"code","message","field?"}}`)

| Area | Endpoints |
|---|---|
| Meta | `GET /meta`, `POST /setup` (needs the setup token, runs once), `/healthz`, `/readyz`, `GET /join` |
| Auth | `POST /auth/login`, `/auth/logout`; `GET/PATCH /me`; `POST /me/password`; `GET/DELETE /me/sessions…`; `GET /invites/{token}`, `POST /invites/{token}/accept`; `GET/POST /password-resets/{token}` |
| Workspace | `GET/PATCH /workspaces/{ws}`; `…/snapshot`; `…/events?after=`; `…/ws`; `…/search?q=`; `…/audit`; `POST …/import` |
| Members, invites | `GET …/members`; `PATCH …/members/{user}`; `POST …/members/{user}/deactivate`, `/reactivate`, `/password-reset`; `POST …/transfer-ownership`; `GET/POST …/invites`; `DELETE …/invites/{id}` |
| Projects | `GET/POST …/projects`; `…/projects/suggest-key`; `GET/PATCH/DELETE /projects/{id}`; `POST /projects/{id}/move`, `/archive`, `/unarchive`; `/projects/{id}/snapshot`; `/projects/{id}/members…` |
| Lanes, labels, modules | `POST /projects/{id}/lanes`; `PATCH /lanes/{id}`; `POST /lanes/{id}/move`; `DELETE /lanes/{id}?move_to=`; same shape for labels and modules |
| Tasks, pins | `POST /projects/{id}/tasks`; `GET/PATCH/DELETE /tasks/{id}`; `POST /tasks/{id}/move`, `/status`, `/archive`, `/restore`; `GET /tasks/{id}/history`; `…/tasks/by-ref/{KEY-N}`; `POST …/pins`, `DELETE /pins/{id}` |
| Chat (M4) | `GET/POST …/channels`, `POST …/dms`; `GET/PATCH /channels/{id}`; `POST /channels/{id}/read`; `GET /channels/{id}/members`, `PUT/DELETE /channels/{id}/members/{user}`; `GET/POST /channels/{id}/messages?before=&limit=`; `PATCH/DELETE /messages/{id}` |
| Docs (M5) | `POST …/docs`; `GET/PATCH/DELETE /docs/{id}`; `PUT /docs/{id}/content` (`base_version`); `/move`, `/archive`; `/revisions`, `/revisions/{rev}/restore` |
| Tokens (M7) | `GET/POST …/api-tokens`; `DELETE …/api-tokens/{id}` |

Limits: login 5 failures per 15 min per email; body 2 MB (import 20 MB); 30 s timeout; password
hashing off the async threads. The server speaks HTTP; Compose offers Caddy for HTTPS.

## Events and WebSocket

- Each mutating transaction ends by raising `workspace.event_seq` and inserting its `event` rows, so
  `seq` is gapless and in commit order. A commit wakes the workspace's connections; each reads the
  new events through one SQL filter of the person's access at that moment (`realtime/deliver.rs`).
- The snapshot is read in one repeatable-read transaction and returns `event_seq`: snapshot plus
  later events equals current state.
- Connect: `GET /api/v1/workspaces/{ws}/ws`. The server sends `hello {conn_id, head_seq}`; the client
  sends `resume {after_seq}`; the server replays, or sends `resync` when the cursor is too old.
- Envelope: `{"t":"ev","seq":…,"at":…,"actor":…,"scope":…,"scope_id":…,"kind":"task.updated","data":{…}}`.
  Unknown kinds are ignored.
- Delivery is filtered by the person's access when it is delivered, so a revoked project stops at
  once and a granted one starts with its next event; a guest gets `member.*` only for people they
  can see. Events older than 7 days are pruned by seq; an older cursor gets `resync`. Access changes arrive as `access.project_granted` / `revoked`.
- Presence, typing and doc frames carry no seq and are never replayed.
- Ping every 25 s; a slow consumer is closed and resumes. Client backoff 0.5 s to 30 s.
- Doc lease: `doc.edit.begin` → `granted` or `denied`; taken when typing starts; 30 s, renewed by
  typing; released on end, expiry or disconnect. The save is guarded by `base_version` and the lease;
  a conflict returns the current text and nothing typed is dropped.

## Client

The client's state lives in `crates/ob-client` (no GUI), so its rules are tested without a window
and the server's end-to-end tests drive two real clients (`ob-server/tests/client.rs`):

- `store.rs`: the replica plus the person's pending changes. A change shows at once; the server's
  answer carries `x-ob-seq` (the seq of the event it wrote), and the change stays shown until the
  replica reaches that seq. A change whose event never arrives is dropped after 15 s. A refusal
  takes the change back and says why; a stale notes save keeps both texts.
- `ops.rs` (every change and its request), `query.rs` (board, Home, archive, search, filters),
  `session.rs` (snapshot, WebSocket, resume, backoff 1–30 s, 4401 or 401 signs out, changes sent in
  order). `fixtures` (feature `fixtures`) is the small workspace the tests share.

`crates/ob-app/src/` drew it, until the desktop client was removed on 2026-12-08:

- `app.rs` the window's root: sign-in screens until a session exists, then the shell. A saved token
  is tried first; offline, the shell opens and keeps trying.
- `state/`: `ui.rs` (store, view, overlay, filters, toasts), `nav.rs`, `overlay.rs` (one overlay
  open at a time), `prefs.rs` (server, email, token in a `0600` file; keychain later).
- `net/`: Tokio runtime in a GPUI global; `live.rs` feeds the session into the window.
- `text/`: `bidi.rs`, `label.rs`, `field.rs`, `markdown_view.rs`, `markdown_editor.rs`.
- `views/`: `auth`, `shell` (banner, toasts, overlay), `sidebar`, `content` (Home, Assigned,
  Pinned), `project` (board, filters, archive, labels and modules), `task_sheet`, `new_task`,
  `new_project`, `palette`, `actions` (one table: name, shortcut, menu, command bar), `style`.
- Board drag: `on_drag` on the card, `on_drag_move` on each card to pick "before or after me",
  `on_drop` on the lane; the server gets anchors, not indexes.
- Shortcuts use the `secondary` modifier (Cmd on macOS, Ctrl on Windows). One action per command,
  shared by menu, shortcut, command bar and button.
- Overlay views get the `Ui` entity directly: they are built while the shell draws, when the shell
  itself can't be read.

## Milestones

| | Milestone | Done when |
|---|---|---|
| M0 | Scaffold and spikes | Workspace, Postgres harness and CI green; Arabic gate decided; report written |
| M1 | Server core | Auth, invites, roles, access, projects to tasks, history, events, search, import; a two-user scenario test shows a guest cannot reach a hidden project by list, get, search or events |
| M2 | Core desktop client | Sign in or join; sidebar; Kanban board with drag; task detail; new task; labels and modules; filters; search and the Cmd-K bar; Home; archive. Two apps stay in sync; Arabic title and notes pass on screen |
| M3 | Members and access | Members, invites, roles, deactivation, reset links, project members and visibility, assignees, "assigned to me". The guest flow works end to end through the UI |
| M4 | Chat | Public, private and project channels, DMs, Markdown, edit and delete, unread and mentions, presence, search. A guest cannot see or find other channels |
| M5 | Docs | Page tree, viewer, editor with autosave, one-editor lease, live view, revisions. A second client sees typing within 2 s; a forced conflict keeps both texts |
| M6 | Mac app extras | List view, Overview stats, pins, project themes, icon picker, display options, manage projects, settings, import from the UI |
| M7 | Agents and shipping | `ob` command and MCP with API tokens; Docker Compose with backup; macOS and Windows packages; release workflow on `online-v*` tags |

M2 to M7 were built with the desktop client. From 2026-12-08 the web milestones W0 to W6 in
`docs/web-plan.md` rebuild their screens on the web; the server parts stand as they are.

### M1 steps (from the approved plan)

| Step | What | Tests (by name) |
|---|---|---|
| 1.1 | Shared rules in `ob-shared` | the 5 `model.rs` tests; history fold (extends, other actor, typed back); `project_level_matches_the_matrix`; position properties; `folds_tashkeel_tatweel_alef_yaa_taa_marbuta_and_digits`; the 2 search scoring tests; legacy file validation; `unknown_event_kinds_deserialize_to_unknown` |
| 1.2 | Migrations 0002–0007 and `repo/` | `only_one_owner_per_workspace`, `owner_cannot_be_deactivated`, `second_backlog_lane_is_rejected`, `task_cannot_reference_a_lane_of_another_project`, `label_of_another_project_cannot_be_attached`, `module_delete_clears_task_module_only`, `audit_rows_cannot_be_updated_or_deleted` |
| 1.3 | Setup, login, sessions, password change, reset links | `setup_requires_the_setup_token_and_runs_once`, `login_only_stores_a_token_hash`, `wrong_password_is_rate_limited`, `password_change_revokes_other_sessions`, `admin_reset_link_works_once` |
| 1.4 | Members, invites, access | `accepting_an_invite_creates_member_and_project_rows_atomically`, `guest_invite_needs_a_project`, `sql_and_rust_access_agree_on_every_combination`, `guest_gets_404_for_hidden_projects`, `viewer_gets_403_on_writes`, `deactivating_revokes_tokens_and_unassigns_open_tasks`, `admins_cannot_touch_the_owner` |
| 1.5 | Projects, lanes, labels, modules, tasks, pins, history | 32 ported `store.rs` tests under their old names; `concurrent_creates_get_distinct_numbers`, `concurrent_moves_keep_a_total_order`, `create_with_same_client_id_is_idempotent`, `history_folds_per_actor`, `notes_save_with_stale_version_conflicts` |
| 1.6 | Event log and WebSocket | `rolled_back_mutations_leave_no_events`, `seq_is_gapless_and_in_commit_order_under_concurrency`, `resume_replays_missed_events`, `resume_from_pruned_seq_demands_resync`, `guest_never_receives_hidden_project_events`, `granting_access_emits_access_event_first`, `revoking_access_stops_delivery`, `slow_consumer_is_disconnected` |
| 1.7 | Snapshot and search | `snapshot_plus_later_events_equals_later_snapshot`, `arabic_search_ignores_tashkeel_and_alef_forms`, `search_never_returns_hidden_projects` |
| 1.8 | Import of OpenBoard export files | the 8 `transfer.rs` tests (with `samples/sample-data.json`); `import_skips_cycles_and_reports_it` |
| 1.9 | `ob-sdk` and hardening | `owner_invites_guest_restricted_to_one_project`, `two_clients_converge_after_disconnect`, `oversized_bodies_are_rejected`, `client_too_old_gets_426` |

Reuse from `core/src/`: `model.rs` (enums, `suggested_key`, `normalized_key`, `required_text`,
`validate_date`, `normalized_theme_colors`, `TaskItem::with_status`), `db.rs` `unique_key`,
`store.rs` (lanes, `record_text` 60 s fold, `record_edits`; one service function per public method),
`search.rs` (same score table, Arabic folding first), `transfer.rs` (`ExportFile`, `validate`,
`place_task`; import is a plan run in one transaction). 50 of the 55 core tests are ported as the
specification (not: the two SQLite file tests, the cycles test, the two `previous.rs` tests).

### M5 steps (docs)

Rules, each with a test before the code that needs it:

- **Who sees and edits a page.** A workspace page: the owner, admins and members edit; guests
  don't see it. A project page: the person's level on the project (view reads, edit and manage
  edit; an archived project is read-only). An archived page is read-only until it is restored.
  `ob_shared::access::doc_level` and its SQL twin `ob_doc_level`; a test checks they agree on every
  combination. Hidden pages answer 404. Creating a workspace page: not guests.
- **The tree.** A page's parent is in the same place (the workspace, or the same project) and never
  below the page itself; moves are serialised per workspace. A page is deleted for good (API only)
  when it is archived and has no pages under it.
- **Events.** `doc.created`, `doc.updated` (title, parent, position, archived), `doc.content`
  (text and version), `doc.deleted`. Workspace pages go to `staff`, project pages to `project`.
- **One editor at a time.** The lease is the page row's `editing_user_id` and `editing_until`:
  30 s, per person. Live frames (no seq): the client sends `doc.edit {doc_id, editing}` and
  `doc.frame {doc_id, content}` (the whole text, at most every 250 ms); the server answers
  `doc.lease {doc_id, user_id, until}` to everyone who can see the page when the holder changes,
  and passes frames from the holder on as `doc.frame {doc_id, user_id, content, until}`. A frame
  renews the lease, or takes it when it is free. The lease ends on `editing: false`, after 30 s
  without frames, when the holding connection closes, or when the holder loses access.
- **Saving.** `PUT /docs/{id}/content {base_version, content}`: refused with 409 `editing` while
  someone else holds the lease, and with 409 `conflict` and the current text and version when
  `base_version` is not the page's version; nothing is changed then, and the app keeps both texts.
  The text is at most 256 KiB.
- **Revisions.** "Created" when the page is made. Saves by one person within 5 minutes of their
  last one fold into one revision, which holds the text after the save. Restoring a revision saves
  its text as a new version, with its own revision, so the current text stays in the history.
- **Mentions.** `@[Title](doc:id)`; a page someone can't see shows as "Hidden page". Each page has
  a "Mentioned in" list: messages (`GET /docs/{id}/mentions`), work item notes and pages the reader
  can see.

| Step | What | Tests |
|---|---|---|
| 5.1 | Shared: `doc_level`, records, events, live frames, tree and revision rules | unit tests |
| 5.2 | Server: migration 0011, `service/docs.rs`, snapshot and project bundle, search, mentions, lease and frames on the socket | `tests/docs.rs`, `tests/live.rs` |
| 5.3 | Client: pages in the copy, autosave, lease and frames, conflicts | `src/tests/docs_tests.rs`; `two_apps_edit_a_page` (a second client sees typing within 2 s; a forced conflict keeps both texts) |
| 5.4 | App: Docs in the sidebar, the project's Docs tab, the page (view, edit with preview, title), History, conflict, Move; `@` offers pages | `tests/docs_screens.rs` |
| 5.5 | The prototype's pages in the demo; hand run; screenshots; report | `the_demo_workspace_has_the_prototypes_pages` |

### M6 steps (Mac app extras)

The Mac app is the reference for these screens (Overview, the Display menu, the List layout,
Project Settings, the icon picker, the theme editor, Manage Projects, Settings, Import); the
prototype for what it already draws (the Overview's per lane and per person cards, the project
header's tint, Pinned). Rules, each with a test before the code that needs it:

- **A project's icon** is nothing (a dot), one emoji, or a symbol name: lowercase letters and
  digits in dot-separated parts, at most 64 bytes (`hammer.fill`, the Mac app's SF Symbols names).
  The server refuses anything else (422 on `icon`); import keeps a file's icon only when it is
  one of these, else `folder`. The app draws a symbol name with its Lucide icon (the Mac app's 111
  picker icons, and the outline names it used before, with or without `.fill`) and a name it has
  no drawing for as the key's first letter. Changing the icon, name, key, notes or theme needs
  manage (M1).
- **A theme** is at most three `#RRGGBB` colors, a mode (auto, light, dark), and intensity and
  grain from 0 to 100 (M1's `theme_of`). The project glyph is its icon on the theme's first two
  colors (the project color when it has none), as in the prototype, which also tints the project
  header with the first color. With Settings' "Project themes" on, the open project's theme
  tints the sidebar the Mac app's way (a light or dark base at 0.92 × intensity, the colors at
  0.25 + 0.55 × intensity, less in dark, and grain), and with "Sidebar and window" also the window
  behind the content (0.22 × intensity × 0.7, or 0.55 in dark). A light or dark mode draws the
  sidebar light or dark. The theme editor shows each change on the window and saves when it
  closes.
- **Project order** is the workspace's, changed in Manage Projects (Project menu, ⌥⌘P) by anyone
  but guests, among the active projects (M1). **Deleting a project** (manage; Delete Project…,
  ⌥⌘⇧D, not a text-editing key) deletes its lanes, labels, modules, work items, pages and channel,
  for everyone; the app asks first and says so. Archive or Restore Project is ⌥⌘⇧A.
- **Pins** are each person's own, ordered within each project (M1). Pinned shows them by
  project; a pin dragged among its project's pins moves there; Unpin removes one; modules are
  pinned from Labels and modules and from the Overview.
- **Overview numbers** count the project's work items that are not archived: Open (not done), In
  progress (in a doing lane), Overdue (open, due before today), Done; Progress by status (done,
  in progress, to do, backlog) and "N% done", rounded; Due soon: open items due within 7 days,
  overdue ones too, soonest first, at most 8; Recently completed: done items, last completed
  first, at most 8; Per lane; Open work per person (the people who can be assigned, each with
  their open items); each label's and module's done of total.
- **Display options and settings** belong to this computer (`settings.json` beside the session
  file; a missing or unknown value takes its default). Defaults: Kanban; cards show type and ID,
  priority, labels, due date and module; the backlog column shows; Comfortable; Done lanes show
  all work items (Last 7 days, Last 30 days, All); open at launch: Home (or the last viewed
  project); new work items at the bottom of their lane (the Mac app and the prototype); appearance
  System, Light or Dark (the prototype's dark colors); accent indigo; project themes on the
  sidebar and window. A Done lane hides items completed before its window and says how many
  ("4 older hidden · last 30 days shown"); items with no completion time always show. The List
  layout has a section per lane (the backlog too), with the board's filters and done window.
- **Import** (owner and admins): File > Import… (⌘O, also in Settings > Data) takes an OpenBoard
  export file, then Merge or Replace All (which asks again: it deletes every project in the
  workspace, for everyone), and whether new projects are open to all members or private. The
  summary shows when it is done; every app reloads (`import.done`).

| Step | What | Tests |
|---|---|---|
| 6.1 | Shared and server: the icon rule on create, update and import | `project_icons_are_nothing_an_emoji_or_a_symbol_name`; `tests/store.rs` and `tests/import.rs` |
| 6.2 | Client: Overview, done window, List sections, where new items go, moves of projects and pins, project delete, the import call | `src/tests/m6_tests.rs` |
| 6.3 | App: settings file and screen, light and dark, accent, Display options, List layout | `tests/display_screens.rs` |
| 6.4 | App: Overview tab, Project Settings with the icon picker, the theme editor, themes on screen | `tests/project_screens.rs` |
| 6.5 | App: Pinned by project with drag and Unpin, module pins, Manage Projects, Import | `tests/project_screens.rs` |
| 6.6 | Hand run (the demo's icons, themes and pins come from the sample file already); screenshots; report | `tests/demo.rs` checks the icons and themes |

### M7 steps (agents and shipping)

The Mac app's `openboard` command (`core/src/agent.rs`) is the reference for `ob`: the same
commands, flags, JSON and MCP tools, against the server, with Online's assignee added. Rules, each
with a test before the code that needs it:

- **API tokens.** A person makes tokens for themselves, in one workspace, in the app: Account >
  API Tokens > New API Token… (⌥⌘T). A token has a name (one line, at most 60 characters), what
  it may do (Read and change, or Read only) and when it expires (in 30 days, 90 days, the default,
  a year, or never). Its secret (`obo_` and 43 characters) is shown once; only its SHA-256 is
  kept. The list shows the person's tokens in the workspace that aren't revoked, newest first,
  with when each was made, last used and expires (an expired one says so); Revoke ends one at
  once. The audit log records making and revoking one (name and access, never the secret).
- **A token acts as its person**, with their access at each request, in its workspace only
  (another workspace answers 404). A read-only token can only read: any other method answers 403
  "This token can only read.", and over the WebSocket it can't take a page or send its text or
  typing. Tokens can't manage credentials (the password, sessions, tokens) or do what needs the
  owner or an admin (invites, reset links, roles, deactivation, ownership, the audit log,
  import): those answer 403 and stay in the app. Deactivating someone revokes their tokens (M3);
  changing or resetting a password signs out sessions but keeps tokens, which are revoked on
  their own (Account says so).
- **`ob`** reads `OB_SERVER` and `OB_TOKEN`, or what `ob login <SERVER>` saved: it asks for the
  token (typed or piped), checks it, and keeps the server and token in `ob.json`, readable only
  by the person (in `~/Library/Application Support/OpenBoard Online` on macOS, `%APPDATA%\OpenBoard
  Online` on Windows, `$XDG_CONFIG_HOME/openboard-online` elsewhere). `ob logout` forgets them;
  `ob whoami` says who and where. Commands: `projects`, `tasks`, `show`, `search`, `add`, `edit`,
  `move`, `done`, `archive`, `restore`, `delete --yes`, `mcp`, `help`, as in the Mac app. Names
  are what people see: projects by key or name, work items by `KEY-N`, lanes by name or status
  word, labels and modules by name; an unknown one is refused with the list of real ones, and
  nothing changes. New work items go to the bottom of the first To Do lane unless `--top` or
  `--status`. Online adds `--assignee NAME|EMAIL|me` (`--no-assignee`) to `add` and `edit`, an
  `--assignee` filter to `tasks` (`--no-assignee` there: work nobody has), the assignee in the
  JSON, who made each change in the history, and each project's access and the people who can be
  assigned in `projects`; `--archived` keeps the other filters. Output is JSON on stdout; errors go to stderr with exit code 1, in the server's words
  where it refused ("You can view this project but not change it."). A revoked or expired token
  says to make a new one in the app and run `ob login`.
- **The MCP server** (`ob mcp`, stdio) has the Mac app's eight tools (no delete) and sends the
  guide as its instructions. The guide is the first part of `online/AGENTS.md`, up to its marker
  line, also printed by `ob help`. Every change an agent makes is its person's, in the work
  item's history and live in every app.
- **Quit and Sign Out save first.** Quit, Sign Out and closing the window first save what is
  being typed (a page, a work item's title or notes) and wait, showing "Saving…", until unsaved
  changes reach the server (at most 10 seconds). Changes that can't reach it (offline, refused)
  ask "Quit anyway?" before anything is lost; so does a dialog showing words that weren't saved
  (a page change refused, a notes conflict), and Stay brings it back. A page conflict arriving
  meanwhile, or a dialog the person opens, is staying. Closing the window quits the app, as in
  the Mac app. Quitting without the app's Quit (the Dock, the computer shutting down) sends what
  is typed at once but can't wait for the answer (the system gives the app 0.2 seconds).
- **The server in Docker.** `online/deploy/`: a Dockerfile (the server and `ob`, built from
  source; runs as a user without privileges), `compose.yaml` (Postgres 16 created with C.UTF-8,
  the server, nightly backups, and Caddy for HTTPS with `--profile https`), `.env.example`. A
  server that isn't set up and has no `OB_SETUP_TOKEN` makes a setup token and prints it in its
  log (a new one each start until set up). The log is plain text (colors only on a terminal).
  The server stops cleanly on SIGTERM and has a health check (`ob-server check`).
- **Backups.** `pg_dump --format=custom` every night (`OB_BACKUP_AT`, default 03:00 in
  `OB_BACKUP_TZ`, default UTC), kept `OB_BACKUP_KEEP_DAYS` (14) days, in `./backups`;
  `deploy/backup.sh` makes one now, `deploy/restore.sh FILE` puts one back (stops the server,
  recreates the database, restores, starts it). A backup that was restored gives back the same
  workspace (CI job `compose`: set up through the API, add work, back up, wipe, restore, find it).
- **Packages.** macOS: `OpenBoard Online.app` (Apple silicon and Intel in one, macOS 12 or newer),
  with `ob` inside (`Contents/Helpers/ob`), in a DMG; signed ad hoc (no Apple Developer ID here).
  Windows: an installer for one person (no administrator; Start menu entry, `ob` on the person's
  PATH, uninstall) and a zip; not signed. Both have the app icon: the prototype's mark (an "O" on
  its violet to pink square); on macOS the square sits on Apple's grid with Apple's continuous
  corners and no shadow, since macOS 26 puts other icons in a gray box (the Mac app found this).
  `ob` alone for macOS, Windows and Linux (x86_64 and arm64). The token dialog shows where this
  app's `ob` is. `online/packaging/README.md` says how to build each one by hand.
- **Release.** `.github/workflows/online-release.yml` on a tag `online-v<version>` (the version in
  `online/Cargo.toml`): the Online checks first, then the packages, the server image
  (`ghcr.io/<owner>/openboard-online-server:<version>` and `latest`, for amd64 and arm64), and a
  GitHub release with them and their SHA-256 checksums. Run by hand (or when packaging files
  change) it builds and checks everything and keeps it as the run's artifacts, without a release
  or an image pushed.

| Step | What | Tests |
|---|---|---|
| 7.1 | Server: API tokens; read-only and app-only rules; the setup token in the log; SIGTERM; `ob-server check` | `tests/tokens.rs`; `tests/auth.rs` (password change keeps tokens) |
| 7.2 | `ob` and its MCP server | `ob-cli` unit tests (the Mac app's command-line and MCP tests, the sign-in file); `ob-cli/tests/agent.rs` (the Mac app's tool tests against a server, plus tokens, guests, assignees); `ob-cli/tests/command.rs` (the `ob` binary: login, errors, MCP over stdio) |
| 7.3 | App: API Tokens on Account and the token dialog; Quit, Sign Out and closing the window save first | `tests/people_screens.rs`; `tests/docs_screens.rs`; unit tests in `ob-client` and `state::ui`; `tests/guest_flow.rs` (a token made in the app works as its person through the API until revoked; Quit and the close button save a page first, against a real server) |
| 7.4 | Docker Compose, backups and restore | CI job `compose` (also run here) |
| 7.5 | App icon, macOS and Windows packages, release workflow | `packaging/macos/check.sh` and `packaging/windows/check.ps1` in `online-release.yml` (dry run: each package is built, installed and opened; the installer also uninstalled) |
| 7.6 | Hand run (an agent through `ob mcp` on the demo); `docs/self-hosting.md`; `try.md` "What to try (M7)"; report | |
