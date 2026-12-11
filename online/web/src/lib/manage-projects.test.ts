import { describe, expect, it } from 'vitest'
import { ImportJob } from './import.svelte'
import { canReorder, manageDialogStays, managesProject } from './manage-projects'
import { GUEST, MEMBER, OWNER, SECRET, uid, VIEWER, WEB, world } from './state/fixtures'

describe('Manage Projects', () => {
  it('is for everyone but guests, who share no order of projects', () => {
    for (const who of [OWNER, MEMBER, VIEWER]) expect(canReorder(world(who)), String(who)).toBe(true)
    expect(canReorder(world(GUEST))).toBe(false)
    const gone = world(MEMBER)
    delete gone.people[uid(MEMBER)]
    expect(canReorder(gone), 'not in the workspace any more').toBe(false)
  })

  it("lets a project's managers archive, restore and delete it", () => {
    const snap = world(OWNER)
    expect(managesProject(snap, uid(WEB))).toBe(true)
    expect(managesProject(snap, uid(SECRET))).toBe(true)
    snap.projects[uid(WEB)]!.archived_at = '2026-12-06T10:00:00Z'
    expect(managesProject(snap, uid(WEB)), 'archived, to restore it').toBe(true)
    for (const who of [MEMBER, GUEST, VIEWER]) expect(managesProject(world(who), uid(WEB)), String(who)).toBe(false)
    const manager = world(MEMBER)
    manager.project_members.push({ project_id: uid(WEB), user_id: uid(MEMBER), role: 'manager' })
    expect(managesProject(manager, uid(WEB)), "the project's manager").toBe(true)
    expect(managesProject(manager, uid(SECRET)), 'not another project').toBe(false)
  })

  it('closes its dialogs, and Import, once the person can no longer do what they are for', () => {
    expect(manageDialogStays(world(OWNER), { kind: 'manage-projects' })).toBe(true)
    expect(manageDialogStays(world(GUEST), { kind: 'manage-projects' })).toBe(false)
    const asked = (project: string) => ({ kind: 'delete-project' as const, project, fromManage: true })
    expect(manageDialogStays(world(OWNER), asked(uid(WEB)))).toBe(true)
    expect(manageDialogStays(world(OWNER), asked('gone')), 'someone else deleted it').toBe(false)
    expect(manageDialogStays(world(MEMBER), asked(uid(WEB))), 'not a manager').toBe(false)
    const job = new ImportJob(
      'acme.json',
      {},
      () => new Promise(() => {}),
      () => {},
    )
    expect(manageDialogStays(world(OWNER), { kind: 'import', job })).toBe(true)
    expect(manageDialogStays(world(MEMBER), { kind: 'import', job })).toBe(false)
    const admin = world(MEMBER)
    admin.people[uid(MEMBER)]!.role = 'admin'
    expect(manageDialogStays(admin, { kind: 'import', job }), 'an admin').toBe(true)
    expect(manageDialogStays(world(GUEST), { kind: 'new-project' }), 'other dialogs aren’t its business').toBe(true)
  })
})
