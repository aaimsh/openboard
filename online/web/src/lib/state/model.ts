// The records' enums in the order Rust declares them (which is how it orders them), how people
// see them, and the defaults the server uses (ob_shared::model).
import type { ChannelKind } from '../types/ChannelKind'
import type { PinKind } from '../types/PinKind'
import type { Priority } from '../types/Priority'
import type { ProjectRole } from '../types/ProjectRole'
import type { TaskKind } from '../types/TaskKind'
import type { TaskStatus } from '../types/TaskStatus'
import type { ThemeMode } from '../types/ThemeMode'
import type { Visibility } from '../types/Visibility'
import type { WorkspaceRole } from '../types/WorkspaceRole'

export const TASK_STATUSES: readonly TaskStatus[] = ['backlog', 'todo', 'doing', 'done']
export const PRIORITIES: readonly Priority[] = ['none', 'low', 'medium', 'high', 'urgent']
export const TASK_KINDS: readonly TaskKind[] = ['task', 'bug', 'feature', 'improvement']
export const THEME_MODES: readonly ThemeMode[] = ['auto', 'light', 'dark']
export const VISIBILITIES: readonly Visibility[] = ['open', 'private']
export const WORKSPACE_ROLES: readonly WorkspaceRole[] = ['owner', 'admin', 'member', 'guest']
export const PROJECT_ROLES: readonly ProjectRole[] = ['manager', 'editor', 'viewer']
export const PIN_KINDS: readonly PinKind[] = ['task', 'module']
export const CHANNEL_KINDS: readonly ChannelKind[] = ['public', 'private', 'project', 'dm']

export const STATUS_TITLES: Readonly<Record<TaskStatus, string>> = {
  backlog: 'Backlog',
  todo: 'To Do',
  doing: 'In Progress',
  done: 'Done',
}
export const PRIORITY_TITLES: Readonly<Record<Priority, string>> = {
  none: 'No priority',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  urgent: 'Urgent',
}
export const KIND_TITLES: Readonly<Record<TaskKind, string>> = {
  task: 'Task',
  bug: 'Bug',
  feature: 'Feature',
  improvement: 'Improvement',
}
export const VISIBILITY_TITLES: Readonly<Record<Visibility, string>> = { open: 'Open', private: 'Private' }
export const ROLE_TITLES: Readonly<Record<WorkspaceRole, string>> = {
  owner: 'Owner',
  admin: 'Admin',
  member: 'Member',
  guest: 'Guest',
}
export const PROJECT_ROLE_TITLES: Readonly<Record<ProjectRole, string>> = {
  manager: 'Manager',
  editor: 'Editor',
  viewer: 'Viewer',
}

/** Owner and admin: invites, reset links, audit, import, and manage on every project. */
export function isStaff(role: WorkspaceRole): boolean {
  return role === 'owner' || role === 'admin'
}

export const PROJECT_COLORS = ['indigo', 'blue', 'teal', 'green', 'orange', 'pink', 'purple', 'red'] as const
export const DEFAULT_PROJECT_ICON = 'folder'
export const DEFAULT_THEME_INTENSITY = 50
export const MAX_THEME_COLORS = 3

/** The lanes a new project starts with, in order. */
export const DEFAULT_LANES: readonly (readonly [string, TaskStatus])[] = [
  ['Backlog', 'backlog'],
  ['To Do', 'todo'],
  ['In Progress', 'doing'],
  ['Done', 'done'],
]
