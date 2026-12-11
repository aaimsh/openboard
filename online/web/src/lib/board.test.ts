import { describe, expect, it } from 'vitest'
import {
  anchors,
  assigneeChoices,
  assigneeOf,
  assigneeValue,
  defaultLane,
  drawnCards,
  EDGE,
  edgeStep,
  FIRST_BATCH,
  indexAt,
  kanbanLanes,
  keepLanes,
  labelChoices,
  laneAt,
  laneItems,
  MAX_STEP,
  nextLimit,
  moduleChoices,
  moveFor,
  newTask,
  NEXT_BATCH,
  PRIORITY_CHOICES,
  REACH,
  shownFilter,
  showsStatus,
  SLOT,
  WHEEL_LINE,
  wheelStep,
  type NewTaskFields,
} from './board'
import { DOING, label, lane, MEMBER, module, OWNER, SECRET, TODO, uid, VIEWER, WEB, world } from './state/fixtures'
import { board, type LaneView } from './state/query'

describe('where a dropped card goes', () => {
  const others = ['a', 'b', 'c']

  it('tells the server the cards on either side of the slot, as the lane shows them', () => {
    expect(anchors(others, 0)).toEqual({ after: null, before: 'a' })
    expect(anchors(others, 1)).toEqual({ after: 'a', before: 'b' })
    expect(anchors(others, 2)).toEqual({ after: 'b', before: 'c' })
    expect(anchors(others, 3)).toEqual({ after: 'c', before: null })
    expect(anchors([], 0), 'an empty lane').toEqual({ after: null, before: null })
  })

  it('keeps a slot outside the lane at its ends', () => {
    expect(anchors(others, 7)).toEqual({ after: 'c', before: null })
    expect(anchors(others, -1)).toEqual({ after: null, before: 'a' })
  })

  it('moves the card to the slot’s lane, or not at all when it is where the card was', () => {
    const from = { lane: 'todo', index: 1 }
    expect(moveFor('x', from, { lane: 'todo', index: 1 }, others), 'dropped where it was').toBeNull()
    expect(moveFor('x', from, null, others), 'dropped away from the board').toBeNull()
    expect(moveFor('x', from, { lane: 'todo', index: 2 }, others)).toEqual({
      type: 'MoveTask',
      id: 'x',
      lane_id: 'todo',
      after: 'b',
      before: 'c',
    })
    expect(moveFor('x', from, { lane: 'doing', index: 0 }, [])).toEqual({
      type: 'MoveTask',
      id: 'x',
      lane_id: 'doing',
      after: null,
      before: null,
    })
    expect(
      moveFor('x', from, { lane: 'doing', index: 1 }, others),
      'the same place in another lane is a move',
    ).toEqual({
      type: 'MoveTask',
      id: 'x',
      lane_id: 'doing',
      after: 'a',
      before: 'b',
    })
  })
})

describe('the slot under the pointer', () => {
  const boardBox = { left: 250, top: 120, right: 1250, bottom: 800 }
  // Three lanes of 280 with 12 between them, from 270.
  const lanes = [
    { left: 270, right: 550 },
    { left: 562, right: 842 },
    { left: 854, right: 1134 },
  ]

  it('is in the lane the pointer is over', () => {
    expect(laneAt(300, 400, boardBox, lanes)).toBe(0)
    expect(laneAt(700, 400, boardBox, lanes)).toBe(1)
    expect(laneAt(1134, 400, boardBox, lanes)).toBe(2)
  })

  it('is in the nearest lane between lanes and a little past the last one', () => {
    expect(laneAt(553, 400, boardBox, lanes)).toBe(0)
    expect(laneAt(559, 400, boardBox, lanes)).toBe(1)
    expect(laneAt(556, 400, boardBox, lanes), 'halfway goes to the first').toBe(0)
    expect(laneAt(1134 + REACH, 400, boardBox, lanes)).toBe(2)
    expect(laneAt(1134 + REACH + 1, 400, boardBox, lanes), 'too far past the last lane').toBeNull()
  })

  it('takes a pointer a little above or below the board, but not one beside it', () => {
    expect(laneAt(300, 120 - REACH, boardBox, lanes)).toBe(0)
    expect(laneAt(300, 120 - REACH - 1, boardBox, lanes)).toBeNull()
    expect(laneAt(300, 800 + REACH, boardBox, lanes)).toBe(0)
    expect(laneAt(249, 400, boardBox, lanes), 'over the sidebar').toBeNull()
    expect(laneAt(300, 400, boardBox, []), 'a board without lanes').toBeNull()
  })

  /** The slot among `middles`, items that are null not being cards: like the dragged card, kept
   * out of sight, they measure at the top. */
  const slotAt = (middles: readonly (number | null)[], y: number) => {
    const holes = middles.flatMap((m, i) => (m === null ? [i] : []))
    return indexAt(middles.length, holes, (i) => middles[i] ?? 0, y)
  }

  it('is before the first card whose middle is below the pointer', () => {
    const middles = [30, 100, 170]
    expect(slotAt(middles, 0)).toBe(0)
    expect(slotAt(middles, 30), 'on a middle goes before that card').toBe(0)
    expect(slotAt(middles, 31)).toBe(1)
    expect(slotAt(middles, 120)).toBe(2)
    expect(slotAt(middles, 500)).toBe(3)
    expect(slotAt([], 50)).toBe(0)
  })

  it('counts only cards, wherever the dragged card and the slot are in the list', () => {
    // The slot after the first card, the dragged card (out of sight) after the second.
    const list = [30, null, 100, null, 170]
    expect(slotAt(list, 0)).toBe(0)
    expect(slotAt(list, 31)).toBe(1)
    expect(slotAt(list, 100)).toBe(1)
    expect(slotAt(list, 101)).toBe(2)
    expect(slotAt(list, 170)).toBe(2)
    expect(slotAt(list, 500)).toBe(3)
    expect(slotAt([null, 30, 100], 50), 'the dragged card first').toBe(1)
    expect(slotAt([30, 100, null], 500), 'the slot last').toBe(2)
    expect(slotAt([30, 100, null], 60)).toBe(1)
    expect(slotAt([null, null], 50), 'no other card').toBe(0)
    expect(slotAt([30, 100, null, 170], 50), 'not measured where the dragged card is').toBe(1)
  })

  it('measures a long lane in a few places', () => {
    const asked = new Set<number>()
    const middle = (i: number) => {
      asked.add(i)
      return 40 + i * 70
    }
    expect(indexAt(1000, [], middle, 40 + 600 * 70)).toBe(600)
    expect(indexAt(1000, [], middle, 40 + 600 * 70 + 1)).toBe(601)
    expect(asked.size).toBeLessThanOrEqual(25)
    asked.clear()
    expect(indexAt(1000, [3, 640], middle, 40 + 700 * 70), 'with the slot and the dragged card').toBe(698)
    expect(asked.size).toBeLessThanOrEqual(15)
  })
})

describe('scrolling while dragging', () => {
  it('scrolls toward the edge the pointer is near, faster nearer, and not in between', () => {
    expect(edgeStep(300, 0, 600)).toBe(0)
    expect(edgeStep(EDGE, 0, 600), 'just outside the edge zone').toBe(0)
    expect(edgeStep(0, 0, 600)).toBe(-MAX_STEP)
    expect(edgeStep(EDGE / 2, 0, 600)).toBe(-MAX_STEP / 2)
    expect(edgeStep(600, 0, 600)).toBe(MAX_STEP)
    expect(edgeStep(600 - EDGE / 2, 0, 600)).toBe(MAX_STEP / 2)
    expect(edgeStep(600 - EDGE + 1, 0, 600), 'starts slowly').toBe(1)
  })

  it('keeps its top speed past the edges', () => {
    expect(edgeStep(-200, 0, 600)).toBe(-MAX_STEP)
    expect(edgeStep(900, 0, 600)).toBe(MAX_STEP)
  })

  it('splits a short list between its two ends', () => {
    expect(edgeStep(30, 0, 60), 'the exact middle doesn’t scroll').toBe(0)
    expect(edgeStep(10, 0, 60)).toBeLessThan(0)
    expect(edgeStep(50, 0, 60)).toBeGreaterThan(0)
    expect(edgeStep(5, 0, 0), 'no room at all').toBe(0)
  })
})

describe('the wheel while dragging', () => {
  const wheel = (deltaX: number, deltaY: number, deltaMode = 0, shiftKey = false) => ({
    deltaX,
    deltaY,
    deltaMode,
    shiftKey,
  })

  it('scrolls as far as the wheel says, in pixels', () => {
    expect(wheelStep(wheel(0, 120), 900, 500)).toEqual({ x: 0, y: 120 })
    expect(wheelStep(wheel(-30, -45), 900, 500)).toEqual({ x: -30, y: -45 })
  })

  it('takes lines and pages as the browser would scroll them', () => {
    expect(wheelStep(wheel(0, 3, 1), 900, 500)).toEqual({ x: 0, y: 3 * WHEEL_LINE })
    expect(wheelStep(wheel(0, 1, 2), 900, 500), 'a page of the list').toEqual({ x: 0, y: 500 })
    expect(wheelStep(wheel(-1, 0, 2), 900, 500), 'a page of the board').toEqual({ x: -900, y: 0 })
  })

  it('turns a turn of the wheel with Shift held sideways, unless the wheel already went sideways', () => {
    expect(wheelStep(wheel(0, 100, 0, true), 900, 500)).toEqual({ x: 100, y: 0 })
    expect(wheelStep(wheel(0, 2, 1, true), 900, 500)).toEqual({ x: 2 * WHEEL_LINE, y: 0 })
    expect(wheelStep(wheel(80, 0, 0, true), 900, 500)).toEqual({ x: 80, y: 0 })
  })
})

describe('a long lane, drawn a batch a frame', () => {
  const cards = (n: number) => Array.from({ length: n }, (_, i) => i)

  it('draws more than a screen holds at first, and a smaller batch more each frame until every card is drawn', () => {
    expect([FIRST_BATCH, NEXT_BATCH]).toEqual([50, 25])
    let limit = FIRST_BATCH
    const frames: number[] = []
    for (;;) {
      const drawn = drawnCards(cards(180), limit)
      frames.push(drawn.length)
      if (drawn.length === 180) break
      limit = nextLimit(180, limit)
    }
    expect(frames).toEqual([50, 75, 100, 125, 150, 175, 180])
    expect(drawnCards(cards(180), 100)).toEqual(cards(100))
  })

  it('draws a short lane whole at once', () => {
    expect(drawnCards(cards(50), FIRST_BATCH)).toHaveLength(50)
    expect(drawnCards(cards(3), FIRST_BATCH)).toHaveLength(3)
  })

  it('once all are drawn, keeps a first batch in reach: a few new cards show at once, many come a batch a frame', () => {
    expect(nextLimit(180, 200), 'all drawn').toBe(230)
    expect(drawnCards(cards(181), 230), 'one more card shows at once').toHaveLength(181)
    expect(drawnCards(cards(400), 230), 'many more come in batches').toHaveLength(230)
    expect(nextLimit(400, 230)).toBe(255)
    expect(nextLimit(10, 230), 'a filter that leaves ten').toBe(60)
    expect(drawnCards(cards(400), 60), 'and clearing it').toHaveLength(60)
  })
})

describe('a lane while a card is dragged', () => {
  const cards = [{ id: 'a' }, { id: 'x' }, { id: 'b' }]
  const keys = (items: ReturnType<typeof laneItems>) =>
    items.map((i) => (i.task === null ? 'slot' : i.away ? `(${i.key})` : i.key))

  it('shows its cards when nothing is dragged', () => {
    expect(keys(laneItems(cards, null, null))).toEqual(['a', 'x', 'b'])
  })

  it('keeps the dragged card, out of sight, and opens the slot before the card it counts', () => {
    expect(keys(laneItems(cards, 'x', 0))).toEqual(['slot', 'a', '(x)', 'b'])
    expect(keys(laneItems(cards, 'x', 1))).toEqual(['a', '(x)', 'slot', 'b'])
    expect(keys(laneItems(cards, 'x', 2))).toEqual(['a', '(x)', 'b', 'slot'])
    expect(keys(laneItems(cards, 'x', null)), 'the slot is in another lane').toEqual(['a', '(x)', 'b'])
  })

  it('opens the slot in a lane the card came from elsewhere, and in an empty one', () => {
    expect(keys(laneItems(cards, null, 3))).toEqual(['a', 'x', 'b', 'slot'])
    expect(keys(laneItems(cards, null, 1))).toEqual(['a', 'slot', 'x', 'b'])
    expect(keys(laneItems([], null, 0))).toEqual(['slot'])
    expect(laneItems([], null, 0)[0]!.key).toBe(SLOT)
  })

  it('keeps each card as it was when only the slot or the dragged card changes, so the page redraws just those', () => {
    const before = laneItems(cards, null, null)
    const lifted = laneItems(cards, 'x', 1)
    const moved = laneItems(cards, 'x', 2)
    const byKey = (items: ReturnType<typeof laneItems>, key: string) => items.find((i) => i.key === key)
    for (const key of ['a', 'b']) {
      expect(byKey(lifted, key), `${key} when the card lifts`).toBe(byKey(before, key))
      expect(byKey(moved, key), `${key} when the slot moves`).toBe(byKey(before, key))
    }
    expect(byKey(moved, 'x'), 'the dragged card while the slot moves').toBe(byKey(lifted, 'x'))
    expect(byKey(moved, SLOT), 'the slot').toBe(byKey(lifted, SLOT))
    expect(byKey(lifted, 'x'), 'the dragged card is away now').not.toBe(byKey(before, 'x'))
    expect(byKey(laneItems(cards, null, null), 'x'), 'and back when it lands').toBe(byKey(before, 'x'))
    const renamed = [cards[0]!, { id: 'x' }, cards[2]!]
    expect(byKey(laneItems(renamed, null, null), 'x'), 'a card that changed').not.toBe(byKey(before, 'x'))
  })
})

describe('the board’s lanes', () => {
  it('show their status only when the name doesn’t say it', () => {
    expect(showsStatus(lane(1, WEB, 'To Do', 'todo', 'a'))).toBe(false)
    expect(showsStatus(lane(1, WEB, ' Done ', 'done', 'a'))).toBe(false)
    expect(showsStatus(lane(1, WEB, 'Review', 'doing', 'a'))).toBe(true)
    expect(showsStatus(lane(1, WEB, 'to do', 'todo', 'a')), 'as M2: the exact name').toBe(true)
  })

  it('take a new work item in the first To Do lane, else the first lane', () => {
    const backlog = lane(1, WEB, 'Backlog', 'backlog', 'a')
    const ready = lane(2, WEB, 'Ready', 'todo', 'b')
    const next = lane(3, WEB, 'Next', 'todo', 'c')
    expect(defaultLane([backlog, ready, next])).toBe(ready)
    expect(defaultLane([backlog])).toBe(backlog)
    expect(defaultLane([])).toBeUndefined()
  })

  it('keep what didn’t change, so the page redraws only the lanes that did', () => {
    const s = world(OWNER)
    const before = board(s, uid(WEB), {}, null)
    const same = board(s, uid(WEB), {}, null)
    expect(same).not.toBe(before)
    expect(keepLanes(before, same), 'nothing changed').toBe(before)

    // As the store makes it: only what changed is new.
    const moved = { ...s, tasks: { ...s.tasks, [uid(12)]: { ...s.tasks[uid(12)]!, lane_id: uid(DOING) } } }
    const now = board(moved, uid(WEB), {}, null)
    const kept = keepLanes(before, now)
    expect(kept).not.toBe(before)
    const byName = (views: LaneView[], name: string) => views.find((v) => v.lane.name === name)!
    expect(byName(kept, 'Backlog'), 'an untouched lane').toBe(byName(before, 'Backlog'))
    expect(byName(kept, 'Done')).toBe(byName(before, 'Done'))
    expect(byName(kept, 'To Do')).toBe(byName(now, 'To Do'))
    expect(byName(kept, 'In Progress')).toBe(byName(now, 'In Progress'))
    expect(keepLanes(before, now.slice(1)).length, 'a lane went').toBe(3)
  })

  it('leave out every Backlog lane in Kanban when Settings say so', () => {
    const s = world(OWNER)
    s.lanes[uid(105)] = lane(105, WEB, 'Someday', 'backlog', 'e')
    const views = board(s, uid(WEB), {}, null)
    expect(views.map((v) => v.lane.name)).toEqual(['Backlog', 'To Do', 'In Progress', 'Done', 'Someday'])
    expect(kanbanLanes(views, true), 'the same lanes, unchanged').toBe(views)
    expect(kanbanLanes(views, false).map((v) => v.lane.name)).toEqual(['To Do', 'In Progress', 'Done'])
  })
})

describe('the board’s filters', () => {
  it('name each assignee choice in a value a select can hold', () => {
    for (const a of ['anyone', 'me', 'unassigned', { person: uid(MEMBER) }] as const) {
      expect(assigneeOf(assigneeValue(a))).toEqual(a)
    }
    expect(assigneeOf('nonsense')).toBe('anyone')
  })

  it('offer anyone, me, unassigned, then the people who can be assigned', () => {
    const s = world(OWNER)
    expect(assigneeChoices(s, uid(WEB), 'anyone').map((c) => c.text)).toEqual([
      'Anyone',
      'Me',
      'Unassigned',
      'Gus Guest',
      'Maya Owner',
      'Omar Member',
    ])
  })

  it('keep a chosen person who can no longer be assigned, so the filter still says who it is', () => {
    const s = world(OWNER)
    const choices = assigneeChoices(s, uid(WEB), { person: uid(VIEWER) })
    expect(choices.at(-1)).toEqual({ value: assigneeValue({ person: uid(VIEWER) }), text: 'Vera Viewer' })
    expect(assigneeChoices(s, uid(WEB), { person: uid(999) }).at(-1)!.text).toBe('Someone')
  })

  it('offer the project’s labels and modules in order, and every priority from the most urgent', () => {
    const s = world(OWNER)
    s.labels = {
      [uid(51)]: label(51, WEB, 'Design', 'b'),
      [uid(52)]: label(52, WEB, 'Bug', 'a'),
      [uid(53)]: label(53, SECRET, 'Elsewhere', 'a'),
    }
    s.modules = { [uid(61)]: module(61, WEB, 'Launch', 'a') }
    expect(labelChoices(s, uid(WEB))).toEqual([
      { value: '', text: 'Any label' },
      { value: uid(52), text: 'Bug' },
      { value: uid(51), text: 'Design' },
    ])
    expect(moduleChoices(s, uid(WEB))).toEqual([
      { value: '', text: 'Any module' },
      { value: uid(61), text: 'Launch' },
    ])
    expect(PRIORITY_CHOICES.map((c) => c.text)).toEqual([
      'Any priority',
      'Urgent',
      'High',
      'Medium',
      'Low',
      'No priority',
    ])
  })

  it('drop a label or module that is gone, instead of hiding every card', () => {
    const s = world(OWNER)
    s.labels = { [uid(51)]: label(51, WEB, 'Design', 'a'), [uid(53)]: label(53, SECRET, 'Elsewhere', 'a') }
    s.modules = { [uid(61)]: module(61, WEB, 'Launch', 'a') }
    const f = { assignee: 'me' as const, label: uid(51), module: uid(61), priority: 'high' as const }
    expect(shownFilter(s, uid(WEB), f)).toEqual(f)
    expect(shownFilter(s, uid(WEB), { label: uid(52), module: uid(62) })).toEqual({ label: null, module: null })
    expect(shownFilter(s, uid(WEB), { label: uid(53) }), 'another project’s label').toEqual({ label: null })
  })
})

describe('a new work item', () => {
  const fields: NewTaskFields = {
    title: '  Header  ',
    notes: 'Some **notes**',
    lane: uid(TODO),
    kind: 'bug',
    priority: 'high',
    assignee: uid(MEMBER),
    due: '2026-12-24',
    dueComplete: true,
  }

  it('carries what the form says, with the id made here, at the bottom of its lane', () => {
    expect(newTask(fields, uid(WEB), 'made-here', false)).toEqual({
      id: 'made-here',
      project_id: uid(WEB),
      lane_id: uid(TODO),
      // Trimmed, as the server keeps it.
      title: 'Header',
      notes: 'Some **notes**',
      kind: 'bug',
      priority: 'high',
      due_date: '2026-12-24',
      module_id: null,
      label_ids: [],
      assignee_id: uid(MEMBER),
      on_top: false,
    })
  })

  it('goes to the top of its lane when Settings say so', () => {
    expect(newTask(fields, uid(WEB), 'made-here', true)).toMatchObject({ id: 'made-here', on_top: true })
  })

  it('leaves out the assignee and the due date when they are empty', () => {
    const made = newTask({ ...fields, assignee: '', due: '' }, uid(WEB), 'id', false)
    expect(made).toMatchObject({ assignee_id: null, due_date: null })
  })

  it('needs a title and a whole due date', () => {
    expect(newTask({ ...fields, title: ' \n ' }, uid(WEB), 'id', false)).toBe('A work item needs a title.')
    expect(newTask({ ...fields, due: '', dueComplete: false }, uid(WEB), 'id', false)).toBe(
      'Finish the due date, or clear it.',
    )
    expect(newTask({ ...fields, due: '275760-09-13' }, uid(WEB), 'id', false)).toBe('Due dates are YYYY-MM-DD.')
    expect(newTask({ ...fields, due: '2026-02-30' }, uid(WEB), 'id', false)).toBe('Due dates are YYYY-MM-DD.')
  })
})
