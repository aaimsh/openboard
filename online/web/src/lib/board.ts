// The board's rules that need no page (M2's board, dragged like the Mac app's): where a dropped
// card goes and what the server is told, the slot under the pointer, how lists scroll while a
// card is dragged, what the filters offer, and the work item the New work item form makes. The
// page measures; these decide.
import { firstWhere } from './search'
import { PRIORITIES, PRIORITY_TITLES, STATUS_TITLES } from './state/model'
import type { NewTask, Op } from './state/ops'
import { assignable, labels, modules, type AssigneeFilter, type Filter, type LaneView } from './state/query'
import { requiredText, validDate } from './state/rules'
import { trim } from './state/text'
import type { LaneRecord } from './types/LaneRecord'
import type { Priority } from './types/Priority'
import type { Snapshot } from './types/Snapshot'
import type { TaskKind } from './types/TaskKind'

// --- Dragging ---

/** A place in a lane: before its `index`-th card, counting the cards it shows without the
 * dragged one. */
export interface Slot {
  lane: string
  index: number
}

/** The cards on either side of a slot, as the server is told. It puts the card right after
 * `after` (or right before `before`) in the lane as it is then, so a card the filters hide keeps
 * its place, and a list changed meanwhile still gets a place no other card has. */
export function anchors(others: readonly string[], index: number): { after: string | null; before: string | null } {
  const i = Math.min(Math.max(index, 0), others.length)
  return { after: others[i - 1] ?? null, before: others[i] ?? null }
}

/** The change a drop makes: none away from the board, or where the card was. `others` are the
 * cards the slot's lane shows, without the dragged one. */
export function moveFor(id: string, from: Slot, to: Slot | null, others: readonly string[]): Op | null {
  if (to === null || (to.lane === from.lane && to.index === from.index)) return null
  return { type: 'MoveTask', id, lane_id: to.lane, ...anchors(others, to.index) }
}

export interface Rect {
  left: number
  top: number
  right: number
  bottom: number
}

/** How far beside a lane, or above or below the board, a pointer still counts as over it. */
export const REACH = 40

/** The lane (its index) the pointer is over, or else the nearest one within REACH; null beside
 * the board, or further above or below it. */
export function laneAt(
  x: number,
  y: number,
  board: Rect,
  lanes: readonly { left: number; right: number }[],
): number | null {
  if (x < board.left || x > board.right || y < board.top - REACH || y > board.bottom + REACH) return null
  let found: number | null = null
  let nearest = Infinity
  lanes.forEach(({ left, right }, i) => {
    const away = x < left ? left - x : x > right ? x - right : 0
    if (away < nearest) {
      nearest = away
      found = i
    }
  })
  return nearest <= REACH ? found : null
}

/** The slot for a pointer at `y` in a lane's content: after every card whose middle is above it.
 * The lane's list holds `count` items; those at `holes` aren't cards (the dragged one, kept out of
 * sight, and the slot), and `middle(i)` is where item `i` has its middle as if they weren't there.
 * Middles grow along the list, so they are asked by halving: a lane of hundreds is measured in a
 * few places. */
export function indexAt(count: number, holes: readonly number[], middle: (i: number) => number, y: number): number {
  const at = firstWhere(0, count, (i) => {
    while (holes.includes(i)) i++
    return i >= count || middle(i) >= y
  })
  return at - holes.filter((h) => h < at).length
}

/** Within this many pixels of a list's end, a dragged card scrolls the list. */
export const EDGE = 48
/** The most a list scrolls in one frame. */
export const MAX_STEP = 16

/** How far a list from `start` to `end` scrolls in one frame for a pointer at `pos`: toward the
 * end it is near (negative toward the start), faster nearer the edge and past it, and not at all
 * in between. A short list's two ends share it. */
export function edgeStep(pos: number, start: number, end: number): number {
  const zone = Math.min(EDGE, (end - start) / 2)
  if (!(zone > 0)) return 0
  const fromStart = pos - start
  const fromEnd = end - pos
  const speed = (inside: number) => Math.ceil(MAX_STEP * Math.min(1, (zone - inside) / zone))
  if (fromStart < zone && fromStart < fromEnd) return -speed(fromStart)
  if (fromEnd < zone && fromEnd < fromStart) return speed(fromEnd)
  return 0
}

// --- The wheel while dragging ---

/** How far a line of a wheel's turn scrolls, in pixels: a notch of three lines then scrolls about
 * what a browser scrolls for a notch it counts in pixels. */
export const WHEEL_LINE = 40

/** How far a wheel's turn scrolls a lane's list `down` pixels tall and a board `across` wide, in
 * pixels: lines and pages as pixels, and a turn with Shift held sideways, as the browser scrolls
 * them when no card is dragged. */
export function wheelStep(
  e: { deltaX: number; deltaY: number; deltaMode: number; shiftKey: boolean },
  across: number,
  down: number,
): { x: number; y: number } {
  const unit = (page: number) => (e.deltaMode === 1 ? WHEEL_LINE : e.deltaMode === 2 ? page : 1)
  const sideways = e.shiftKey && e.deltaX === 0
  return { x: (sideways ? e.deltaY : e.deltaX) * unit(across), y: sideways ? 0 : e.deltaY * unit(down) }
}

// --- Drawing a long lane ---

/** What a lane draws at once: more cards than the tallest screen shows. */
export const FIRST_BATCH = 50
/** What it draws more each frame after, until it has drawn them all: a batch small enough that
 * the frames go on time, so a board of hundreds shows at once and fills in smoothly. */
export const NEXT_BATCH = 25

/** The cards a lane draws now, when it may draw `limit`. */
export function drawnCards<T>(cards: readonly T[], limit: number): readonly T[] {
  return cards.length <= limit ? cards : cards.slice(0, limit)
}

/** What a lane of `count` cards may draw on the next frame, having been allowed `limit`: a batch
 * more while cards wait; once all are drawn, a first batch more than it holds, so a few new cards
 * show at once and many come a batch a frame. */
export function nextLimit(count: number, limit: number): number {
  return count > limit ? limit + NEXT_BATCH : count + FIRST_BATCH
}

/** The slot's key among a lane's cards; card ids are UUIDs, so it is never one of theirs. */
export const SLOT = 'slot'

export type LaneItem<T> = { key: string; task: T; away: boolean } | { key: typeof SLOT; task: null; away: false }

/** A lane's cards as drawn: the dragged card keeps its place in the page but is away (out of
 * sight, taking no room), and the slot opens before the `slot`-th of the other cards. A card that
 * hasn't changed is drawn from the same item as before (records that don't change keep their
 * object), so as the slot moves the page redraws only it, not every card of the lane. */
export function laneItems<T extends { id: string }>(
  cards: readonly T[],
  dragged: string | null,
  slot: number | null,
): LaneItem<T>[] {
  const items: LaneItem<T>[] = []
  let others = 0
  for (const task of cards) {
    const away = task.id === dragged
    if (!away) {
      if (others === slot) items.push(SLOT_ITEM)
      others++
    }
    items.push(itemOf(task, away))
  }
  if (slot !== null && slot >= others) items.push(SLOT_ITEM)
  return items
}

const SLOT_ITEM = Object.freeze({ key: SLOT, task: null, away: false } as const)
const shown = new WeakMap<object, LaneItem<never>>()
const away = new WeakMap<object, LaneItem<never>>()

function itemOf<T extends { id: string }>(task: T, isAway: boolean): LaneItem<T> {
  const made = isAway ? away : shown
  let item = made.get(task) as LaneItem<T> | undefined
  if (item === undefined) {
    item = { key: task.id, task, away: isAway }
    made.set(task, item as LaneItem<never>)
  }
  return item
}

// --- Lanes ---

/** A lane's title shows its status only when its name doesn't already say it (M2). */
export function showsStatus(lane: LaneRecord): boolean {
  return trim(lane.name) !== STATUS_TITLES[lane.status]
}

/** Where a new work item goes when no lane is chosen: the first To Do lane, else the first lane,
 * as the server does. */
export function defaultLane(lanes: readonly LaneRecord[]): LaneRecord | undefined {
  return lanes.find((l) => l.status === 'todo') ?? lanes[0]
}

/** The board as it is now, with each lane that shows the same as before kept as it was (the same
 * object), and the whole board too when nothing changed: the page then redraws only the lanes
 * that changed. */
export function keepLanes(before: LaneView[], now: LaneView[]): LaneView[] {
  const old = new Map(before.map((v) => [v.lane.id, v]))
  let unchanged = before.length === now.length
  const kept = now.map((v, i) => {
    const was = old.get(v.lane.id)
    const same =
      was !== undefined &&
      was.lane === v.lane &&
      was.total === v.total &&
      was.hidden === v.hidden &&
      was.cards.length === v.cards.length &&
      was.cards.every((card, j) => card === v.cards[j])
    if (!same || before[i] !== was) unchanged = false
    return same ? was : v
  })
  return unchanged ? before : kept
}

/** The lanes Kanban shows: without the Backlog ones when Settings leave out the backlog column (the
 * List shows every lane). */
export function kanbanLanes(views: LaneView[], backlogColumn: boolean): LaneView[] {
  return backlogColumn ? views : views.filter((v) => v.lane.status !== 'backlog')
}

// --- Filters ---

/** A choice in a select: what it holds, and what it says. */
export interface Choice {
  value: string
  text: string
}

/** An assignee filter as a select holds it. */
export function assigneeValue(a: AssigneeFilter): string {
  return typeof a === 'string' ? a : `person:${a.person}`
}

export function assigneeOf(value: string): AssigneeFilter {
  if (value === 'me' || value === 'unassigned') return value
  return value.startsWith('person:') ? { person: value.slice('person:'.length) } : 'anyone'
}

/** Anyone, me, unassigned, then the people who can be assigned in the project. A person chosen
 * before who can't be assigned any more stays on the list, so the filter still says who it is. */
export function assigneeChoices(snap: Snapshot, project: string, current: AssigneeFilter): Choice[] {
  const people = assignable(snap, project)
  const choices: Choice[] = [
    { value: 'anyone', text: 'Anyone' },
    { value: 'me', text: 'Me' },
    { value: 'unassigned', text: 'Unassigned' },
    ...people.map((p) => ({ value: assigneeValue({ person: p.id }), text: p.name })),
  ]
  if (typeof current !== 'string' && !people.some((p) => p.id === current.person)) {
    choices.push({ value: assigneeValue(current), text: snap.people[current.person]?.name ?? 'Someone' })
  }
  return choices
}

export function labelChoices(snap: Snapshot, project: string): Choice[] {
  return [{ value: '', text: 'Any label' }, ...labels(snap, project).map((l) => ({ value: l.id, text: l.name }))]
}

export function moduleChoices(snap: Snapshot, project: string): Choice[] {
  return [{ value: '', text: 'Any module' }, ...modules(snap, project).map((m) => ({ value: m.id, text: m.name }))]
}

/** Every priority, the most urgent first (M2). */
export const PRIORITY_CHOICES: readonly Choice[] = [
  { value: '', text: 'Any priority' },
  ...[...PRIORITIES].reverse().map((p: Priority) => ({ value: p, text: PRIORITY_TITLES[p] })),
]

/** The filter as it can apply now: a label or module that is gone (deleted, or another project's)
 * counts as none, instead of hiding every card. */
export function shownFilter(snap: Snapshot, project: string, f: Filter): Filter {
  const shown = { ...f }
  if (f.label != null && snap.labels[f.label]?.project_id !== project) shown.label = null
  if (f.module != null && snap.modules[f.module]?.project_id !== project) shown.module = null
  return shown
}

// --- New work item ---

/** What the New work item form holds. */
export interface NewTaskFields {
  title: string
  notes: string
  lane: string
  kind: TaskKind
  priority: Priority
  /** A person's id, or '' for nobody. */
  assignee: string
  /** As a date field gives it: `YYYY-MM-DD`, or '' when empty or only partly filled in. */
  due: string
  /** False while the date field holds only part of a date (its value is '' then). */
  dueComplete: boolean
}

/** The work item the form makes, with the id made here, or what is wrong with the form. It goes to
 * the top of its lane when `onTop` (Settings' "Add new work items to the"), else to the bottom. */
export function newTask(fields: NewTaskFields, project: string, id: string, onTop: boolean): NewTask | string {
  const title = requiredText(fields.title)
  if (title === null) return 'A work item needs a title.'
  if (!fields.dueComplete) return 'Finish the due date, or clear it.'
  if (fields.due !== '' && !validDate(fields.due)) return 'Due dates are YYYY-MM-DD.'
  return {
    id,
    project_id: project,
    lane_id: fields.lane,
    title,
    notes: fields.notes,
    kind: fields.kind,
    priority: fields.priority,
    due_date: fields.due === '' ? null : fields.due,
    module_id: null,
    label_ids: [],
    assignee_id: fields.assignee === '' ? null : fields.assignee,
    on_top: onTop,
  }
}
