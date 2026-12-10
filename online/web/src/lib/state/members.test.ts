// People, roles, project access and invites in the client (ob-client's members_tests.rs): who may
// change what (checked before anything is sent, as the server will), how a change shows at once,
// what the Members, Invites, Audit log and access screens list, and when the page reloads.
import { describe, expect, it } from 'vitest'
import type { AuditEntry } from '../types/AuditEntry'
import type { InviteRecord } from '../types/InviteRecord'
import type { JsonValue } from '../types/serde_json/JsonValue'
import type { Snapshot } from '../types/Snapshot'
import type { WorkspaceRole } from '../types/WorkspaceRole'
import { Level } from './access'
import { auditText, callRequest, inviteLink, resetLink, type Call } from './calls'
import { event, GUEST, MEMBER, OWNER, person, SECRET, T0, t0, uid, VIEWER, WEB, world } from './fixtures'
import { request, type Op } from './ops'
import {
  accessRows,
  activeCount,
  addable,
  assignable,
  levelOf,
  me,
  members,
  openInvites,
  projectsOf,
  WHY_TEXT,
} from './query'
import { Store } from './store'
import { timeAt } from './time'

const ADMIN = 5
const DAY = 86_400_000

/** The fixture workspace with an admin, an invite, and the member assigned to two open items and
 * one done item. */
function workspace(me: number): Snapshot {
  const s = world(me)
  s.people[uid(ADMIN)] = person(ADMIN, 'Ada Admin', 'admin')
  for (const [task, who] of [
    [11, MEMBER],
    [12, MEMBER],
    [14, MEMBER],
    [13, GUEST],
  ] as const) {
    const t = s.tasks[uid(task)]
    if (t !== undefined) s.tasks[uid(task)] = { ...t, assignee_id: uid(who) }
  }
  const role = s.people[uid(me)]!.role
  if (role === 'owner' || role === 'admin') s.invites[uid(900)] = invite(900, 'guest', 0, null)
  return s
}

function invite(n: number, role: WorkspaceRole, uses: number, revoked: string | null): InviteRecord {
  return {
    id: uid(n),
    role,
    projects: [{ project_id: uid(WEB), role: 'viewer' }],
    created_by: uid(OWNER),
    created_at: timeAt(T0 - DAY),
    expires_at: timeAt(T0 + 6 * DAY),
    max_uses: 1,
    uses,
    revoked_at: revoked,
  }
}

function live(me: number): Store {
  const s = new Store()
  s.receive({ type: 'snapshot', snapshot: workspace(me) }, T0)
  s.receive({ type: 'status', conn: 'live' }, T0)
  return s
}

function shown(s: Store): Snapshot {
  return s.shown!
}

function role(s: Store, n: number): WorkspaceRole {
  return shown(s).people[uid(n)]!.role
}

function assignee(s: Store, task: number): string | null {
  return shown(s).tasks[uid(task)]!.assignee_id
}

/** Begins `op`; the test fails if it is refused. */
function begun(s: Store, op: Op): void {
  const cmd = s.begin(op, T0)
  if (typeof cmd === 'string') throw new Error(`refused: ${JSON.stringify(op)}`)
}

function refused(s: Store, op: Op, why?: string): void {
  expect(s.begin(op, T0), why ?? JSON.stringify(op)).toBe('not-allowed')
}

describe('people and access', () => {
  it('let the owner and admins change roles, shown at once', () => {
    let s = live(OWNER)
    begun(s, { type: 'SetRole', user: uid(MEMBER), role: 'admin' })
    expect(role(s, MEMBER)).toBe('admin')
    // Made a guest: manager rows become editor rows, and open projects without a row go, so
    // their work there is unassigned.
    s = live(OWNER)
    begun(s, { type: 'SetProjectMember', project_id: uid(WEB), user: uid(VIEWER), role: 'manager' })
    begun(s, { type: 'SetRole', user: uid(VIEWER), role: 'guest' })
    expect(shown(s).project_members.find((m) => m.user_id === uid(VIEWER))?.role).toBe('editor')
    begun(s, { type: 'SetRole', user: uid(MEMBER), role: 'guest' })
    expect(levelOf(shown(s), uid(MEMBER), uid(WEB))).toBe(Level.None)
    expect([assignee(s, 11), assignee(s, 12)], 'open items unassigned').toEqual([null, null])
    expect(assignee(s, 14), 'done items keep their assignee').toBe(uid(MEMBER))
  })

  it('let only the owner make admins, and nobody touch the owner or themselves', () => {
    const admin = live(ADMIN)
    refused(admin, { type: 'SetRole', user: uid(MEMBER), role: 'admin' })
    refused(admin, { type: 'SetRole', user: uid(OWNER), role: 'member' })
    refused(admin, { type: 'Deactivate', user: uid(OWNER) })
    refused(admin, { type: 'Deactivate', user: uid(ADMIN) })
    refused(admin, { type: 'SetRole', user: uid(MEMBER), role: 'owner' })
    begun(admin, { type: 'SetRole', user: uid(MEMBER), role: 'guest' })
    begun(admin, { type: 'Deactivate', user: uid(GUEST) })
    const owner = live(OWNER)
    refused(owner, { type: 'SetRole', user: uid(OWNER), role: 'admin' })
    refused(owner, { type: 'Deactivate', user: uid(OWNER) })
    begun(owner, { type: 'SetRole', user: uid(ADMIN), role: 'member' })
    for (const who of [MEMBER, GUEST]) {
      // The server sends invites to the owner and admins only; this one is here to be refused.
      const snap = workspace(who)
      snap.invites[uid(900)] = invite(900, 'guest', 0, null)
      const s = new Store()
      s.receive({ type: 'snapshot', snapshot: snap }, T0)
      s.receive({ type: 'status', conn: 'live' }, T0)
      refused(s, { type: 'SetRole', user: uid(VIEWER), role: 'guest' })
      refused(s, { type: 'Deactivate', user: uid(VIEWER) })
      refused(s, { type: 'RevokeInvite', id: uid(900) })
    }
  })

  it('unassign open work when someone is deactivated, and offer them again when reactivated', () => {
    const s = live(OWNER)
    begun(s, { type: 'Deactivate', user: uid(MEMBER) })
    expect(shown(s).people[uid(MEMBER)]!.deactivated).toBe(true)
    expect([assignee(s, 11), assignee(s, 12), assignee(s, 14)]).toEqual([null, null, uid(MEMBER)])
    expect(assignable(shown(s), uid(WEB)).some((p) => p.id === uid(MEMBER))).toBe(false)
    begun(s, { type: 'Reactivate', user: uid(MEMBER) })
    expect(shown(s).people[uid(MEMBER)]!.deactivated).toBe(false)
    expect(assignable(shown(s), uid(WEB)).some((p) => p.id === uid(MEMBER))).toBe(true)
  })

  it('let project managers add, change and remove people', () => {
    const s = live(OWNER)
    const web = uid(WEB)
    begun(s, { type: 'SetProjectMember', project_id: web, user: uid(GUEST), role: 'viewer' })
    expect(levelOf(shown(s), uid(GUEST), web)).toBe(Level.View)
    expect(assignee(s, 13), 'a viewer can’t stay assigned').toBe(null)
    const manager: Op = { type: 'SetProjectMember', project_id: web, user: uid(GUEST), role: 'manager' }
    refused(s, manager, 'a guest can’t manage')
    begun(s, { type: 'RemoveProjectMember', project_id: web, user: uid(GUEST) })
    expect(levelOf(shown(s), uid(GUEST), web)).toBe(Level.None)
    refused(s, { type: 'RemoveProjectMember', project_id: web, user: uid(GUEST) }, 'no row to remove')
    // A member edits the open project but doesn't manage it.
    refused(live(MEMBER), { type: 'SetProjectMember', project_id: web, user: uid(VIEWER), role: 'editor' })
  })

  it('keep the assignees of an archived project', () => {
    const s = live(OWNER)
    begun(s, { type: 'ArchiveProject', id: uid(WEB) })
    begun(s, { type: 'SetRole', user: uid(VIEWER), role: 'admin' })
    // A change to the member's access looks at every project they are assigned in.
    begun(s, { type: 'SetProjectMember', project_id: uid(SECRET), user: uid(MEMBER), role: 'viewer' })
    expect(assignee(s, 11), 'archiving caps edit for a while, it doesn’t unassign').toBe(uid(MEMBER))
  })

  it('let anyone rename themselves', () => {
    const s = live(GUEST)
    begun(s, { type: 'Rename', name: '  غُس  ' })
    expect(me(shown(s))!.name).toBe('غُس')
    refused(s, { type: 'Rename', name: ' ' }, 'a name can’t be empty')
  })

  it('close a revoked invite at once', () => {
    const s = live(ADMIN)
    expect(openInvites(shown(s), t0)).toHaveLength(1)
    begun(s, { type: 'RevokeInvite', id: uid(900) })
    expect(openInvites(shown(s), t0)).toEqual([])
    refused(s, { type: 'RevokeInvite', id: uid(900) }, 'already revoked')
  })

  it('list the invites that are open (not revoked, expired or used up), newest first', () => {
    const snap = workspace(OWNER)
    snap.invites[uid(901)] = { ...invite(901, 'member', 0, null), created_at: t0 }
    snap.invites[uid(902)] = invite(902, 'guest', 1, null)
    snap.invites[uid(903)] = invite(903, 'guest', 0, t0)
    expect(openInvites(snap, t0).map((i) => i.id)).toEqual([uid(901), uid(900)])
    expect(openInvites(snap, timeAt(T0 + 7 * DAY)), 'expired').toEqual([])
  })

  it('send each change and call where the server expects it', () => {
    const ws = uid(9)
    const cases: [Op, string, string, unknown][] = [
      [
        { type: 'SetRole', user: uid(2), role: 'guest' },
        'PATCH',
        '/workspaces/00000000-0000-0000-0000-000000000009/members/00000000-0000-0000-0000-000000000002',
        { role: 'guest' },
      ],
      [
        { type: 'Deactivate', user: uid(2) },
        'POST',
        '/workspaces/00000000-0000-0000-0000-000000000009/members/00000000-0000-0000-0000-000000000002/deactivate',
        undefined,
      ],
      [
        { type: 'Reactivate', user: uid(2) },
        'POST',
        '/workspaces/00000000-0000-0000-0000-000000000009/members/00000000-0000-0000-0000-000000000002/reactivate',
        undefined,
      ],
      [
        { type: 'SetProjectMember', project_id: uid(100), user: uid(2), role: 'editor' },
        'PUT',
        '/projects/00000000-0000-0000-0000-000000000064/members/00000000-0000-0000-0000-000000000002',
        { role: 'editor' },
      ],
      [
        { type: 'RemoveProjectMember', project_id: uid(100), user: uid(2) },
        'DELETE',
        '/projects/00000000-0000-0000-0000-000000000064/members/00000000-0000-0000-0000-000000000002',
        undefined,
      ],
      [{ type: 'Rename', name: ' Maya ' }, 'PATCH', '/me', { name: 'Maya' }],
      [
        { type: 'RevokeInvite', id: uid(7) },
        'DELETE',
        '/workspaces/00000000-0000-0000-0000-000000000009/invites/00000000-0000-0000-0000-000000000007',
        undefined,
      ],
    ]
    for (const [op, method, path, body] of cases) {
      expect([request(op, ws).method, request(op, ws).path, request(op, ws).body], op.type).toEqual([
        method,
        path,
        body,
      ])
    }
    const calls: [Call, string, string, unknown][] = [
      [
        { type: 'CreateInvite', role: 'guest', projects: [{ project_id: uid(100), role: 'viewer' }], max_uses: 5 },
        'POST',
        `/workspaces/${ws}/invites`,
        { role: 'guest', projects: [{ project_id: uid(100), role: 'viewer' }], max_uses: 5 },
      ],
      [{ type: 'ResetLink', user: uid(2) }, 'POST', `/workspaces/${ws}/members/${uid(2)}/password-reset`, undefined],
      [{ type: 'Audit', before: null }, 'GET', `/workspaces/${ws}/audit?limit=100`, undefined],
      [{ type: 'Audit', before: 40 }, 'GET', `/workspaces/${ws}/audit?limit=100&before=40`, undefined],
      [{ type: 'Sessions' }, 'GET', '/me/sessions', undefined],
      [{ type: 'EndSession', id: uid(3) }, 'DELETE', `/me/sessions/${uid(3)}`, undefined],
      [
        { type: 'ChangePassword', current: 'old one 123', new: 'new one 456' },
        'POST',
        '/me/password',
        { current_password: 'old one 123', new_password: 'new one 456' },
      ],
      [
        { type: 'Search', q: 'مرحبا & 50% #x' },
        'GET',
        `/workspaces/${ws}/search?q=%D9%85%D8%B1%D8%AD%D8%A8%D8%A7%20%26%2050%25%20%23x&limit=1`,
        undefined,
      ],
      [{ type: 'TaskMentions', task: uid(4) }, 'GET', `/tasks/${uid(4)}/mentions`, undefined],
    ]
    for (const [call, method, path, body] of calls) {
      const req = callRequest(call, ws)
      expect([req.method, req.path, req.body], call.type).toEqual([method, path, body])
    }
    expect(inviteLink('https://board.acme.test/', 'k3Fz9Q')).toBe('https://board.acme.test/join#k3Fz9Q')
    expect(resetLink('http://127.0.0.1:8787', 'abc')).toBe('http://127.0.0.1:8787/join#reset-abc')
  })

  it('reload the workspace for a new role of one’s own or new people to see', () => {
    const s = live(MEMBER)
    const mine = { ...shown(s).people[uid(MEMBER)]!, name: 'Omar M.' }
    const renamed = event(11, OWNER, 'member.updated', { user_id: mine.id, person: mine })
    expect(s.receive({ type: 'events', events: [renamed] }, T0), 'a new name changes nothing else').toEqual([])
    const promoted = event(12, OWNER, 'member.updated', { user_id: mine.id, person: { ...mine, role: 'admin' } })
    expect(s.receive({ type: 'events', events: [promoted] }, T0)).toEqual([{ type: 'reload' }])
    const other = { ...shown(s).people[uid(VIEWER)]!, role: 'guest' }
    const theirs = event(13, OWNER, 'member.updated', { user_id: other.id, person: other })
    expect(s.receive({ type: 'events', events: [theirs] }, T0), 'someone else’s role is applied in place').toEqual(
      [],
    )
    expect(role(s, VIEWER)).toBe('guest')
    const people = event(14, OWNER, 'access.people_changed', { user_id: uid(MEMBER) })
    expect(s.receive({ type: 'events', events: [people] }, T0)).toEqual([{ type: 'reload' }])
  })

  it('follow invites by their events', () => {
    const s = live(OWNER)
    const made = invite(905, 'member', 0, null)
    s.receive({ type: 'events', events: [event(11, OWNER, 'invite.created', made)] }, T0)
    expect(openInvites(shown(s), t0)).toHaveLength(2)
    s.receive({ type: 'events', events: [event(12, OWNER, 'invite.updated', { ...made, uses: 1 })] }, T0)
    expect(openInvites(shown(s), t0), 'used up').toHaveLength(1)
  })

  it('list everyone on Members, with their projects', () => {
    const snap = workspace(OWNER)
    expect(members(snap).map((p) => p.name)).toEqual([
      'Ada Admin',
      'Gus Guest',
      'Maya Owner',
      'Omar Member',
      'Vera Viewer',
    ])
    const keys = (n: number) => projectsOf(snap, uid(n)).map((p) => p.key)
    expect(keys(OWNER)).toEqual(['WEB', 'SEC'])
    expect(keys(MEMBER), 'open projects, not the private one').toEqual(['WEB'])
    expect(keys(GUEST)).toEqual(['WEB'])
    expect(activeCount(snap)).toBe(5)
    snap.projects[uid(SECRET)] = { ...snap.projects[uid(SECRET)]!, archived_at: t0 }
    expect(keys(OWNER), 'not archived ones').toEqual(['WEB'])
    snap.people[uid(GUEST)] = { ...snap.people[uid(GUEST)]!, deactivated: true }
    expect(activeCount(snap)).toBe(4)
  })

  it('say on the access tab why each person can do what they can', () => {
    const snap = workspace(OWNER)
    snap.people[uid(VIEWER)] = { ...snap.people[uid(VIEWER)]!, deactivated: true }
    // A row of someone who became an admin later: being an admin is why.
    snap.project_members.push({ project_id: uid(WEB), user_id: uid(ADMIN), role: 'viewer' })
    expect(accessRows(snap, uid(WEB)).map((r) => [r.person.name, r.why, r.role, r.level])).toEqual([
      ['Ada Admin', 'admin', 'viewer', Level.Manage],
      ['Gus Guest', 'project-role', 'editor', Level.Edit],
      ['Maya Owner', 'owner', null, Level.Manage],
      ['Omar Member', 'open-project', null, Level.Edit],
      ['Vera Viewer', 'deactivated', 'viewer', Level.None],
    ])
    expect(accessRows(snap, uid(SECRET)).map((r) => r.why)).toEqual([
      'admin',
      'guest-not-added',
      'owner',
      'member-not-added',
      'deactivated',
    ])
    expect(WHY_TEXT['open-project']).toBe('Member, open project')
    // Who can be added: not yet in, active, not the owner or an admin (they manage everything).
    expect(addable(snap, uid(SECRET)).map((p) => p.name)).toEqual(['Gus Guest', 'Omar Member'])
  })

  it('word audit rows as the prototype does, each name isolated so Arabic keeps what follows in place', () => {
    const snap = workspace(OWNER)
    /** A name as the words have it: between FSI and PDI. */
    const iso = (name: string) => `\u2068${name}\u2069`
    const row = (action: string, actor: number, target: string, data: JsonValue): AuditEntry => ({
      id: 1,
      at: t0,
      actor_id: uid(actor),
      action,
      target,
      data,
    })
    const [member, web, gone] = [uid(MEMBER), uid(WEB), uid(777)]
    const cases: [AuditEntry, string][] = [
      [
        row('member.role', OWNER, member, { role: 'admin', from: 'member' }),
        `Changed ${iso('Omar Member')} from member to admin`,
      ],
      [
        row('member.deactivated', OWNER, member, { unassigned: 3 }),
        `Deactivated ${iso('Omar Member')}; 3 open tasks unassigned`,
      ],
      [
        row('member.deactivated', OWNER, member, { unassigned: 1 }),
        `Deactivated ${iso('Omar Member')}; 1 open task unassigned`,
      ],
      [row('member.reactivated', OWNER, member, {}), `Reactivated ${iso('Omar Member')}`],
      [row('password_reset.created', OWNER, member, {}), `Created a password reset link for ${iso('Omar Member')}`],
      [
        row('invite.created', OWNER, 'x', {
          role: 'guest',
          projects: [{ project_id: web, role: 'viewer', key: 'WEB' }],
        }),
        'Created a guest invite (WEB)',
      ],
      [row('invite.created', OWNER, 'x', { role: 'admin', projects: [] }), 'Created an admin invite (no projects)'],
      [row('invite.revoked', OWNER, 'x', {}), 'Revoked an invite link'],
      [
        row('invite.accepted', GUEST, 'x', { role: 'guest', invited_by: uid(OWNER) }),
        `Joined as guest with invite from ${iso('Maya Owner')}`,
      ],
      [
        row('project.visibility', OWNER, web, { visibility: 'private', name: 'Old name' }),
        `Made ${iso('Website')} private`,
      ],
      [
        row('project.member_set', OWNER, web, { user_id: uid(GUEST), role: 'editor', from: null, name: 'Website' }),
        `Added ${iso('Gus Guest')} to ${iso('Website')} as editor`,
      ],
      [
        row('project.member_set', OWNER, web, { user_id: uid(GUEST), role: 'viewer', from: 'editor', name: 'Website' }),
        `Set ${iso('Gus Guest')} to viewer on ${iso('Website')}`,
      ],
      [
        row('project.member_removed', OWNER, gone, { user_id: uid(GUEST), name: 'Kitchen' }),
        `Removed ${iso('Gus Guest')} from ${iso('Kitchen')}`,
      ],
      [
        row('project.deleted', OWNER, gone, { name: 'Kitchen', key: 'KIT' }),
        `Deleted the project ${iso('Kitchen')} (KIT)`,
      ],
      [row('workspace.renamed', OWNER, '', { name: 'الفريق' }), `Renamed the workspace to ${iso('الفريق')}`],
      [row('workspace.ownership', OWNER, member, {}), `Made ${iso('Omar Member')} the owner`],
      [row('workspace.setup', OWNER, '', {}), 'Set up the workspace'],
      [
        row('workspace.import', OWNER, 'merge', { projects: 5, tasks: 59 }),
        'Imported 5 projects and 59 work items (merge)',
      ],
      [
        row('member.role', OWNER, uid(555), { role: 'guest', from: 'member' }),
        'Changed someone from member to guest',
      ],
      [
        row('api_token.created', OWNER, 'x', { name: 'Claude on my laptop', scope: 'write' }),
        `Created the API token “${iso('Claude on my laptop')}” (read and change)`,
      ],
      [
        row('api_token.created', OWNER, 'x', { name: 'Reports', scope: 'read' }),
        `Created the API token “${iso('Reports')}” (read only)`,
      ],
      [row('api_token.created', OWNER, 'x', { name: 'Old' }), `Created the API token “${iso('Old')}” (read only)`],
      [
        row('api_token.revoked', OWNER, 'x', { name: 'Reports', scope: 'read' }),
        `Revoked the API token “${iso('Reports')}”`,
      ],
      [row('something.new', OWNER, '', {}), 'something.new'],
      [
        row('project.member_removed', OWNER, gone, { user_id: uid(GUEST) }),
        `Removed ${iso('Gus Guest')} from a deleted project`,
      ],
    ]
    for (const [r, text] of cases) expect(auditText(r, snap), r.action).toBe(text)
  })
})
