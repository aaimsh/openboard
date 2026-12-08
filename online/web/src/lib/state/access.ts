// The one access rule (ob_shared::access), as the server applies it. Checked against the Rust
// rule on every combination (tests/spec/access.json).
import type { ChannelKind } from '../types/ChannelKind'
import type { ProjectRole } from '../types/ProjectRole'
import type { Visibility } from '../types/Visibility'
import type { WorkspaceRole } from '../types/WorkspaceRole'
import { CHANNEL_KINDS, VISIBILITIES, WORKSPACE_ROLES } from './model'

/** What someone may do in a project. Ordered: each level includes the ones below it. */
export const Level = { None: 0, View: 1, Edit: 2, Manage: 3 } as const
export type Level = (typeof Level)[keyof typeof Level]

const NAMES = ['none', 'view', 'edit', 'manage'] as const
export type LevelName = (typeof NAMES)[number]

export function levelName(level: Level): LevelName {
  return NAMES[level]
}

export function parseLevel(name: string): Level {
  const level = NAMES.indexOf(name as LevelName)
  if (level < 0) throw new Error(`'${name}' is not a level`)
  return level as Level
}

/** The person's side: their workspace role, whether they are deactivated, and their row in the
 * project's member list, if any. */
export interface Person {
  role: WorkspaceRole
  deactivated: boolean
  projectRole: ProjectRole | null
}

/** The project's side. */
export interface ProjectFacts {
  visibility: Visibility
  archived: boolean
}

export function projectLevel(person: Person, project: ProjectFacts): Level {
  if (person.deactivated) return Level.None
  let level: Level
  if (person.role === 'owner' || person.role === 'admin') level = Level.Manage
  else if (person.projectRole === 'manager') level = Level.Manage
  else if (person.projectRole === 'editor') level = Level.Edit
  else if (person.projectRole === 'viewer') level = Level.View
  else if (person.role === 'member') level = project.visibility === 'open' ? Level.Edit : Level.None
  else level = Level.None
  // An archived project caps edit at view; managers keep manage to unarchive it.
  return project.archived && level === Level.Edit ? Level.View : level
}

/** A guest can't be a project manager: the reason, or null when the role is fine. */
export function checkProjectRole(role: WorkspaceRole, projectRole: ProjectRole): string | null {
  return role === 'guest' && projectRole === 'manager' ? 'A guest can be an editor or a viewer, not a manager.' : null
}

/** A channel, from one person's side. */
export interface ChannelFacts {
  kind: ChannelKind
  /** In it: private channels and direct messages keep member rows. */
  member: boolean
  /** Their level on its project (project channels). */
  projectLevel: Level
}

/** Who sees a channel. Public: the owner, admins and members, not guests. A project's channel:
 * whoever sees the project. Private channels and direct messages: the people in them, whatever
 * their role. Deactivated people see none. */
export function channelVisible(role: WorkspaceRole, deactivated: boolean, channel: ChannelFacts): boolean {
  if (deactivated) return false
  switch (channel.kind) {
    case 'public':
      return role !== 'guest'
    case 'project':
      return channel.projectLevel !== Level.None
    case 'private':
    case 'dm':
      return channel.member
  }
}

/** Posting needs sight of the channel; an archived project's channel is read-only. */
export function canPost(visible: boolean, kind: ChannelKind, projectArchived: boolean): boolean {
  return visible && !(kind === 'project' && projectArchived)
}

/** Guests can't create channels; the owner, admins and members can. */
export function canCreateChannel(role: WorkspaceRole): boolean {
  return role !== 'guest'
}

/** A page, from one person's side. */
export interface DocFacts {
  /** Their level on its project; null for a workspace page. */
  project: Level | null
  projectArchived: boolean
  archived: boolean
}

/** What someone may do with a page: nothing (it's hidden), read it, or edit it. */
export function docLevel(role: WorkspaceRole, deactivated: boolean, doc: DocFacts): Level {
  if (deactivated) return Level.None
  let level: Level
  if (doc.project === null) level = role === 'guest' ? Level.None : Level.Edit
  else level = Math.min(doc.project, Level.Edit) as Level
  return doc.archived || doc.projectArchived ? (Math.min(level, Level.View) as Level) : level
}

/** Guests can't make workspace pages; the owner, admins and members can. */
export function canCreateWorkspaceDoc(role: WorkspaceRole): boolean {
  return role !== 'guest'
}

const LEVELS: readonly Level[] = [Level.None, Level.View, Level.Edit, Level.Manage]

/** Every combination the project matrix covers, in the Rust rule's order. */
export function allCombinations(): [Person, ProjectFacts][] {
  const out: [Person, ProjectFacts][] = []
  for (const role of WORKSPACE_ROLES) {
    for (const deactivated of [false, true]) {
      for (const projectRole of [null, 'manager', 'editor', 'viewer'] as const) {
        for (const visibility of VISIBILITIES) {
          for (const archived of [false, true]) out.push([{ role, deactivated, projectRole }, { visibility, archived }])
        }
      }
    }
  }
  return out
}

/** Every channel combination, in the Rust rule's order. */
export function allChannelCombinations(): [WorkspaceRole, boolean, ChannelFacts][] {
  const out: [WorkspaceRole, boolean, ChannelFacts][] = []
  for (const role of WORKSPACE_ROLES) {
    for (const deactivated of [false, true]) {
      for (const kind of CHANNEL_KINDS) {
        for (const member of [false, true]) {
          for (const projectLevel of LEVELS) out.push([role, deactivated, { kind, member, projectLevel }])
        }
      }
    }
  }
  return out
}

/** Every page combination, in the Rust rule's order. */
export function allDocCombinations(): [WorkspaceRole, boolean, DocFacts][] {
  const out: [WorkspaceRole, boolean, DocFacts][] = []
  for (const role of WORKSPACE_ROLES) {
    for (const deactivated of [false, true]) {
      for (const project of [null, ...LEVELS]) {
        for (const projectArchived of [false, true]) {
          for (const archived of [false, true]) out.push([role, deactivated, { project, projectArchived, archived }])
        }
      }
    }
  }
  return out
}
