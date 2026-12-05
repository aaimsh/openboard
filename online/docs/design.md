# OpenBoard Online: design reference

The approved plan for OpenBoard Online, a team version of OpenBoard with members, project access,
Docs and Chat, on a Rust + Postgres server and a GPUI desktop client. The clickable prototype that
fixed the screens, wording and behaviour is the reference for anything this file leaves open.

## Decisions

| Topic | Decision |
|---|---|
| Where | Folder `online/`, its own Cargo workspace. The Mac app and `core/` stay untouched |
| Audience | One team, self-hosted with Docker Compose. First account is the owner; others join by invite link; no email service. Data is modelled per workspace |
| Docs | Markdown pages that autosave; one editor at a time; others see changes live and who is editing. Real-time co-editing later, on the same data model |
| Arabic | Essential. Keep GPUI, prove it first (the Arabic gate in M0) |
| Platforms | macOS and Windows. Linux is only where it is built and tested |
| Order | Foundation, then members and access, Chat, Docs, then the Mac app's extras, then agents and shipping |

Defaults:

- **Roles:** owner, admin, member, guest. A guest sees only the projects they were added to ("restrict
  a member to a project"). Projects are open (all members) or private (chosen people). Per-project
  role: manager, editor or viewer.
- **Assignee:** one per task.
- **Sign-in:** email and password. An admin creates a one-time reset link for someone who forgot theirs.
- **Font:** IBM Plex Sans Arabic bundled in the app (it covers Latin too).
- **Interface:** English, left to right. Text direction is per paragraph, from its first strong letter.
- **Names:** product "OpenBoard Online"; binaries `ob-server`, `openboard-online`, and `ob`.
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
   check enforces it.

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
- **0008 chat (M4):** `channel` (kind public|private|project|dm, name, topic, project_id, dm_key,
  message_seq); `channel_member` (grants access; private and dm only); `channel_read` (last_read_seq,
  follow; never grants access); `message` (seq per channel, body, edited_at, deleted_at);
  `message_mention`; `ob_visible_channels`.
- **0009 docs (M5):** `doc` (workspace_id, project_id nullable, parent_id, title, content,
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
| Auth | `POST /auth/login`, `/auth/logout`; `GET/PATCH /me`; `POST /me/password`; `GET/DELETE /me/sessions…`; `GET /invites/{token}`, `POST /invites/{token}/accept`; `POST /password-resets/{token}` |
| Workspace | `GET/PATCH /workspaces/{ws}`; `…/snapshot`; `…/events?after=`; `…/ws`; `…/search?q=`; `…/audit`; `POST …/import` |
| Members, invites | `GET …/members`; `PATCH …/members/{user}`; `POST …/members/{user}/deactivate`, `/reactivate`, `/password-reset`; `POST …/transfer-ownership`; `GET/POST …/invites`; `DELETE …/invites/{id}` |
| Projects | `GET/POST …/projects`; `…/projects/suggest-key`; `GET/PATCH/DELETE /projects/{id}`; `POST /projects/{id}/move`, `/archive`, `/unarchive`; `/projects/{id}/snapshot`; `/projects/{id}/members…` |
| Lanes, labels, modules | `POST /projects/{id}/lanes`; `PATCH /lanes/{id}`; `POST /lanes/{id}/move`; `DELETE /lanes/{id}?move_to=`; same shape for labels and modules |
| Tasks, pins | `POST /projects/{id}/tasks`; `GET/PATCH/DELETE /tasks/{id}`; `POST /tasks/{id}/move`, `/status`, `/archive`, `/restore`; `GET /tasks/{id}/history`; `…/tasks/by-ref/{KEY-N}`; `POST …/pins`, `DELETE /pins/{id}` |
| Chat (M4) | `POST …/channels`, `…/dms`; `PATCH /channels/{id}`; `POST /channels/{id}/read`, `/follow`; members; `GET/POST /channels/{id}/messages`; `PATCH/DELETE /messages/{id}` |
| Docs (M5) | `POST …/docs`; `GET/PATCH/DELETE /docs/{id}`; `PUT /docs/{id}/content` (`base_version`); `/move`, `/archive`; `/revisions`, `/revisions/{rev}/restore` |
| Tokens (M7) | `GET/POST …/api-tokens`; `DELETE …/api-tokens/{id}` |

Limits: login 5 failures per 15 min per email; body 2 MB (import 20 MB); 30 s timeout; password
hashing off the async threads. The server speaks HTTP; Compose offers Caddy for HTTPS.

## Events and WebSocket

- Each mutating transaction ends by raising `workspace.event_seq` and inserting its `event` rows, so
  `seq` is gapless and in commit order. One dispatcher per workspace reads them in order and delivers.
- The snapshot is read in one repeatable-read transaction and returns `event_seq`: snapshot plus
  later events equals current state.
- Connect: `GET /api/v1/workspaces/{ws}/ws`. The server sends `hello {conn_id, head_seq}`; the client
  sends `resume {after_seq}`; the server replays, or sends `resync` when the cursor is too old.
- Envelope: `{"t":"ev","seq":…,"at":…,"actor":…,"scope":…,"scope_id":…,"kind":"task.updated","data":{…}}`.
  Unknown kinds are ignored.
- Delivery is filtered by the connection's access, which the dispatcher updates as it processes
  membership events in order. Access changes arrive as `access.project_granted` / `revoked`.
- Presence, typing and doc frames carry no seq and are never replayed.
- Ping every 25 s; a slow consumer is closed and resumes. Client backoff 0.5 s to 30 s.
- Doc lease: `doc.edit.begin` → `granted` or `denied`; taken when typing starts; 30 s, renewed by
  typing; released on end, expiry or disconnect. The save is guarded by `base_version` and the lease;
  a conflict returns the current text and nothing typed is dropped.

## Client (`crates/ob-app/src/`)

- `state/`: `session.rs`; `store/` (`reduce.rs` is a pure function over the replica, tested without
  GPUI; optimistic operations sit in an overlay until the server's event arrives); `nav.rs`;
  `overlay.rs` (one overlay open at a time); `prefs.rs`.
- `net/`: Tokio runtime in a GPUI global; `transport.rs` with the real and the scripted transport;
  `sync.rs` (snapshot, connect, resume, live, backoff).
- `text/`: `bidi.rs`, `label.rs`, `field.rs`, `markdown_view.rs`, `markdown_editor.rs`.
- Views: auth flow (Connect, Login, Join with invite, Setup); shell with title bar, sidebar (Home,
  Pinned, Projects, Channels, Direct messages, Docs) and content (Home, Project tabs, Channel, Doc,
  Settings); one overlay.
- Board drag: `on_drag` on the card, `on_drag_move` on each card to pick "before or after me",
  `on_drop` on the lane; the server gets anchors, not indexes.
- Shortcuts use the `secondary` modifier (Cmd on macOS, Ctrl on Windows). One action per command,
  shared by menu, shortcut, command bar and button.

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
