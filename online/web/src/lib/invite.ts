// Inviting people (M3's invite.rs and people.rs): the invite dialog's rules, and the Invites
// screen's rows. The dialog holds the new person's role, the projects they join with a role in
// each, and how many times the link works; "Create link" asks the server, and the link comes back
// once. A guest invite names at least one project: that is all a guest will see.
import { shortDate } from './shell'
import type { Call } from './state/calls'
import { myRole, openInvites, projects } from './state/query'
import { localDate } from './state/time'
import type { InviteRecord } from './types/InviteRecord'
import type { PersonRecord } from './types/PersonRecord'
import type { ProjectRole } from './types/ProjectRole'
import type { Snapshot } from './types/Snapshot'
import type { WorkspaceRole } from './types/WorkspaceRole'

/** How many times a link can be used: the prototype's choices. */
export const USES: readonly { uses: number; text: string }[] = [
  { uses: 1, text: 'once' },
  { uses: 5, text: '5 times' },
  { uses: 25, text: '25 times' },
]

export const GUEST_NEEDS_A_PROJECT = 'A guest invite needs at least one project. That is what the guest will see.'

/** The Role menu's choices, in the prototype's order and words: only the owner invites admins. */
export function inviteRoles(snap: Snapshot): { role: WorkspaceRole; text: string }[] {
  return [
    { role: 'member', text: 'Member: sees every open project and public channel' },
    ...(myRole(snap) === 'owner' ? [{ role: 'admin' as const, text: 'Admin: manages people and every project' }] : []),
    { role: 'guest', text: 'Guest: sees only the projects chosen below' },
  ]
}

/** What the dialog holds: plain state, so its rules are tested alone. */
export interface InviteForm {
  role: WorkspaceRole
  /** The projects ticked, by id. */
  chosen: Record<string, boolean>
  /** The role picked for each project (editor until changed). */
  roles: Record<string, ProjectRole>
  maxUses: number
}

/** A guest invite, used once: the prototype's defaults. */
export function newInvite(): InviteForm {
  return { role: 'guest', chosen: {}, roles: {}, maxUses: 1 }
}

export function roleIn(form: InviteForm, project: string): ProjectRole {
  return form.roles[project] ?? 'editor'
}

export function setRole(form: InviteForm, role: WorkspaceRole): void {
  form.role = role
  // A guest is never a project manager.
  if (role === 'guest') {
    for (const [project, r] of Object.entries(form.roles)) if (r === 'manager') form.roles[project] = 'editor'
  }
}

export function toggle(form: InviteForm, project: string): void {
  form.chosen[project] = !form.chosen[project]
}

/** Picking a role for a project picks the project too. */
export function pick(form: InviteForm, project: string, role: ProjectRole): void {
  if (form.role === 'guest' && role === 'manager') return
  form.roles[project] = role
  form.chosen[project] = true
}

/** The invite as the server gets it, naming only `active` projects in their order, or why it
 * can't be made. */
export function inviteCall(form: InviteForm, active: readonly string[]): { call: Call } | { error: string } {
  const chosen = active
    .filter((p) => form.chosen[p] === true)
    .map((p) => ({ project_id: p, role: roleIn(form, p) }))
  if (form.role === 'guest' && chosen.length === 0) return { error: GUEST_NEEDS_A_PROJECT }
  return { call: { type: 'CreateInvite', role: form.role, projects: chosen, max_uses: form.maxUses } }
}

export interface InviteRow {
  invite: InviteRecord
  /** Each project's key and the role there, in the sidebar's order (projects that are gone left
   * out). */
  projects: { key: string; role: ProjectRole }[]
  /** Who made it. */
  by: PersonRecord | undefined
  /** When it stops working, on this browser's calendar: "Dec 11". */
  expires: string
  /** "2/5": used twice of five. */
  uses: string
}

/** The Invites screen's rows: the links that still work at `now`, newest first. */
export function inviteRows(snap: Snapshot, now: string): InviteRow[] {
  const order = projects(snap).flat()
  return openInvites(snap, now).map((invite) => ({
    invite,
    projects: order.flatMap((p) => {
      const role = invite.projects.find((ip) => ip.project_id === p.id)?.role
      return role === undefined ? [] : [{ key: p.key, role }]
    }),
    by: snap.people[invite.created_by],
    expires: shortDate(localDate(new Date(invite.expires_at))),
    uses: `${invite.uses}/${invite.max_uses}`,
  }))
}

/** An invite in words, for its Revoke button: "guest invite to WEB, SEC from Maya Chen". */
export function inviteName(row: InviteRow): string {
  const to = row.projects.length === 0 ? '' : ` to ${row.projects.map((p) => p.key).join(', ')}`
  const from = row.by === undefined ? '' : ` from ${row.by.name}`
  return `${row.invite.role} invite${to}${from}`
}

/** Under the Invites table. */
export const INVITES_NOTE =
  'Each link is shown once, when it is made: the server keeps only a hash of it. If a link is lost, ' +
  'revoke it and make a new one.'
