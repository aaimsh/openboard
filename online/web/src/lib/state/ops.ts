// The changes a person can make (ob_client::ops), each with the request that asks the server
// for it and its effect, shown at once on a copy of the replica the way the server will make it.
// The effect is shown only until the server's own event arrives; the request carries the id this
// client made for a new record (so a retry can't make two) and anchors for moves.
//
// The changes of W1 (work items, projects, labels, modules and pins), W2 (people, project
// access, invites), W3 (chat) and W4 (pages).
import type { ChannelKind } from '../types/ChannelKind'
import type { ChannelRecord } from '../types/ChannelRecord'
import type { DocRecord } from '../types/DocRecord'
import type { PinKind } from '../types/PinKind'
import type { Priority } from '../types/Priority'
import type { ProjectRole } from '../types/ProjectRole'
import type { Snapshot } from '../types/Snapshot'
import type { TaskKind } from '../types/TaskKind'
import type { Theme } from '../types/Theme'
import type { Visibility } from '../types/Visibility'
import type { WorkspaceRole } from '../types/WorkspaceRole'
import { Level } from './access'
import { dmWith } from './chat'
import { channelName } from './chat-rules'
import { UNTITLED, docTitle, siblings, subtree } from './docs-rules'
import { Invalid } from './invalid'
import { DEFAULT_PROJECT_ICON, DEFAULT_THEME_INTENSITY } from './model'
import { keyBetween, place } from './position'
import { lastingLevelOf } from './query'
import { deleteLabel, deleteModule, deleteTask, newReadState, removeProject, setProjectMember } from './replica'
import { normalizedIcon, normalizedKey, normalizedThemeColors, suggestedKey } from './rules'
import { own } from './snapshot'
import { compareAscii, trim } from './text'
import { compareTimes } from './time'

/** A new work item, with the id made here. */
export interface NewTask {
  id: string
  /** Where it goes; not sent (the path says it). */
  project_id: string
  lane_id: string
  title: string
  notes: string
  kind: TaskKind
  priority: Priority
  due_date: string | null
  module_id: string | null
  label_ids: string[]
  assignee_id: string | null
  /** On top of its lane, or at the bottom (Settings, Board). */
  on_top: boolean
}

/** Fields to change on a work item: a field left out stays as it is; null clears the ones that
 * can be cleared. */
export interface TaskPatch {
  title?: string
  notes?: string
  /** Sent with `notes`: the version the edit started from, so a stale save conflicts. */
  notes_version?: number
  kind?: TaskKind
  priority?: Priority
  due_date?: string | null
  module_id?: string | null
  assignee_id?: string | null
  label_ids?: string[]
}

export interface NewProject {
  id: string
  name: string
  /** Empty: the server suggests one from the name. */
  key: string
  visibility: Visibility
  color: string
}

/** A new public or private channel, with the id made here. */
export interface NewChannel {
  id: string
  kind: ChannelKind
  name: string
  topic: string
  /** For a private channel: who else is in it. */
  members: string[]
}

/** A new page, with the id made here. It goes at the end of its parent's pages (or of its place's). */
export interface NewDoc {
  id: string
  project_id: string | null
  parent_id: string | null
  title: string
  content: string
}

/** Fields to change on a project; a field left out stays as it is. */
export interface ProjectPatch {
  name?: string
  /** Old `KEY-N` mentions in messages keep the old key. */
  key?: string
  notes?: string
  /** One emoji, a symbol name, or empty for no icon. */
  icon?: string
  color?: string
  theme?: Theme
  visibility?: Visibility
}

export type Op =
  | { type: 'CreateTask'; task: NewTask }
  | { type: 'UpdateTask'; id: string; patch: TaskPatch }
  /** To `lane_id`, right after `after` or right before `before`; neither means the top. */
  | { type: 'MoveTask'; id: string; lane_id: string; after: string | null; before: string | null }
  | { type: 'ArchiveTask'; id: string }
  | { type: 'RestoreTask'; id: string }
  | { type: 'DeleteTask'; id: string }
  | { type: 'CreateProject'; project: NewProject }
  | { type: 'UpdateProject'; id: string; patch: ProjectPatch }
  | { type: 'ArchiveProject'; id: string }
  | { type: 'UnarchiveProject'; id: string }
  /** Among the workspace's projects, right after `after` or right before `before`; neither means
   * the top. Not guests; an archived project keeps its place. */
  | { type: 'MoveProject'; id: string; after: string | null; before: string | null }
  /** The project with everything in it, for everyone (its managers). */
  | { type: 'DeleteProject'; id: string }
  | { type: 'CreateLabel'; id: string; project_id: string; name: string; color: string }
  | { type: 'UpdateLabel'; id: string; name: string; color: string }
  | { type: 'DeleteLabel'; id: string }
  | { type: 'CreateModule'; id: string; project_id: string; name: string; description: string }
  | { type: 'UpdateModule'; id: string; name: string; description: string }
  | { type: 'DeleteModule'; id: string }
  | { type: 'Pin'; project_id: string; kind: PinKind; item_id: string }
  | { type: 'Unpin'; pin_id: string }
  /** Among this person's pins in its project, right after `after` or right before `before`;
   * neither means the top. */
  | { type: 'MovePin'; pin_id: string; after: string | null; before: string | null }
  /** Someone's role in the workspace (the owner and admins). */
  | { type: 'SetRole'; user: string; role: WorkspaceRole }
  /** Signs them out everywhere and unassigns their open work items (the owner and admins). */
  | { type: 'Deactivate'; user: string }
  | { type: 'Reactivate'; user: string }
  /** Adds someone to a project or changes their role there (the project's managers). */
  | { type: 'SetProjectMember'; project_id: string; user: string; role: ProjectRole }
  | { type: 'RemoveProjectMember'; project_id: string; user: string }
  /** The signed-in person's own name. */
  | { type: 'Rename'; name: string }
  | { type: 'RevokeInvite'; id: string }
  /** A message, with the id made here, so a retry posts it once. */
  | { type: 'PostMessage'; id: string; channel_id: string; body: string }
  /** One's own message. */
  | { type: 'EditMessage'; id: string; channel_id: string; body: string }
  | { type: 'DeleteMessage'; id: string; channel_id: string }
  /** Moves this person's read mark in a channel up to `seq`. */
  | { type: 'MarkRead'; channel_id: string; seq: number }
  | { type: 'CreateChannel'; channel: NewChannel }
  /** The name and topic of a public or private channel. */
  | { type: 'UpdateChannel'; id: string; name: string; topic: string }
  /** The direct message with `user`, made with `id` unless there is one already. */
  | { type: 'OpenDm'; id: string; user: string }
  /** Lets someone into a private channel. */
  | { type: 'AddChannelMember'; channel_id: string; user: string }
  /** Takes someone out of a private channel; oneself, to leave it. */
  | { type: 'RemoveChannelMember'; channel_id: string; user: string }
  | { type: 'CreateDoc'; doc: NewDoc }
  | { type: 'RenameDoc'; id: string; title: string }
  /** Under `parent_id` (null: the top of its place), right after `after` or right before `before`;
   * neither means the end. */
  | { type: 'MoveDoc'; id: string; parent_id: string | null; after: string | null; before: string | null }
  /** Archives the page with the pages under it. */
  | { type: 'ArchiveDoc'; id: string }
  /** Restores the page with the pages archived with it. */
  | { type: 'RestoreDoc'; id: string }
  /** Saves a page's text; refused if `base_version` is not its version any more. */
  | { type: 'SaveDoc'; id: string; base_version: number; content: string }
  /** Saves an earlier revision's text (`content`, shown at once) as a new version. */
  | { type: 'RestoreRevision'; id: string; revision: string; base_version: number; content: string }

/** An HTTP request, relative to `/api/v1`. */
export interface Request {
  method: 'POST' | 'PATCH' | 'PUT' | 'DELETE'
  path: string
  body?: unknown
}

/** The record a change is about: the server's event for it carries the same id. */
export function entity(op: Op): string {
  switch (op.type) {
    case 'CreateTask':
      return op.task.id
    case 'CreateProject':
      return op.project.id
    case 'Pin':
      return op.item_id
    case 'Unpin':
    case 'MovePin':
      return op.pin_id
    case 'SetRole':
    case 'Deactivate':
    case 'Reactivate':
    case 'SetProjectMember':
    case 'RemoveProjectMember':
    case 'AddChannelMember':
    case 'RemoveChannelMember':
      return op.user
    case 'Rename':
      return NIL
    case 'MarkRead':
      return op.channel_id
    case 'CreateChannel':
      return op.channel.id
    case 'CreateDoc':
      return op.doc.id
    default:
      return op.id
  }
}

/** `Uuid::nil()`: a change about no record (one's own name). */
const NIL = '00000000-0000-0000-0000-000000000000'

/** The project a change happens in, for the access check before it is sent; null for a new
 * project (a change to the workspace) or one about something no longer here. */
export function projectOf(op: Op, snap: Snapshot): string | null {
  switch (op.type) {
    case 'CreateTask':
      return op.task.project_id
    case 'UpdateTask':
    case 'MoveTask':
    case 'ArchiveTask':
    case 'RestoreTask':
    case 'DeleteTask':
      return snap.tasks[op.id]?.project_id ?? null
    case 'CreateProject':
      return null
    case 'UpdateProject':
    case 'ArchiveProject':
    case 'UnarchiveProject':
    case 'MoveProject':
    case 'DeleteProject':
      return op.id
    case 'CreateLabel':
    case 'CreateModule':
    case 'Pin':
      return op.project_id
    case 'UpdateLabel':
    case 'DeleteLabel':
      return snap.labels[op.id]?.project_id ?? null
    case 'UpdateModule':
    case 'DeleteModule':
      return snap.modules[op.id]?.project_id ?? null
    case 'Unpin':
    case 'MovePin':
      return snap.pins[op.pin_id]?.project_id ?? null
    case 'SetProjectMember':
    case 'RemoveProjectMember':
      return op.project_id
    case 'SetRole':
    case 'Deactivate':
    case 'Reactivate':
    case 'Rename':
    case 'RevokeInvite':
      return null
    // Chat changes are checked against the channel (see the store's `allowed`).
    case 'PostMessage':
    case 'EditMessage':
    case 'DeleteMessage':
    case 'MarkRead':
    case 'CreateChannel':
    case 'UpdateChannel':
    case 'OpenDm':
    case 'AddChannelMember':
    case 'RemoveChannelMember':
      return null
    // Pages are checked against the page (see the store's `allowed`).
    case 'CreateDoc':
    case 'RenameDoc':
    case 'MoveDoc':
    case 'ArchiveDoc':
    case 'RestoreDoc':
    case 'SaveDoc':
    case 'RestoreRevision':
      return null
  }
}

/** A body without the fields left out, as serde skips them. */
function present<T extends object>(fields: T): Partial<T> {
  return Object.fromEntries(Object.entries(fields).filter(([, value]) => value !== undefined)) as Partial<T>
}

/** The request that asks the server for `op` in workspace `ws`. */
export function request(op: Op, ws: string): Request {
  switch (op.type) {
    case 'CreateTask': {
      const t = op.task
      return {
        method: 'POST',
        path: `/projects/${t.project_id}/tasks`,
        body: {
          id: t.id,
          lane_id: t.lane_id,
          title: t.title,
          notes: t.notes,
          kind: t.kind,
          priority: t.priority,
          due_date: t.due_date,
          module_id: t.module_id,
          label_ids: t.label_ids,
          assignee_id: t.assignee_id,
          on_top: t.on_top,
        },
      }
    }
    case 'UpdateTask':
      return { method: 'PATCH', path: `/tasks/${op.id}`, body: present(op.patch) }
    case 'MoveTask':
      return {
        method: 'POST',
        path: `/tasks/${op.id}/move`,
        body: { lane_id: op.lane_id, after: op.after, before: op.before },
      }
    case 'ArchiveTask':
      return { method: 'POST', path: `/tasks/${op.id}/archive` }
    case 'RestoreTask':
      return { method: 'POST', path: `/tasks/${op.id}/restore` }
    case 'DeleteTask':
      return { method: 'DELETE', path: `/tasks/${op.id}` }
    case 'CreateProject': {
      const p = op.project
      return {
        method: 'POST',
        path: `/workspaces/${ws}/projects`,
        body: { id: p.id, name: p.name, key: p.key, visibility: p.visibility, color: p.color },
      }
    }
    case 'UpdateProject':
      return { method: 'PATCH', path: `/projects/${op.id}`, body: present(op.patch) }
    case 'ArchiveProject':
      return { method: 'POST', path: `/projects/${op.id}/archive` }
    case 'UnarchiveProject':
      return { method: 'POST', path: `/projects/${op.id}/unarchive` }
    case 'MoveProject':
      return { method: 'POST', path: `/projects/${op.id}/move`, body: { after: op.after, before: op.before } }
    case 'DeleteProject':
      return { method: 'DELETE', path: `/projects/${op.id}` }
    case 'CreateLabel':
      return {
        method: 'POST',
        path: `/projects/${op.project_id}/labels`,
        body: { id: op.id, name: op.name, color: op.color },
      }
    case 'UpdateLabel':
      return { method: 'PATCH', path: `/labels/${op.id}`, body: { name: op.name, color: op.color } }
    case 'DeleteLabel':
      return { method: 'DELETE', path: `/labels/${op.id}` }
    case 'CreateModule':
      return {
        method: 'POST',
        path: `/projects/${op.project_id}/modules`,
        body: { id: op.id, name: op.name, description: op.description },
      }
    case 'UpdateModule':
      return { method: 'PATCH', path: `/modules/${op.id}`, body: { name: op.name, description: op.description } }
    case 'DeleteModule':
      return { method: 'DELETE', path: `/modules/${op.id}` }
    case 'Pin':
      return { method: 'POST', path: `/workspaces/${ws}/pins`, body: { kind: op.kind, item_id: op.item_id } }
    case 'Unpin':
      return { method: 'DELETE', path: `/pins/${op.pin_id}` }
    case 'MovePin':
      return { method: 'POST', path: `/pins/${op.pin_id}/move`, body: { after: op.after, before: op.before } }
    case 'SetRole':
      return { method: 'PATCH', path: `/workspaces/${ws}/members/${op.user}`, body: { role: op.role } }
    case 'Deactivate':
      return { method: 'POST', path: `/workspaces/${ws}/members/${op.user}/deactivate` }
    case 'Reactivate':
      return { method: 'POST', path: `/workspaces/${ws}/members/${op.user}/reactivate` }
    case 'SetProjectMember':
      return { method: 'PUT', path: `/projects/${op.project_id}/members/${op.user}`, body: { role: op.role } }
    case 'RemoveProjectMember':
      return { method: 'DELETE', path: `/projects/${op.project_id}/members/${op.user}` }
    case 'Rename':
      return { method: 'PATCH', path: '/me', body: { name: trim(op.name) } }
    case 'RevokeInvite':
      return { method: 'DELETE', path: `/workspaces/${ws}/invites/${op.id}` }
    case 'PostMessage':
      return { method: 'POST', path: `/channels/${op.channel_id}/messages`, body: { id: op.id, body: op.body } }
    case 'EditMessage':
      return { method: 'PATCH', path: `/messages/${op.id}`, body: { body: op.body } }
    case 'DeleteMessage':
      return { method: 'DELETE', path: `/messages/${op.id}` }
    case 'MarkRead':
      return { method: 'POST', path: `/channels/${op.channel_id}/read`, body: { seq: op.seq } }
    case 'CreateChannel': {
      const c = op.channel
      return {
        method: 'POST',
        path: `/workspaces/${ws}/channels`,
        body: { id: c.id, kind: c.kind, name: c.name, topic: c.topic, members: c.members },
      }
    }
    case 'UpdateChannel':
      return { method: 'PATCH', path: `/channels/${op.id}`, body: { name: op.name, topic: op.topic } }
    case 'OpenDm':
      return { method: 'POST', path: `/workspaces/${ws}/dms`, body: { user_id: op.user, id: op.id } }
    case 'AddChannelMember':
      return { method: 'PUT', path: `/channels/${op.channel_id}/members/${op.user}`, body: {} }
    case 'RemoveChannelMember':
      return { method: 'DELETE', path: `/channels/${op.channel_id}/members/${op.user}` }
    case 'CreateDoc': {
      const d = op.doc
      return {
        method: 'POST',
        path: `/workspaces/${ws}/docs`,
        body: { id: d.id, project_id: d.project_id, parent_id: d.parent_id, title: d.title, content: d.content },
      }
    }
    case 'RenameDoc':
      return { method: 'PATCH', path: `/docs/${op.id}`, body: { title: op.title } }
    case 'MoveDoc':
      return {
        method: 'POST',
        path: `/docs/${op.id}/move`,
        body: { parent_id: op.parent_id, after: op.after, before: op.before },
      }
    case 'ArchiveDoc':
      return { method: 'POST', path: `/docs/${op.id}/archive` }
    case 'RestoreDoc':
      return { method: 'POST', path: `/docs/${op.id}/restore` }
    case 'SaveDoc':
      return {
        method: 'PUT',
        path: `/docs/${op.id}/content`,
        body: { base_version: op.base_version, content: op.content },
      }
    case 'RestoreRevision':
      return {
        method: 'POST',
        path: `/docs/${op.id}/revisions/${op.revision}/restore`,
        body: { base_version: op.base_version },
      }
  }
}

/** The id a pin shows with until its event brings the server's. */
export function standInPinId(itemId: string): string {
  return `pin-${itemId}`
}

/** The key after the last of `positions`: where a new label, module, project or pin goes. */
function last(positions: Iterable<string>): string {
  let max: string | null = null
  for (const p of positions) if (max === null || p > max) max = p
  try {
    return keyBetween(max, null)
  } catch {
    return '~'
  }
}

/** Shows `op` on `snap` the way the server will make it, at time `now`. */
export function applyOp(op: Op, snap: Snapshot, now: string): void {
  switch (op.type) {
    case 'CreateTask': {
      const t = op.task
      const position = placeInLane(snap, t.lane_id, t.id, null, null, t.on_top)
      own(snap, 'tasks')[t.id] = {
        id: t.id,
        project_id: t.project_id,
        lane_id: t.lane_id,
        number: 0,
        title: trim(t.title),
        notes: t.notes,
        notes_version: 0,
        kind: t.kind,
        priority: t.priority,
        due_date: t.due_date,
        position,
        module_id: t.module_id,
        assignee_id: t.assignee_id,
        label_ids: [...t.label_ids],
        created_by: snap.me,
        created_at: now,
        updated_at: now,
        completed_at: null,
        archived_at: null,
      }
      return
    }
    case 'UpdateTask': {
      const t = snap.tasks[op.id]
      if (t === undefined) return
      const p = op.patch
      // New notes get the next version, as the server gives them, so an edit begun before the
      // server's event comes starts from it. (ob-client kept the old one until then.)
      const notesChange = p.notes !== undefined && p.notes !== t.notes
      own(snap, 'tasks')[op.id] = {
        ...t,
        title: p.title !== undefined ? trim(p.title) : t.title,
        notes: p.notes ?? t.notes,
        notes_version: notesChange ? t.notes_version + 1 : t.notes_version,
        kind: p.kind ?? t.kind,
        priority: p.priority ?? t.priority,
        due_date: p.due_date !== undefined ? p.due_date : t.due_date,
        module_id: p.module_id !== undefined ? p.module_id : t.module_id,
        assignee_id: p.assignee_id !== undefined ? p.assignee_id : t.assignee_id,
        label_ids: p.label_ids !== undefined ? [...p.label_ids] : t.label_ids,
        updated_at: now,
      }
      return
    }
    case 'MoveTask': {
      const t = snap.tasks[op.id]
      if (t === undefined || !(op.lane_id in snap.lanes)) return
      const position = placeInLane(snap, op.lane_id, op.id, op.after, op.before, true)
      own(snap, 'tasks')[op.id] = { ...t, lane_id: op.lane_id, position, updated_at: now }
      return
    }
    case 'ArchiveTask':
    case 'RestoreTask': {
      const t = snap.tasks[op.id]
      if (t !== undefined) own(snap, 'tasks')[op.id] = { ...t, archived_at: op.type === 'ArchiveTask' ? now : null }
      return
    }
    case 'DeleteTask':
      deleteTask(snap, op.id)
      return
    case 'CreateProject': {
      const p = op.project
      // A member who makes a private project manages it, as the server makes it (the owner and
      // admins manage every project); until the server's row is here too, this one shows, or the
      // project would hide. (Not in ob-client, whose app found projects by id; the web app finds
      // them by key, and so does a person.)
      const role = snap.people[snap.me]?.role
      const row = snap.project_members.some((m) => m.project_id === p.id && m.user_id === snap.me)
      if (p.visibility === 'private' && role !== 'owner' && role !== 'admin' && !row) {
        setProjectMember(snap, { project_id: p.id, user_id: snap.me, role: 'manager' })
      }
      // Its event can come before the server's answer: then the server's record shows.
      if (p.id in snap.projects) return
      own(snap, 'projects')[p.id] = {
        id: p.id,
        key: trim(p.key) === '' ? suggestedKey(p.name) : trim(p.key).toUpperCase(),
        name: trim(p.name),
        notes: '',
        icon: DEFAULT_PROJECT_ICON,
        color: p.color,
        // The server's: no colors, Auto, the default intensity.
        theme: { colors: [], mode: 'auto', intensity: DEFAULT_THEME_INTENSITY, grain: 0 },
        visibility: p.visibility,
        position: last(Object.values(snap.projects).map((x) => x.position)),
        created_at: now,
        archived_at: null,
      }
      return
    }
    case 'UpdateProject': {
      const p = snap.projects[op.id]
      if (p === undefined) return
      const patch = op.patch
      const next = { ...p }
      if (patch.name !== undefined) next.name = trim(patch.name)
      const key = patch.key === undefined ? null : normalizedKey(patch.key)
      if (key !== null) next.key = key
      if (patch.notes !== undefined) next.notes = patch.notes
      const icon = patch.icon === undefined ? null : normalizedIcon(patch.icon)
      if (icon !== null) next.icon = icon
      const color = patch.color === undefined ? '' : trim(patch.color)
      if (color !== '') next.color = color
      const colors = patch.theme === undefined ? null : normalizedThemeColors(patch.theme.colors)
      if (patch.theme !== undefined && colors !== null) {
        const clamp = (n: number) => Math.min(Math.max(n, 0), 100)
        const { mode, intensity, grain } = patch.theme
        next.theme = { colors, mode, intensity: clamp(intensity), grain: clamp(grain) }
      }
      if (patch.visibility !== undefined) next.visibility = patch.visibility
      own(snap, 'projects')[op.id] = next
      return
    }
    case 'ArchiveProject':
    case 'UnarchiveProject': {
      const p = snap.projects[op.id]
      if (p !== undefined) {
        own(snap, 'projects')[op.id] = { ...p, archived_at: op.type === 'ArchiveProject' ? now : null }
      }
      return
    }
    case 'MoveProject': {
      const p = snap.projects[op.id]
      if (p === undefined) return
      const list = sorted(Object.values(snap.projects).filter((x) => x.id !== op.id))
      own(snap, 'projects')[op.id] = { ...p, position: placeOrTop(list, op.after, op.before) }
      return
    }
    case 'DeleteProject':
      removeProject(snap, op.id)
      return
    case 'CreateLabel': {
      const mine = Object.values(snap.labels).filter((l) => l.project_id === op.project_id)
      own(snap, 'labels')[op.id] = {
        id: op.id,
        project_id: op.project_id,
        name: trim(op.name),
        color: op.color,
        position: last(mine.map((l) => l.position)),
      }
      return
    }
    case 'UpdateLabel': {
      const l = snap.labels[op.id]
      if (l !== undefined) own(snap, 'labels')[op.id] = { ...l, name: trim(op.name), color: op.color }
      return
    }
    case 'DeleteLabel':
      deleteLabel(snap, op.id)
      return
    case 'CreateModule': {
      const mine = Object.values(snap.modules).filter((m) => m.project_id === op.project_id)
      own(snap, 'modules')[op.id] = {
        id: op.id,
        project_id: op.project_id,
        name: trim(op.name),
        description: op.description,
        position: last(mine.map((m) => m.position)),
      }
      return
    }
    case 'UpdateModule': {
      const m = snap.modules[op.id]
      if (m !== undefined) own(snap, 'modules')[op.id] = { ...m, name: trim(op.name), description: op.description }
      return
    }
    case 'DeleteModule':
      deleteModule(snap, op.id)
      return
    case 'Pin': {
      if (Object.values(snap.pins).some((p) => p.item_id === op.item_id)) return
      const mine = Object.values(snap.pins).filter((p) => p.project_id === op.project_id)
      // The server makes the pin's id; this stand-in goes when its event arrives.
      const id = standInPinId(op.item_id)
      own(snap, 'pins')[id] = {
        id,
        project_id: op.project_id,
        kind: op.kind,
        item_id: op.item_id,
        position: last(mine.map((p) => p.position)),
      }
      return
    }
    case 'Unpin':
      if (op.pin_id in snap.pins) delete own(snap, 'pins')[op.pin_id]
      return
    case 'MovePin': {
      const pin = snap.pins[op.pin_id]
      if (pin === undefined) return
      const list = sorted(Object.values(snap.pins).filter((p) => p.project_id === pin.project_id && p.id !== op.pin_id))
      own(snap, 'pins')[op.pin_id] = { ...pin, position: placeOrTop(list, op.after, op.before) }
      return
    }
    case 'SetRole': {
      const p = snap.people[op.user]
      if (p !== undefined) own(snap, 'people')[op.user] = { ...p, role: op.role }
      // A guest can't be a manager: their manager rows become editor rows.
      if (op.role === 'guest' && snap.project_members.some((m) => m.user_id === op.user && m.role === 'manager')) {
        snap.project_members = snap.project_members.map((m) =>
          m.user_id === op.user && m.role === 'manager' ? { ...m, role: 'editor' } : m,
        )
      }
      unassignWhereCannotEdit(snap, op.user, now)
      return
    }
    case 'Deactivate':
    case 'Reactivate': {
      const p = snap.people[op.user]
      if (p !== undefined) own(snap, 'people')[op.user] = { ...p, deactivated: op.type === 'Deactivate' }
      if (op.type === 'Deactivate') unassignOpen(snap, op.user, null, now)
      return
    }
    case 'SetProjectMember':
      setProjectMember(snap, { project_id: op.project_id, user_id: op.user, role: op.role })
      unassignWhereCannotEdit(snap, op.user, now)
      return
    case 'RemoveProjectMember':
      snap.project_members = snap.project_members.filter(
        (m) => !(m.project_id === op.project_id && m.user_id === op.user),
      )
      unassignWhereCannotEdit(snap, op.user, now)
      return
    case 'Rename': {
      const p = snap.people[snap.me]
      if (p !== undefined) own(snap, 'people')[snap.me] = { ...p, name: trim(op.name) }
      return
    }
    case 'RevokeInvite': {
      const i = snap.invites[op.id]
      if (i !== undefined && i.revoked_at === null) own(snap, 'invites')[op.id] = { ...i, revoked_at: now }
      return
    }
    // Posting reads the channel; the message itself shows in the channel's messages.
    case 'PostMessage': {
      const read = snap.reads[op.channel_id]
      if (read !== undefined) {
        own(snap, 'reads')[op.channel_id] = {
          ...read,
          last_read_seq: read.newest_seq,
          unread: 0,
          mentions: [],
          deleted: [],
        }
      }
      return
    }
    case 'EditMessage':
    case 'DeleteMessage':
      return
    case 'MarkRead': {
      const read = snap.reads[op.channel_id]
      if (read === undefined) return
      const mark = Math.max(read.last_read_seq, Math.min(op.seq, read.newest_seq))
      own(snap, 'reads')[op.channel_id] = {
        ...read,
        last_read_seq: mark,
        unread: mark >= read.newest_seq ? 0 : read.unread,
        mentions: read.mentions.filter((s) => s > mark),
        deleted: read.deleted.filter((s) => s > mark),
      }
      return
    }
    case 'CreateChannel': {
      const c = op.channel
      const name = channelName(c.name)
      const channel: ChannelRecord = {
        id: c.id,
        kind: c.kind,
        name: name instanceof Invalid ? trim(c.name).toLowerCase() : name,
        topic: trim(c.topic),
        project_id: null,
        created_by: snap.me,
        created_at: now,
      }
      const people = c.kind === 'private' ? [snap.me, ...c.members.filter((m) => m !== snap.me)] : []
      addChannel(snap, channel, people)
      return
    }
    case 'UpdateChannel': {
      const c = snap.channels[op.id]
      if (c === undefined) return
      const name = channelName(op.name)
      own(snap, 'channels')[op.id] = { ...c, name: name instanceof Invalid ? c.name : name, topic: trim(op.topic) }
      return
    }
    case 'OpenDm': {
      if (dmWith(snap, op.user) !== undefined) return
      const channel: ChannelRecord = {
        id: op.id,
        kind: 'dm',
        name: '',
        topic: '',
        project_id: null,
        created_by: snap.me,
        created_at: now,
      }
      addChannel(snap, channel, [snap.me, op.user])
      return
    }
    case 'AddChannelMember': {
      const there = snap.channel_members.some((m) => m.channel_id === op.channel_id && m.user_id === op.user)
      if (op.channel_id in snap.channels && !there) {
        snap.channel_members = snap.channel_members
          .concat({ channel_id: op.channel_id, user_id: op.user })
          .sort(compareChannelMembers)
      }
      return
    }
    case 'RemoveChannelMember':
      if (op.user === snap.me) {
        if (op.channel_id in snap.channels) delete own(snap, 'channels')[op.channel_id]
        snap.channel_members = snap.channel_members.filter((m) => m.channel_id !== op.channel_id)
        if (op.channel_id in snap.reads) delete own(snap, 'reads')[op.channel_id]
      } else {
        snap.channel_members = snap.channel_members.filter(
          (m) => !(m.channel_id === op.channel_id && m.user_id === op.user),
        )
      }
      return
    case 'CreateDoc': {
      const d = op.doc
      if (Object.hasOwn(snap.docs, d.id)) return
      const position = placeDoc(snap, d.project_id, d.parent_id, d.id, null, null)
      const title = docTitle(d.title)
      own(snap, 'docs')[d.id] = {
        id: d.id,
        project_id: d.project_id,
        parent_id: d.parent_id,
        title: title instanceof Invalid ? UNTITLED : title,
        content: d.content.replaceAll('\r\n', '\n'),
        version: 1,
        position,
        archived_at: null,
        created_by: snap.me,
        created_at: now,
        updated_by: snap.me,
        updated_at: now,
      }
      return
    }
    case 'RenameDoc': {
      const d = docIn(snap, op.id)
      const title = docTitle(op.title)
      if (d !== undefined && !(title instanceof Invalid)) own(snap, 'docs')[op.id] = { ...d, title }
      return
    }
    case 'MoveDoc': {
      const d = docIn(snap, op.id)
      if (d === undefined) return
      const position = placeDoc(snap, d.project_id, op.parent_id, op.id, op.after, op.before)
      own(snap, 'docs')[op.id] = { ...d, parent_id: op.parent_id, position }
      return
    }
    case 'ArchiveDoc':
      for (const page of subtree(snap.docs, op.id)) {
        const d = docIn(snap, page)
        if (d === undefined || d.archived_at !== null) continue
        own(snap, 'docs')[page] = { ...d, archived_at: now }
        if (Object.hasOwn(snap.leases, page)) delete own(snap, 'leases')[page]
      }
      return
    case 'RestoreDoc': {
      const when = docIn(snap, op.id)?.archived_at ?? null
      if (when === null) return
      // The pages archived with it come back with it.
      for (const page of subtree(snap.docs, op.id)) {
        const d = docIn(snap, page)
        if (d !== undefined && d.archived_at !== null && compareTimes(d.archived_at, when) === 0) {
          own(snap, 'docs')[page] = { ...d, archived_at: null }
        }
      }
      // Under a page that is gone or still archived, it goes to the top of its place.
      const d = docIn(snap, op.id)!
      if (d.parent_id === null) return
      const parent = docIn(snap, d.parent_id)
      if (parent === undefined || parent.archived_at !== null) {
        const position = placeDoc(snap, d.project_id, null, op.id, null, null)
        own(snap, 'docs')[op.id] = { ...d, parent_id: null, position }
      }
      return
    }
    case 'SaveDoc': {
      const d = docIn(snap, op.id)
      if (d === undefined || d.version !== op.base_version) return
      const content = op.content.replaceAll('\r\n', '\n')
      if (d.content !== content) {
        own(snap, 'docs')[op.id] = { ...d, content, version: d.version + 1, updated_by: snap.me, updated_at: now }
      }
      return
    }
    case 'RestoreRevision': {
      const d = docIn(snap, op.id)
      if (d === undefined || d.version !== op.base_version) return
      own(snap, 'docs')[op.id] = {
        ...d,
        content: op.content,
        version: d.version + 1,
        updated_by: snap.me,
        updated_at: now,
      }
      return
    }
  }
}

/** The page with this id, if the snapshot has it. */
function docIn(snap: Snapshot, id: string): DocRecord | undefined {
  return Object.hasOwn(snap.docs, id) ? snap.docs[id] : undefined
}

/** The position a page gets among the live pages under `parent` in its place: after `after`,
 * before `before`, or at the end. A neighbour that is gone means the end. */
function placeDoc(
  snap: Snapshot,
  project: string | null,
  parent: string | null,
  page: string,
  after: string | null,
  before: string | null,
): string {
  const list = siblings(snap.docs, project, parent).filter(([id]) => id !== page)
  try {
    return place(list, after, before, false)
  } catch {
    try {
      return place(list, null, null, false)
    } catch {
      return '~'
    }
  }
}

/** A channel with its people (for a private channel or a direct message), read. */
function addChannel(snap: Snapshot, channel: ChannelRecord, people: readonly string[]): void {
  const id = channel.id
  snap.channel_members = snap.channel_members
    .filter((m) => m.channel_id !== id)
    .concat(people.map((user_id) => ({ channel_id: id, user_id })))
    .sort(compareChannelMembers)
  if (!(id in snap.reads)) own(snap, 'reads')[id] = newReadState(id)
  own(snap, 'channels')[id] = channel
}

/** Rust's order of channel member rows: by channel, then person. */
function compareChannelMembers(
  a: { channel_id: string; user_id: string },
  b: { channel_id: string; user_id: string },
): number {
  return compareAscii(a.channel_id, b.channel_id) || compareAscii(a.user_id, b.user_id)
}

/** Takes `user` off their open work items (not done, not archived), in `project` or everywhere. */
function unassignOpen(snap: Snapshot, user: string, project: string | null, now: string): void {
  const done = new Set(Object.values(snap.lanes).filter((l) => l.status === 'done').map((l) => l.id))
  for (const t of Object.values(snap.tasks)) {
    if (
      t.assignee_id === user &&
      (project === null || t.project_id === project) &&
      !done.has(t.lane_id) &&
      t.archived_at === null
    ) {
      own(snap, 'tasks')[t.id] = { ...t, assignee_id: null, updated_at: now }
    }
  }
}

/** Someone who can no longer edit a project can't stay assigned there. */
function unassignWhereCannotEdit(snap: Snapshot, user: string, now: string): void {
  for (const project of Object.keys(snap.projects)) {
    if (lastingLevelOf(snap, user, project) < Level.Edit) unassignOpen(snap, user, project, now)
  }
}

/** Records in their order: by position, then id (Rust sorts what it reads in id order, keeping
 * that order among equal positions). As [id, position] pairs for `place`. */
function sorted(records: readonly { id: string; position: string }[]): [string, string][] {
  return records
    .map((r) => [r.id, r.position] as [string, string])
    .sort((a, b) => compareAscii(a[1], b[1]) || compareAscii(a[0], b[0]))
}

/** The position a work item gets in `lane`: after `after`, before `before`, or at the top (`top`)
 * or bottom, among the lane's other items that are not archived. A neighbour that is gone means
 * the same as no neighbour. */
export function placeInLane(
  snap: Snapshot,
  lane: string,
  task: string,
  after: string | null,
  before: string | null,
  top: boolean,
): string {
  const others = Object.values(snap.tasks).filter((t) => t.lane_id === lane && t.id !== task && t.archived_at === null)
  const list = sorted(others)
  try {
    return place(list, after, before, top)
  } catch {
    try {
      return place(list, null, null, top)
    } catch {
      return '0'
    }
  }
}

/** The position after `after` or before `before` in a sorted list, or at its top; a neighbour
 * that is gone means the top (projects and pins, as the server places them). */
function placeOrTop(list: readonly (readonly [string, string])[], after: string | null, before: string | null): string {
  try {
    return place(list, after, before, true)
  } catch {
    try {
      return place(list, null, null, true)
    } catch {
      return '0'
    }
  }
}
