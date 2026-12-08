import { describe, expect, it } from 'vitest'
import { ApiError } from '../api'
import type { Snapshot } from '../types/Snapshot'
import type { TaskRecord } from '../types/TaskRecord'
import {
  deepFreeze,
  event,
  GUEST,
  MEMBER,
  OWNER,
  SECRET,
  T0,
  TODO,
  uid,
  VIEWER,
  WEB,
  world,
} from './fixtures'
import { request, type Op } from './ops'
import { board, taskRef } from './query'
import { Store, type PerformCmd } from './store'

function live(me: number, snap: Snapshot = world(me)): Store {
  const s = new Store()
  s.receive({ type: 'snapshot', snapshot: snap }, T0)
  s.receive({ type: 'status', conn: 'live' }, T0)
  return s
}

function rename(id: number, title: string): Op {
  return { type: 'UpdateTask', id: uid(id), patch: { title } }
}

/** The command a change is sent with; the test fails if it was refused. */
function begun(s: Store, op: Op, now = T0): PerformCmd {
  const cmd = s.begin(op, now)
  if (typeof cmd === 'string') throw new Error(`refused: ${cmd}`)
  return cmd
}

function title(s: Store, id: number): string {
  return s.shown!.tasks[uid(id)]!.title
}

function serverCopy(s: Store, id: number, title: string): TaskRecord {
  return { ...s.replica!.tasks[uid(id)]!, title }
}

function apiError(status: number, code: string, details: unknown = null): ApiError {
  return new ApiError(status, code, 'No.', undefined, details)
}

describe('the store', () => {
  it('shows a change at once and keeps it until its event arrives', () => {
    const s = live(OWNER)
    const cmd = begun(s, rename(11, 'Header v2'))
    expect(title(s, 11), 'shown before the server answers').toBe('Header v2')
    expect(s.replica!.tasks[uid(11)]!.title, 'the replica is the server’s').toBe('Header')
    s.receive({ type: 'done', op: cmd.op, seq: 11 }, T0)
    expect(title(s, 11), 'accepted but its event is still on the way: no flicker back').toBe('Header v2')
    s.receive({ type: 'events', events: [event(11, OWNER, 'task.updated', serverCopy(s, 11, 'Header v2'))] }, T0)
    expect(s.pendingCount).toBe(0)
    expect(s.shown).toEqual(s.replica)
  })

  it('settles a change by an event that beats its answer too', () => {
    const s = live(OWNER)
    const cmd = begun(s, rename(11, 'Header v2'))
    s.receive({ type: 'events', events: [event(11, OWNER, 'task.updated', serverCopy(s, 11, 'Header v2'))] }, T0)
    expect(s.pendingCount, 'kept until the answer comes').toBe(1)
    s.receive({ type: 'done', op: cmd.op, seq: 11 }, T0)
    expect(s.pendingCount).toBe(0)
    expect(title(s, 11)).toBe('Header v2')
  })

  it('settles a change that wrote no event with its answer', () => {
    const s = live(OWNER)
    const cmd = begun(s, rename(11, 'Header'))
    s.receive({ type: 'done', op: cmd.op, seq: null }, T0)
    expect(s.pendingCount).toBe(0)
  })

  it('settles a change only by its own event', () => {
    const s = live(OWNER)
    // Someone else's older event about the same task does not undo my accepted change.
    const mine = begun(s, rename(11, 'Mine'))
    s.receive({ type: 'done', op: mine.op, seq: 12 }, T0)
    s.receive({ type: 'events', events: [event(11, MEMBER, 'task.updated', serverCopy(s, 11, 'Theirs'))] }, T0)
    expect(title(s, 11), 'my change is newer than theirs').toBe('Mine')
    // My earlier change's event does not settle my later change to the same task.
    const later = begun(s, rename(11, 'Mine again'))
    s.receive({ type: 'events', events: [event(12, OWNER, 'task.updated', serverCopy(s, 11, 'Mine'))] }, T0)
    expect(s.pendingCount).toBe(1)
    s.receive({ type: 'done', op: later.op, seq: 13 }, T0)
    expect(title(s, 11), 'its own event (13) has not come yet').toBe('Mine again')
    s.receive({ type: 'events', events: [event(13, OWNER, 'task.updated', serverCopy(s, 11, 'Mine again'))] }, T0)
    expect(s.pendingCount).toBe(0)
    expect(title(s, 11)).toBe('Mine again')
  })

  it('takes a refused change back and says why, once', () => {
    const s = live(OWNER)
    const cmd = begun(s, rename(11, 'Nope'))
    s.receive({ type: 'failed', op: cmd.op, error: apiError(422, 'invalid') }, T0)
    expect(title(s, 11)).toBe('Header')
    expect(s.takeNotices()).toEqual([{ type: 'refused', message: 'No.', op: rename(11, 'Nope') }])
    expect(s.takeNotices(), 'each notice is told once').toEqual([])
  })

  it('words a change the server never got', () => {
    const s = live(OWNER)
    const cmd = begun(s, rename(11, 'Nope'))
    s.receive({ type: 'failed', op: cmd.op, error: new ApiError(0, 'offline', 'Can’t reach the server.') }, T0)
    expect(s.takeNotices()).toEqual([
      { type: 'refused', message: 'The server could not be reached; the change was not saved.', op: rename(11, 'Nope') },
    ])
  })

  it('keeps both texts when notes were saved by someone else meanwhile', () => {
    const s = live(OWNER)
    const cmd = begun(s, { type: 'UpdateTask', id: uid(11), patch: { notes: 'my text', notes_version: 0 } })
    const error = apiError(409, 'notes_conflict', { notes: 'their text', notes_version: 3 })
    s.receive({ type: 'failed', op: cmd.op, error }, T0)
    expect(s.takeNotices()).toEqual([
      { type: 'notes-conflict', task: uid(11), mine: 'my text', theirs: 'their text', theirsVersion: 3 },
    ])
  })

  it('changes nothing offline or before loading', () => {
    const s = new Store()
    expect(s.begin(rename(11, 'x'), T0)).toBe('not-loaded')
    s.receive({ type: 'snapshot', snapshot: world(OWNER) }, T0)
    expect(s.begin(rename(11, 'x'), T0), 'connecting is not live yet').toBe('offline')
    s.receive({ type: 'status', conn: 'live' }, T0)
    s.receive({ type: 'status', conn: 'offline' }, T0)
    expect(s.writable).toBe(false)
    expect(s.begin(rename(11, 'x'), T0)).toBe('offline')
    expect(title(s, 11), 'the last state stays shown, read-only').toBe('Header')
  })

  it('keeps when the session tries again while offline, for the page to count down', () => {
    const s = new Store()
    expect(s.retryAt).toBeNull()
    s.receive({ type: 'status', conn: 'offline', retryAt: T0 + 2000 }, T0)
    expect(s.retryAt).toBe(T0 + 2000)
    s.receive({ type: 'status', conn: 'connecting' }, T0)
    expect(s.retryAt).toBeNull()
  })

  it('refuses a viewer’s change before anything is sent', () => {
    let s = live(VIEWER)
    expect(s.begin(rename(11, 'x'), T0)).toBe('not-allowed')
    const pin: Op = { type: 'Pin', project_id: uid(WEB), kind: 'task', item_id: uid(11) }
    expect(typeof s.begin(pin, T0), 'anyone who can view a project can pin from it').toBe('object')
    s = live(GUEST)
    const project: Op = {
      type: 'CreateProject',
      project: { id: uid(500), name: 'Mine', key: '', visibility: 'open', color: 'blue' },
    }
    expect(s.begin(project, T0), 'guests don’t create projects').toBe('not-allowed')
    s = live(MEMBER)
    expect(s.begin({ type: 'ArchiveProject', id: uid(WEB) }, T0), 'editors don’t archive').toBe('not-allowed')
  })

  it('drops an accepted change whose event never comes, later', () => {
    const s = live(OWNER)
    const cmd = begun(s, rename(11, 'Header v2'))
    s.receive({ type: 'done', op: cmd.op, seq: 50 }, T0)
    s.tick(T0 + 5_000)
    expect(s.pendingCount).toBe(1)
    s.tick(T0 + 16_000)
    expect(s.pendingCount).toBe(0)
  })

  it('settles on a reload the accepted changes it holds, and keeps the unanswered ones', () => {
    const s = live(OWNER)
    const a = begun(s, rename(11, 'A'))
    begun(s, rename(12, 'B'))
    s.receive({ type: 'done', op: a.op, seq: 15 }, T0)
    const snap = world(OWNER)
    snap.tasks[uid(11)] = { ...snap.tasks[uid(11)]!, title: 'A' }
    snap.head_seq = 40
    s.receive({ type: 'snapshot', snapshot: snap }, T0)
    expect(s.pendingCount).toBe(1)
    expect(title(s, 11)).toBe('A')
    expect(title(s, 12), 'still on its way').toBe('B')
  })

  it('shows a new work item on top of its lane, without a number', () => {
    const s = live(MEMBER)
    const cmd = begun(s, {
      type: 'CreateTask',
      task: {
        id: uid(77),
        project_id: uid(WEB),
        lane_id: uid(TODO),
        title: '  Contact form ',
        notes: '',
        kind: 'feature',
        priority: 'high',
        due_date: null,
        module_id: null,
        label_ids: [],
        assignee_id: uid(MEMBER),
        on_top: true,
      },
    })
    const shown = s.shown!
    const lanes = board(shown, uid(WEB), {}, null)
    expect(lanes[1]!.cards.map((t) => t.title)).toEqual(['Contact form', 'Header', 'Footer'])
    expect(taskRef(shown, shown.tasks[uid(77)]!)).toBe('WEB-…')
    const req = request(cmd.change, uid(9))
    expect(req.path).toBe(`/projects/${uid(WEB)}/tasks`)
    const body = req.body as Record<string, unknown>
    expect(body.id, 'the client makes the id, so a retry can’t create it twice').toBe(uid(77))
    expect('project_id' in body).toBe(false)
  })

  it('moves a card between its anchors and sends anchors, not indexes', () => {
    const s = live(OWNER)
    const cmd = begun(s, { type: 'MoveTask', id: uid(14), lane_id: uid(TODO), after: uid(11), before: uid(12) })
    const lanes = board(s.shown!, uid(WEB), {}, null)
    expect(lanes[1]!.cards.map((t) => t.title)).toEqual(['Header', 'Logo', 'Footer'])
    expect(lanes[3]!.cards).toEqual([])
    expect(request(cmd.change, uid(9)).body).toEqual({ lane_id: uid(TODO), after: uid(11), before: uid(12) })
  })

  it('asks for a project’s bundle when access is granted, and for a reload after an import', () => {
    const s = live(GUEST)
    const grant = event(11, OWNER, 'access.project_granted', { user_id: uid(GUEST), project_id: uid(SECRET) })
    expect(s.receive({ type: 'events', events: [grant] }, T0)).toEqual([{ type: 'fetch-bundle', project: uid(SECRET) }])
    expect(s.receive({ type: 'events', events: [event(12, OWNER, 'import.done', {})] }, T0)).toEqual([
      { type: 'reload' },
    ])
    const old = event(5, OWNER, 'task.deleted', { id: uid(11) })
    expect(s.receive({ type: 'events', events: [old] }, T0)).toEqual([])
    expect(uid(11) in s.shown!.tasks, 'an event already applied is ignored').toBe(true)
  })

  it('applies a burst of events at once and asks for each thing once', () => {
    const s = live(OWNER)
    const revision = s.revision
    const events = [
      event(11, OWNER, 'task.updated', serverCopy(s, 11, 'One')),
      event(12, OWNER, 'import.done', {}),
      event(13, OWNER, 'task.updated', serverCopy(s, 12, 'Two')),
      event(14, OWNER, 'import.done', {}),
    ]
    expect(s.receive({ type: 'events', events }, T0)).toEqual([{ type: 'reload' }])
    expect([title(s, 11), title(s, 12), s.replica!.head_seq]).toEqual(['One', 'Two', 14])
    expect(s.revision, 'shown once').toBe(revision + 1)
  })

  it('never changes what it showed before: each change shows a new snapshot', () => {
    const s = live(OWNER)
    const first = deepFreeze(s.shown!)
    const cmd = begun(s, rename(11, 'Header v2'))
    const second = deepFreeze(s.shown!)
    expect(second).not.toBe(first)
    expect(first.tasks[uid(11)]!.title).toBe('Header')
    expect(second.tasks[uid(12)], 'what didn’t change is the same record').toBe(first.tasks[uid(12)])
    s.receive({ type: 'events', events: [event(11, OWNER, 'task.updated', serverCopy(s, 11, 'Header v2'))] }, T0)
    s.receive({ type: 'done', op: cmd.op, seq: 11 }, T0)
    s.receive({ type: 'events', events: [event(12, OWNER, 'task.deleted', { id: uid(12) })] }, T0)
    expect(second.tasks[uid(11)]!.title).toBe('Header v2')
    expect(uid(12) in second.tasks).toBe(true)
    expect(uid(12) in s.shown!.tasks).toBe(false)
    expect(s.shown!.tasks[uid(13)]).toBe(first.tasks[uid(13)])
  })

  it('tells whoever listens about every change to what is shown', () => {
    const s = live(OWNER)
    let told = 0
    s.listen(() => told++)
    begun(s, rename(11, 'x'))
    s.receive({ type: 'status', conn: 'offline' }, T0)
    expect(told).toBe(2)
  })
})
