// The work item sheet's rules (M2's task sheet, with the prototype's words): what leaving a field
// saves, the choices its selects offer, and how its history reads.
import type { Choice } from './board'
import { storable, type Named } from './state/chat-rules'
import type { Op } from './state/ops'
import { assignable, labels } from './state/query'
import { requiredText, validDate } from './state/rules'
import type { Snapshot } from './types/Snapshot'
import type { TaskRecord } from './types/TaskRecord'

// --- Fields. Each compares what it holds with what it last showed of the item (`shown`): only a
// difference is an edit, so a change someone else made meanwhile isn't saved over by accident. ---

/** What leaving the title saves: the title typed, trimmed (as the server keeps it), when it was
 * edited; or 'restore' when it was emptied, and the field gets the title back. */
export function titleEdit(typed: string, shown: string, current: string): { save: string } | 'restore' | null {
  const title = requiredText(typed)
  if (title === null) return 'restore'
  return typed !== shown && title !== current ? { save: title } : null
}

/** What leaving the notes saves: the notes as typed, when they were edited. */
export function notesEdit(typed: string, shown: string, current: string): string | null {
  return typed !== shown && typed !== current ? typed : null
}

/** The notes box shows people and pages by name, as a message being edited does (`readable`), and
 * `named` says which mention each name stands for. What it holds, as stored: the notes it showed
 * (`shown`) while its text is what it showed then (`boxShown`), so a name typed by hand there stays
 * text; once edited, its names written as their mentions. */
export function storedNotes(box: string, boxShown: string, named: readonly Named[], shown: string): string {
  return box === boxShown ? shown : storable(box, named)
}

/** What leaving the due date saves (null clears it), or why it can't. A date field's value is ''
 * while it holds only part of a date, so `complete` says which. */
export function dueEdit(
  typed: string,
  complete: boolean,
  shown: string,
  current: string | null,
): { save: string | null } | { error: string } | null {
  if (!complete) return { error: 'Finish the due date, or clear it.' }
  if (typed !== '' && !validDate(typed)) return { error: 'Due dates are YYYY-MM-DD.' }
  const date = typed === '' ? null : typed
  return typed !== shown && date !== current ? { save: date } : null
}

/** The labels a work item has after one is ticked or unticked, in the project's order. */
export function toggledLabels(snap: Snapshot, task: TaskRecord, label: string): string[] {
  const has = task.label_ids.includes(label)
  const ids = has ? task.label_ids.filter((l) => l !== label) : [...task.label_ids, label]
  const order = labels(snap, task.project_id).map((l) => l.id)
  return ids.sort((a, b) => order.indexOf(a) - order.indexOf(b))
}

/** A status chosen in the sheet moves the item to the top of that lane, as the server's status
 * change does. */
export function laneMove(task: TaskRecord, lane: string): Op | null {
  return lane === task.lane_id ? null : { type: 'MoveTask', id: task.id, lane_id: lane, after: null, before: null }
}

/** No one, then the people who can edit the project; an assignee who no longer can stays shown
 * while they are assigned. */
export function assigneeOptions(snap: Snapshot, task: TaskRecord): Choice[] {
  const people = assignable(snap, task.project_id)
  const current = task.assignee_id === null ? undefined : snap.people[task.assignee_id]
  if (current !== undefined && !people.some((p) => p.id === current.id)) people.push(current)
  return [{ value: '', text: 'None' }, ...people.map((p) => ({ value: p.id, text: p.name }))]
}

// --- History, newest first, as the server sends it. ---

/** The field an entry changed, as a heading: "Created", "Due date". */
export function changeTitle(field: string): string {
  return field.charAt(0).toUpperCase() + field.slice(1)
}

/** A value before or after: "None" for nothing. */
export function changeValue(value: string): string {
  return value === '' ? 'None' : value
}

/** Whether an entry shows what changed from and to. "Created" says its lane instead; archiving
 * and restoring have no values. */
export function showsValues(field: string): boolean {
  return field !== 'created' && field !== 'archived' && field !== 'restored'
}

const SHORT_DATE = new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric' })
const SHORT_DATE_YEAR = new Intl.DateTimeFormat('en', { month: 'short', day: 'numeric', year: 'numeric' })
const FULL_TIME = new Intl.DateTimeFormat('en', { dateStyle: 'medium', timeStyle: 'short' })

/** When, as the prototype says it: "just now", "5m ago", "3h ago", then "Dec 5", with the year
 * when it isn't this one. */
export function ago(at: string, now: Date): string {
  const then = new Date(at)
  const minutes = Math.round((now.getTime() - then.getTime()) / 60_000)
  if (minutes < 1) return 'just now'
  if (minutes < 60) return `${minutes}m ago`
  if (minutes < 1440) return `${Math.round(minutes / 60)}h ago`
  return (then.getFullYear() === now.getFullYear() ? SHORT_DATE : SHORT_DATE_YEAR).format(then)
}

/** The time in full, for when "3h ago" isn't enough: "Dec 8, 2026, 2:05 PM". */
export function fullTime(at: string): string {
  return FULL_TIME.format(new Date(at))
}
