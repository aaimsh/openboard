// A small workspace for tests, the same as the Rust client's (crates/ob-client/src/fixtures.rs),
// so the tests ported from there read the same.
import type { ChannelKind } from '../types/ChannelKind'
import type { ChannelRecord } from '../types/ChannelRecord'
import type { DocRecord } from '../types/DocRecord'
import type { EventEnvelope } from '../types/EventEnvelope'
import type { JsonValue } from '../types/serde_json/JsonValue'
import type { LabelRecord } from '../types/LabelRecord'
import type { LaneRecord } from '../types/LaneRecord'
import type { MessageRecord } from '../types/MessageRecord'
import type { ModuleRecord } from '../types/ModuleRecord'
import type { PinKind } from '../types/PinKind'
import type { PinRecord } from '../types/PinRecord'
import type { PersonRecord } from '../types/PersonRecord'
import type { ProjectRecord } from '../types/ProjectRecord'
import type { Snapshot } from '../types/Snapshot'
import type { TaskRecord } from '../types/TaskRecord'
import type { TaskStatus } from '../types/TaskStatus'
import type { Visibility } from '../types/Visibility'
import type { WorkspaceRole } from '../types/WorkspaceRole'
import { mentionedPeople } from './chat-rules'
import { newReadState } from './replica'
import { compareAscii } from './text'

export const t0 = '2026-12-05T09:00:00Z'
export const today = '2026-12-05'
/** `t0` in milliseconds, for the store's clock. */
export const T0 = Date.parse(t0)

/** `Uuid::from_u128(n)`. */
export function uid(n: number): string {
  const hex = n.toString(16).padStart(32, '0')
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`
}

export const OWNER = 1
export const MEMBER = 2
export const GUEST = 3
export const VIEWER = 4
export const WEB = 100
export const SECRET = 200
/** Lanes of WEB: backlog, todo, doing, done. */
export const BACKLOG = 101
export const TODO = 102
export const DOING = 103
export const DONE = 104

export function person(n: number, name: string, role: WorkspaceRole): PersonRecord {
  return {
    id: uid(n),
    name,
    email: `${name.toLowerCase().replaceAll(' ', '.')}@acme.test`,
    color: '#5f3dc4',
    role,
    deactivated: false,
  }
}

export function project(n: number, key: string, name: string, visibility: Visibility, position: string): ProjectRecord {
  return {
    id: uid(n),
    key,
    name,
    notes: '',
    icon: 'folder',
    color: 'indigo',
    theme: { colors: [], mode: 'auto', intensity: 50, grain: 0 },
    visibility,
    position,
    created_at: t0,
    archived_at: null,
  }
}

export function lane(n: number, project: number, name: string, status: TaskStatus, position: string): LaneRecord {
  return { id: uid(n), project_id: uid(project), name, status, position }
}

export function label(n: number, project: number, name: string, position: string): LabelRecord {
  return { id: uid(n), project_id: uid(project), name, color: 'red', position }
}

export function module(n: number, project: number, name: string, position: string): ModuleRecord {
  return { id: uid(n), project_id: uid(project), name, description: '', position }
}

export function pin(n: number, project: number, item: number, kind: PinKind, position: string): PinRecord {
  return { id: uid(n), project_id: uid(project), kind, item_id: uid(item), position }
}

export function task(n: number, lane: number, number: number, title: string, position: string): TaskRecord {
  const project = lane < SECRET ? WEB : SECRET
  return {
    id: uid(n),
    project_id: uid(project),
    lane_id: uid(lane),
    number,
    title,
    notes: '',
    notes_version: 0,
    kind: 'task',
    priority: 'none',
    due_date: null,
    position,
    module_id: null,
    assignee_id: null,
    label_ids: [],
    created_by: uid(OWNER),
    created_at: t0,
    updated_at: t0,
    completed_at: null,
    archived_at: null,
  }
}

function byId<T extends { id: string }>(records: T[]): Record<string, T> {
  return Object.fromEntries(records.map((r) => [r.id, r]))
}

/** A workspace seen by `me`: WEB (open) with four lanes and four tasks, SECRET (private; the
 * guest is an editor of WEB only, the viewer views WEB only). */
export function world(me: number): Snapshot {
  const people = byId([
    person(OWNER, 'Maya Owner', 'owner'),
    person(MEMBER, 'Omar Member', 'member'),
    person(GUEST, 'Gus Guest', 'guest'),
    person(VIEWER, 'Vera Viewer', 'member'),
  ])
  const projects = byId([project(WEB, 'WEB', 'Website', 'open', 'a'), project(SECRET, 'SEC', 'Secret', 'private', 'b')])
  const lanes = byId([
    lane(BACKLOG, WEB, 'Backlog', 'backlog', 'a'),
    lane(TODO, WEB, 'To Do', 'todo', 'b'),
    lane(DOING, WEB, 'In Progress', 'doing', 'c'),
    lane(DONE, WEB, 'Done', 'done', 'd'),
    lane(201, SECRET, 'To Do', 'todo', 'a'),
  ])
  let tasks = [
    task(11, TODO, 1, 'Header', 'a'),
    task(12, TODO, 2, 'Footer', 'b'),
    task(13, DOING, 3, 'تصميم الصفحة الرئيسية', 'a'),
    task(14, DONE, 4, 'Logo', 'a'),
    task(21, 201, 1, 'Secret plan', 'a'),
  ]
  if (me === GUEST || me === VIEWER) {
    delete projects[uid(SECRET)]
    tasks = tasks.filter((t) => t.project_id === uid(WEB))
  }
  return {
    workspace: { id: uid(9), name: 'Acme', slug: 'acme' },
    head_seq: 10,
    me: uid(me),
    people,
    projects,
    project_members: [
      { project_id: uid(WEB), user_id: uid(GUEST), role: 'editor' },
      { project_id: uid(WEB), user_id: uid(VIEWER), role: 'viewer' },
    ],
    lanes,
    labels: {},
    modules: {},
    tasks: byId(tasks),
    pins: {},
    invites: {},
    channels: {},
    channel_members: [],
    reads: {},
    docs: {},
    leases: {},
  }
}

export function event(seq: number, actor: number, kind: string, data: unknown): EventEnvelope {
  return {
    seq,
    at: t0,
    actor: uid(actor),
    scope: 'project',
    scope_id: uid(WEB),
    kind,
    data: structuredClone(data) as JsonValue,
  }
}

// --- Chat ---

/** #general (public), #leads (private: the owner and the member), WEB's channel, and the direct
 * message between the owner and the member. */
export const GENERAL = 300
export const LEADS = 301
export const WEB_CHANNEL = 302
export const DM_OWNER_MEMBER = 303

export function channel(
  n: number,
  kind: ChannelKind,
  name: string,
  project: number | null,
  maker: number,
): ChannelRecord {
  return {
    id: uid(n),
    kind,
    name,
    topic: '',
    project_id: project === null ? null : uid(project),
    created_by: uid(maker),
    created_at: new Date(T0 + n * 1000).toISOString(),
  }
}

/** `world` with the channels `me` can see, all read. */
export function chatWorld(me: number): Snapshot {
  const snap = world(me)
  const role = snap.people[uid(me)]!.role
  const all: [ChannelRecord, number[]][] = [
    [channel(GENERAL, 'public', 'general', null, OWNER), []],
    [channel(LEADS, 'private', 'leads', null, OWNER), [OWNER, MEMBER]],
    [channel(WEB_CHANNEL, 'project', 'web', WEB, OWNER), []],
    [channel(DM_OWNER_MEMBER, 'dm', '', null, OWNER), [OWNER, MEMBER]],
  ]
  for (const [c, members] of all) {
    const visible =
      c.kind === 'public'
        ? role !== 'guest'
        : c.kind === 'project'
          ? c.project_id !== null && c.project_id in snap.projects
          : members.includes(me)
    if (!visible) continue
    snap.channel_members.push(...members.map((m) => ({ channel_id: c.id, user_id: uid(m) })))
    snap.reads[c.id] = newReadState(c.id)
    snap.channels[c.id] = c
  }
  snap.channel_members.sort((a, b) => compareAscii(a.channel_id, b.channel_id) || compareAscii(a.user_id, b.user_id))
  return snap
}

/** Message `seq` of `channel`, by `author`, `seq` minutes after `t0`. */
export function message(channel: number, seq: number, author: number, body: string): MessageRecord {
  return {
    id: uid(channel * 1_000_000 + seq),
    channel_id: uid(channel),
    seq,
    author_id: uid(author),
    body,
    mentions: mentionedPeople(body),
    created_at: new Date(T0 + seq * 60_000).toISOString(),
    edited_at: null,
    deleted_at: null,
  }
}

/** A chat event in `channel`. */
export function chatEvent(seq: number, actor: number, kind: string, channel: number, data: unknown): EventEnvelope {
  return {
    seq,
    at: t0,
    actor: uid(actor),
    scope: 'channel',
    scope_id: uid(channel),
    kind,
    data: structuredClone(data) as JsonValue,
  }
}

// --- Pages ---

/** The workspace's handbook, with onboarding under it; WEB's launch plan; SECRET's spec. */
export const HANDBOOK = 400
export const ONBOARDING = 401
export const PLAN = 402
export const SPEC = 403

export function doc(
  n: number,
  project: number | null,
  parent: number | null,
  title: string,
  content: string,
  position: string,
): DocRecord {
  return {
    id: uid(n),
    project_id: project === null ? null : uid(project),
    parent_id: parent === null ? null : uid(parent),
    title,
    content,
    version: 1,
    position,
    archived_at: null,
    created_by: uid(OWNER),
    created_at: t0,
    updated_by: uid(OWNER),
    updated_at: t0,
  }
}

/** `world` with the pages `me` can see. */
export function docsWorld(me: number): Snapshot {
  const snap = world(me)
  const role = snap.people[uid(me)]!.role
  for (const d of [
    doc(HANDBOOK, null, null, 'Handbook', '# Handbook\n\nHow we work.', 'a'),
    doc(ONBOARDING, null, HANDBOOK, 'Onboarding', 'Day one.', 'a'),
    doc(PLAN, WEB, null, 'Launch plan', 'خطة الإطلاق', 'a'),
    doc(SPEC, SECRET, null, 'Spec', 'Secret spec', 'a'),
  ]) {
    const visible = d.project_id === null ? role !== 'guest' : d.project_id in snap.projects
    if (visible) snap.docs[d.id] = d
  }
  return snap
}

/** A page event in the workspace (`staff`) or a project. */
export function docEvent(seq: number, actor: number, kind: string, record: DocRecord): EventEnvelope {
  return {
    seq,
    at: t0,
    actor: uid(actor),
    scope: record.project_id === null ? 'staff' : 'project',
    scope_id: record.project_id,
    kind,
    data: structuredClone(record) as JsonValue,
  }
}

/** Freezes a snapshot and everything in it, so a test fails if anything writes to it. */
export function deepFreeze<T>(value: T): T {
  if (value !== null && typeof value === 'object' && !Object.isFrozen(value)) {
    Object.freeze(value)
    for (const inner of Object.values(value)) deepFreeze(inner)
  }
  return value
}
