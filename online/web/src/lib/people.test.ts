// The Members screen's rules (M3's people.rs): who sees it, who can be changed there and to what,
// and which projects each person can see.
import { describe, expect, it } from 'vitest'
import { memberRows, isStaff, MEMBERS_NOTE, OWNER_LOCKED } from './people'
import { GUEST, MEMBER, OWNER, person, project, SECRET, uid, VIEWER, WEB, world } from './state/fixtures'
import type { Snapshot } from './types/Snapshot'
import type { WorkspaceRole } from './types/WorkspaceRole'

const ADMIN = 5
const ADMIN_TOO = 6
const NOWHERE = 7
const OLD = 300

/** The fixture workspace as `me` sees it, with two admins, a guest in no project, and an archived
 * open project. */
function team(me: number): Snapshot {
  const s = world(me)
  s.people[uid(ADMIN)] = person(ADMIN, 'Ada Admin', 'admin')
  s.people[uid(ADMIN_TOO)] = person(ADMIN_TOO, 'Adam Second', 'admin')
  s.people[uid(NOWHERE)] = person(NOWHERE, 'Nina Nowhere', 'guest')
  s.projects[uid(OLD)] = { ...project(OLD, 'OLD', 'Old site', 'open', 'c'), archived_at: '2026-12-01T00:00:00Z' }
  return s
}

function row(snap: Snapshot, n: number) {
  const found = memberRows(snap).find((r) => r.person.id === uid(n))
  if (found === undefined) throw new Error(`no row for ${n}`)
  return found
}

function choices(snap: Snapshot, n: number): [WorkspaceRole, boolean][] {
  return row(snap, n).roles.map((c) => [c.role, c.enabled])
}

describe('the Members screen', () => {
  it('is the owner’s and the admins’', () => {
    expect(isStaff(team(OWNER))).toBe(true)
    expect(isStaff(team(ADMIN))).toBe(true)
    expect(isStaff(team(MEMBER))).toBe(false)
    expect(isStaff(team(GUEST))).toBe(false)
    const lost = team(OWNER)
    lost.me = uid(99)
    expect(isStaff(lost), 'someone the snapshot does not hold').toBe(false)
  })

  it('lists everyone by name, deactivated people too', () => {
    const snap = team(OWNER)
    snap.people[uid(VIEWER)]!.deactivated = true
    expect(memberRows(snap).map((r) => r.person.name)).toEqual([
      'Ada Admin',
      'Adam Second',
      'Gus Guest',
      'Maya Owner',
      'Nina Nowhere',
      'Omar Member',
      'Vera Viewer',
    ])
  })

  it('locks the owner’s row and the person’s own', () => {
    const owner = team(OWNER)
    expect(row(owner, OWNER).locked, 'the owner, seen by the owner').toBe(true)
    expect(row(owner, ADMIN).locked).toBe(false)
    expect(row(owner, MEMBER).locked).toBe(false)
    const admin = team(ADMIN)
    expect(row(admin, OWNER).locked, 'admins never change the owner').toBe(true)
    expect(row(admin, ADMIN).locked, 'nobody changes their own account here').toBe(true)
    expect(row(admin, ADMIN_TOO).locked, 'another admin').toBe(false)
    expect(row(admin, GUEST).locked).toBe(false)
  })

  it('offers admin, member and guest; only the owner makes admins', () => {
    const owner = team(OWNER)
    expect(choices(owner, MEMBER)).toEqual([
      ['admin', true],
      ['member', true],
      ['guest', true],
    ])
    const admin = team(ADMIN)
    expect(choices(admin, MEMBER)).toEqual([
      ['admin', false],
      ['member', true],
      ['guest', true],
    ])
    expect(choices(admin, GUEST).map(([r, on]) => `${r} ${on}`)).toEqual(['admin false', 'member true', 'guest true'])
    expect(choices(admin, ADMIN_TOO), 'an admin stays one while their row is shown').toEqual([
      ['admin', true],
      ['member', true],
      ['guest', true],
    ])
  })

  it('names the projects each person can see, in the sidebar’s order, archived ones left out', () => {
    const snap = team(OWNER)
    expect(row(snap, ADMIN).projects, 'every project').toBe('WEB, SEC')
    expect(row(snap, MEMBER).projects, 'open projects').toBe('WEB')
    expect(row(snap, GUEST).projects, 'the projects they were added to').toBe('WEB')
    expect(row(snap, NOWHERE).projects, 'none').toBe('—')
    snap.projects[uid(SECRET)]!.position = 'a'
    snap.projects[uid(WEB)]!.position = 'b'
    expect(row(snap, OWNER).projects).toBe('SEC, WEB')
    snap.people[uid(GUEST)]!.deactivated = true
    expect(row(snap, GUEST).projects, 'a deactivated person sees nothing').toBe('—')
  })

  it('says what changing a role and deactivating do, in M3’s words', () => {
    expect(OWNER_LOCKED).toBe('The owner can’t be changed by admins')
    expect(MEMBERS_NOTE).toBe(
      'Changing someone to guest keeps only their project rows; open projects stop showing for them. ' +
        'Deactivating revokes their sessions, closes their connections and unassigns their open tasks. ' +
        'Their history and messages stay, shown as deactivated.',
    )
  })
})
