import { describe, expect, it } from 'vitest'
import { DONE, label, module, OWNER, pin, task, TODO, uid, WEB, world } from './state/fixtures'
import { standInPinId } from './state/ops'
import type { Snapshot } from './types/Snapshot'
import {
  deleteQuestion,
  LABEL_COLORS,
  labelUses,
  modulePin,
  moduleUses,
  newLabel,
  newModule,
  nextLabelColor,
  openIn,
  renameLabel,
  renameModule,
} from './structure'

/** WEB with the labels Bug (red) and Design, the module Launch, and items using them: Header has
 * Bug and is in Launch, Logo (done) has Bug and is in Launch, an archived item has Bug and is in
 * Launch too. */
function setUp(): Snapshot {
  const snap = world(OWNER)
  snap.labels = {
    [uid(300)]: { ...label(300, WEB, 'Bug', 'a'), color: 'red' },
    [uid(301)]: label(301, WEB, 'Design', 'b'),
  }
  snap.modules = { [uid(600)]: module(600, WEB, 'Launch', 'a') }
  const using = { label_ids: [uid(300)], module_id: uid(600) }
  snap.tasks[uid(11)] = { ...snap.tasks[uid(11)]!, ...using }
  snap.tasks[uid(14)] = { ...snap.tasks[uid(14)]!, ...using }
  snap.tasks[uid(15)] = { ...task(15, TODO, 5, 'Old', 'z'), ...using, archived_at: '2026-12-04T09:00:00Z' }
  return snap
}

describe('the Labels and modules tab', () => {
  it("goes round the label colors when a label's dot is clicked", () => {
    expect(LABEL_COLORS).toEqual(['indigo', 'blue', 'teal', 'green', 'yellow', 'orange', 'red', 'pink', 'purple'])
    expect(nextLabelColor('indigo')).toBe('blue')
    expect(nextLabelColor('red')).toBe('pink')
    expect(nextLabelColor('purple'), 'round to the first').toBe('indigo')
    expect(nextLabelColor('gray'), 'a color not among them starts at the first').toBe('indigo')
    expect(nextLabelColor('#123456')).toBe('indigo')
  })

  it('makes a label with the next color in turn, and a module, named as typed and trimmed', () => {
    const snap = setUp()
    expect(newLabel(snap, uid(WEB), ' Urgent ', uid(302))).toEqual({
      type: 'CreateLabel',
      id: uid(302),
      project_id: uid(WEB),
      name: 'Urgent',
      color: 'teal',
    })
    const nine = structuredClone(snap)
    for (let n = 2; n < 9; n++) nine.labels[uid(310 + n)] = label(310 + n, WEB, `L${n}`, `c${n}`)
    expect(newLabel(nine, uid(WEB), 'Tenth', uid(302))).toMatchObject({ color: 'indigo' })
    expect(newModule(uid(WEB), ' Beta ', uid(601))).toEqual({
      type: 'CreateModule',
      id: uid(601),
      project_id: uid(WEB),
      name: 'Beta',
      description: '',
    })
    expect(newLabel(snap, uid(WEB), '  ', uid(302)), 'no name').toBeNull()
    expect(newModule(uid(WEB), '', uid(601))).toBeNull()
  })

  it('renames, keeping the color and the description; an empty or unchanged name sends nothing', () => {
    const snap = setUp()
    const bug = snap.labels[uid(300)]!
    const launch = { ...snap.modules[uid(600)]!, description: 'The first release' }
    expect(renameLabel(bug, ' Defect ')).toEqual({ type: 'UpdateLabel', id: uid(300), name: 'Defect', color: 'red' })
    expect(renameModule(launch, 'Release')).toEqual({
      type: 'UpdateModule',
      id: uid(600),
      name: 'Release',
      description: 'The first release',
    })
    expect(renameLabel(bug, '  ')).toBeNull()
    expect(renameLabel(bug, ' Bug ')).toBeNull()
    expect(renameModule(launch, 'Launch')).toBeNull()
  })

  it("counts a module's open work items, and what uses a label or module, archived items too", () => {
    const snap = setUp()
    expect(openIn(snap, uid(600)), 'not the done or the archived one').toBe(1)
    expect(labelUses(snap, uid(300))).toBe(3)
    expect(labelUses(snap, uid(301))).toBe(0)
    expect(moduleUses(snap, uid(600))).toBe(3)
    snap.tasks[uid(12)] = { ...snap.tasks[uid(12)]!, module_id: uid(600), lane_id: uid(DONE) }
    expect(openIn(snap, uid(600))).toBe(1)
    expect(moduleUses(snap, uid(600))).toBe(4)
  })

  it('asks before deleting what work items use, and says what they lose', () => {
    const snap = setUp()
    expect(deleteQuestion(snap, 'label', uid(300))).toEqual({
      name: 'Bug',
      uses: 3,
      text: "3 work items have this label. Deleting it takes it off them, and this can't be undone.",
    })
    expect(deleteQuestion(snap, 'module', uid(600))).toEqual({
      name: 'Launch',
      uses: 3,
      text:
        '3 work items are in this module. Deleting it leaves them without a module (their history keeps ' +
        "its name), and this can't be undone.",
    })
    for (const id of [uid(14), uid(15)]) snap.tasks[id] = { ...snap.tasks[id]!, label_ids: [], module_id: null }
    expect(deleteQuestion(snap, 'label', uid(300))).toEqual({
      name: 'Bug',
      uses: 1,
      text: "1 work item has this label. Deleting it takes it off that item, and this can't be undone.",
    })
    expect(deleteQuestion(snap, 'module', uid(600))).toEqual({
      name: 'Launch',
      uses: 1,
      text:
        '1 work item is in this module. Deleting it leaves that item without a module (its history keeps ' +
        "the module's name), and this can't be undone.",
    })
    // Nothing uses it: it goes without a question (unless one was open already).
    expect(deleteQuestion(snap, 'label', uid(301))).toEqual({
      name: 'Design',
      uses: 0,
      text: "No work item has this label. Deleting it can't be undone.",
    })
    snap.tasks[uid(11)] = { ...snap.tasks[uid(11)]!, module_id: null }
    expect(deleteQuestion(snap, 'module', uid(600))).toEqual({
      name: 'Launch',
      uses: 0,
      text: "No work item is in this module. Deleting it can't be undone.",
    })
    expect(deleteQuestion(snap, 'label', uid(399)), 'gone').toBeNull()
    expect(deleteQuestion(snap, 'module', uid(699))).toBeNull()
  })

  it("pins a module for the person, or takes their pin away; a pin the server hasn't made can't be taken yet", () => {
    const snap = setUp()
    const launch = snap.modules[uid(600)]!
    expect(modulePin(snap, launch)).toEqual({
      pinned: false,
      ready: true,
      op: { type: 'Pin', project_id: uid(WEB), kind: 'module', item_id: uid(600) },
    })
    snap.pins = { [uid(700)]: pin(700, WEB, 600, 'module', 'a') }
    expect(modulePin(snap, launch)).toEqual({ pinned: true, ready: true, op: { type: 'Unpin', pin_id: uid(700) } })
    snap.pins = { [standInPinId(uid(600))]: { ...pin(700, WEB, 600, 'module', 'a'), id: standInPinId(uid(600)) } }
    expect(modulePin(snap, launch)).toMatchObject({ pinned: true, ready: false })
  })
})
