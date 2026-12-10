// The owner's and admins' screens (M3's people.rs): who sees them, and how each row of Members
// reads: whether the person can be changed there, to which roles, and which projects they see.
import { members, myRole, projectsOf } from './state/query'
import type { PersonRecord } from './types/PersonRecord'
import type { Snapshot } from './types/Snapshot'
import type { WorkspaceRole } from './types/WorkspaceRole'

/** Members, Invites and the Audit log are the owner's and the admins'. */
export function isStaff(snap: Snapshot): boolean {
  const role = myRole(snap)
  return role === 'owner' || role === 'admin'
}

/** The roles the Role menu offers, in its order. Nobody is made owner here. */
export const ROLE_CHOICES: readonly WorkspaceRole[] = ['admin', 'member', 'guest']

export interface MemberRow {
  person: PersonRecord
  /** Nobody changes their own account here, and admins never change the owner: the row shows the
   * role, and no buttons. */
  locked: boolean
  /** The Role menu's choices, and whether each can be picked: only the owner makes admins. */
  roles: { role: WorkspaceRole; enabled: boolean }[]
  /** The keys of the projects they can see (not archived), in the sidebar's order, or "—". */
  projects: string
}

/** Members' rows: everyone this person can see, by name. */
export function memberRows(snap: Snapshot): MemberRow[] {
  const owner = myRole(snap) === 'owner'
  return members(snap).map((person) => {
    const keys = projectsOf(snap, person.id).map((p) => p.key)
    return {
      person,
      locked: person.role === 'owner' || person.id === snap.me,
      roles: ROLE_CHOICES.map((role) => ({ role, enabled: role !== 'admin' || owner || person.role === 'admin' })),
      projects: keys.length === 0 ? '—' : keys.join(', '),
    }
  })
}

/** In place of the owner's buttons. */
export const OWNER_LOCKED = 'The owner can’t be changed by admins'

/** Under the table. */
export const MEMBERS_NOTE =
  'Changing someone to guest keeps only their project rows; open projects stop showing for them. ' +
  'Deactivating revokes their sessions, closes their connections and unassigns their open tasks. ' +
  'Their history and messages stay, shown as deactivated.'
