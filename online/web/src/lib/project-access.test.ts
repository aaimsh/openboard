// A project's Members & access tab: the row that adds someone (M3's AddChoice, with its tests
// ported from views/access.rs), and how each person is offered in it.
import { describe, expect, it } from 'vitest'
import { addOp, GUEST_NOT_MANAGER, newAddChoice, offered, personIn } from './project-access'
import { GUEST, MEMBER, OWNER, person, SECRET, uid, VIEWER, WEB, world } from './state/fixtures'

describe('the add row', () => {
  it('offers the first person who can be added', () => {
    const snap = world(OWNER)
    // On WEB the guest and the viewer have rows already; the member hasn't.
    expect(personIn(newAddChoice(), snap, uid(WEB))?.id).toBe(uid(MEMBER))
    // On SECRET nobody has a row: by name, Gus Guest comes first.
    expect(personIn(newAddChoice(), snap, uid(SECRET))?.id).toBe(uid(GUEST))
    // Someone picked stays picked...
    expect(personIn({ person: uid(VIEWER), role: 'editor' }, snap, uid(SECRET))?.id).toBe(uid(VIEWER))
    // ...until they can't be added any more: the first who can shows then.
    expect(personIn({ person: uid(VIEWER), role: 'editor' }, snap, uid(WEB))?.id).toBe(uid(MEMBER))
  })

  it('adds a guest picked as manager as editor, and says so', () => {
    const snap = world(OWNER)
    expect(addOp({ person: uid(GUEST), role: 'manager' }, snap, uid(SECRET))).toEqual({
      op: { type: 'SetProjectMember', project_id: uid(SECRET), user: uid(GUEST), role: 'editor' },
      note: GUEST_NOT_MANAGER,
    })
    expect(addOp({ person: uid(MEMBER), role: 'manager' }, snap, uid(SECRET))).toEqual({
      op: { type: 'SetProjectMember', project_id: uid(SECRET), user: uid(MEMBER), role: 'manager' },
      note: null,
    })
    // Only a manager is out of a guest's reach.
    expect(addOp({ person: uid(GUEST), role: 'editor' }, snap, uid(SECRET))).toEqual({
      op: { type: 'SetProjectMember', project_id: uid(SECRET), user: uid(GUEST), role: 'editor' },
      note: null,
    })
    expect(addOp({ person: uid(GUEST), role: 'viewer' }, snap, uid(SECRET))?.op).toMatchObject({ role: 'viewer' })
  })

  it('starts as editor, with nobody picked, and adds nobody when nobody is left', () => {
    expect(newAddChoice()).toEqual({ person: null, role: 'editor' })
    const snap = world(OWNER)
    snap.project_members.push({ project_id: uid(WEB), user_id: uid(MEMBER), role: 'editor' })
    expect(personIn(newAddChoice(), snap, uid(WEB))).toBeUndefined()
    expect(addOp(newAddChoice(), snap, uid(WEB))).toBeNull()
  })

  it('names each person with their role, the name kept apart so an Arabic one doesn’t take the role along', () => {
    expect(offered(person(MEMBER, 'Omar Member', 'member'))).toBe('\u2068Omar Member\u2069 (member)')
    expect(offered(person(GUEST, 'مي', 'guest'))).toBe('\u2068مي\u2069 (guest)')
  })
})
