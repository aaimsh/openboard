// The invite dialog's rules (M3's InviteForm, with its tests ported from views/invite.rs) and the
// Invites screen's rows.
import { describe, expect, it } from 'vitest'
import {
  GUEST_NEEDS_A_PROJECT,
  inviteCall,
  inviteName,
  inviteRoles,
  inviteRows,
  newInvite,
  pick,
  roleIn,
  setRole,
  toggle,
  USES,
} from './invite'
import { MEMBER, OWNER, person, project, SECRET, T0, t0, uid, WEB, world } from './state/fixtures'
import { timeAt } from './state/time'
import type { InviteRecord } from './types/InviteRecord'
import type { Snapshot } from './types/Snapshot'

const ACTIVE = [uid(100), uid(200)]
const ADMIN = 5
const OLD = 300
const DAY = 86_400_000

describe('the invite dialog', () => {
  it('a guest invite needs a project', () => {
    const f = newInvite()
    expect(inviteCall(f, ACTIVE)).toEqual({ error: GUEST_NEEDS_A_PROJECT })
    setRole(f, 'member')
    expect(inviteCall(f, ACTIVE), 'a member sees open projects anyway').toEqual({
      call: { type: 'CreateInvite', role: 'member', projects: [], max_uses: 1 },
    })
  })

  it('projects go with their role, in the sidebar’s order', () => {
    const f = newInvite()
    pick(f, uid(200), 'viewer')
    toggle(f, uid(100))
    f.maxUses = 25
    expect(inviteCall(f, ACTIVE)).toEqual({
      call: {
        type: 'CreateInvite',
        role: 'guest',
        projects: [
          { project_id: uid(100), role: 'editor' },
          { project_id: uid(200), role: 'viewer' },
        ],
        max_uses: 25,
      },
    })
    toggle(f, uid(100))
    expect(f.chosen[uid(100)], 'ticking again leaves it out').toBeFalsy()
    // A project that is no longer active (archived, deleted) is left out.
    expect(inviteCall(f, [uid(100)])).toEqual({ error: GUEST_NEEDS_A_PROJECT })
  })

  it('a guest is never a manager', () => {
    const f = newInvite()
    pick(f, uid(100), 'manager')
    expect(Object.values(f.chosen).some(Boolean), 'a guest can’t be picked as manager').toBe(false)
    setRole(f, 'member')
    pick(f, uid(100), 'manager')
    expect(roleIn(f, uid(100))).toBe('manager')
    setRole(f, 'guest')
    expect(roleIn(f, uid(100)), 'turning the invite into a guest one makes managers editors').toBe('editor')
  })

  it('starts as a guest invite used once, every project an editor', () => {
    const f = newInvite()
    expect(f.role).toBe('guest')
    expect(f.maxUses).toBe(1)
    expect(roleIn(f, uid(100))).toBe('editor')
    expect(USES.map((u) => [u.uses, u.text])).toEqual([
      [1, 'once'],
      [5, '5 times'],
      [25, '25 times'],
    ])
  })

  it('offers admin only to the owner', () => {
    const owner = world(OWNER)
    const admin = world(OWNER)
    admin.people[uid(ADMIN)] = person(ADMIN, 'Ada Admin', 'admin')
    admin.me = uid(ADMIN)
    expect(inviteRoles(owner)).toEqual([
      { role: 'member', text: 'Member: sees every open project and public channel' },
      { role: 'admin', text: 'Admin: manages people and every project' },
      { role: 'guest', text: 'Guest: sees only the projects chosen below' },
    ])
    expect(inviteRoles(admin).map((r) => r.role)).toEqual(['member', 'guest'])
  })
})

/** An invite made a day before t0, working for a week. */
function invite(n: number, fields: Partial<InviteRecord> = {}): InviteRecord {
  return {
    id: uid(n),
    role: 'guest',
    projects: [],
    created_by: uid(OWNER),
    created_at: timeAt(T0 - DAY),
    expires_at: timeAt(T0 + 6 * DAY),
    max_uses: 5,
    uses: 0,
    revoked_at: null,
    ...fields,
  }
}

function invites(): Snapshot {
  const s = world(OWNER)
  // Moved below SEC in the sidebar: its id still comes first.
  s.projects[uid(WEB)] = { ...s.projects[uid(WEB)]!, position: 'c' }
  s.projects[uid(OLD)] = { ...project(OLD, 'OLD', 'Old site', 'open', 'd'), archived_at: '2026-12-01T00:00:00Z' }
  s.invites[uid(901)] = invite(901, {
    // Ordered by project id, as the server sends them.
    projects: [
      { project_id: uid(WEB), role: 'viewer' },
      { project_id: uid(SECRET), role: 'editor' },
      { project_id: uid(OLD), role: 'editor' },
      { project_id: uid(999), role: 'editor' },
    ],
    uses: 2,
  })
  s.invites[uid(902)] = invite(902, { role: 'member', created_by: uid(MEMBER), created_at: t0, max_uses: 1 })
  s.invites[uid(903)] = invite(903, { revoked_at: t0 })
  s.invites[uid(904)] = invite(904, { expires_at: t0 })
  s.invites[uid(905)] = invite(905, { uses: 5 })
  return s
}

describe('the Invites screen', () => {
  it('lists the invites that still work, newest first', () => {
    expect(inviteRows(invites(), t0).map((r) => r.invite.id)).toEqual([uid(902), uid(901)])
  })

  it('shows each project’s key and role in the sidebar’s order, leaving out projects that are gone', () => {
    const [, first] = inviteRows(invites(), t0)
    // WEB comes after SEC in the sidebar; the archived OLD after both.
    expect(first!.projects).toEqual([
      { key: 'SEC', role: 'editor' },
      { key: 'WEB', role: 'viewer' },
      { key: 'OLD', role: 'editor' },
    ])
    const [made] = inviteRows(invites(), t0)
    expect(made!.projects, 'a member invite with no projects').toEqual([])
  })

  it('says who made it, when it stops working and how often it was used', () => {
    const [member, guest] = inviteRows(invites(), t0)
    expect(member!.by?.name).toBe('Omar Member')
    expect(guest!.by?.name).toBe('Maya Owner')
    expect(guest!.uses).toBe('2/5')
    expect(member!.uses).toBe('0/1')
    // Six days after t0 (Dec 5, 09:00 UTC) is Dec 11 wherever the day still has it.
    expect(guest!.expires).toBe('Dec 11')
  })

  it('names each invite for its Revoke button', () => {
    const [member, guest] = inviteRows(invites(), t0)
    expect(inviteName(guest!)).toBe('guest invite to SEC, WEB, OLD from Maya Owner')
    expect(inviteName(member!)).toBe('member invite from Omar Member')
    expect(inviteName({ ...member!, by: undefined })).toBe('member invite')
  })
})
