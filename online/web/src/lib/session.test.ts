import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { ApiError, type Answer } from './api'
import {
  ANSWER_MS,
  CLOSE_SIGNED_OUT,
  CLOSE_SLOW,
  MAX_BACKOFF,
  QUIET_MS,
  Session,
  liveUrl,
  type Requester,
} from './session'
import type { MadeLink } from './state/calls'
import { event, GUEST, OWNER, SECRET, T0, t0, task, TODO, uid, world } from './state/fixtures'
import type { Op } from './state/ops'
import { ACK_WAIT, Store, type Conn } from './state/store'
import type { ClientFrame } from './types/ClientFrame'
import type { ProjectBundle } from './types/ProjectBundle'
import type { Snapshot } from './types/Snapshot'

const WS = uid(9)
const SNAPSHOT = `GET /workspaces/${WS}/snapshot`

/** A WebSocket the test drives by hand. */
class FakeSocket {
  readyState = 0
  sent: ClientFrame[] = []
  closedWith: number | null = null
  onmessage: ((message: { data: string }) => void) | null = null
  onclose: ((event: { code: number }) => void) | null = null
  readonly url: string

  constructor(url: string) {
    this.url = url
  }

  send(text: string) {
    if (this.readyState !== 1) throw new Error('not open')
    this.sent.push(JSON.parse(text) as ClientFrame)
  }
  close(code: number) {
    this.closedWith = code
    this.readyState = 3
  }
  /** The server's side. */
  hello(head = 10) {
    this.readyState = 1
    this.receive({ t: 'hello', conn_id: 'c', head_seq: head })
  }
  receive(frame: object) {
    this.onmessage?.({ data: JSON.stringify(frame) })
  }
  drop(code = 1006) {
    this.readyState = 3
    this.onclose?.({ code })
  }
}

/** An answer the test gives when it wants to. */
function later<T>() {
  let give!: (value: T) => void
  let fail!: (error: unknown) => void
  const promise = new Promise<T>((resolve, reject) => {
    give = resolve
    fail = reject
  })
  return { promise, give, fail }
}

const answer = (data: unknown, seq: number | null = null): Promise<Answer<unknown>> => Promise.resolve({ data, seq })
const unreachable = () => new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again.")

type Handler = (body: unknown) => Promise<Answer<unknown>>

function harness(me = OWNER, routes: Record<string, Handler> = {}) {
  const store = new Store()
  const sockets: FakeSocket[] = []
  const calls: string[] = []
  const lives: [string, unknown][] = []
  const statuses: Conn[] = []
  const snapshots: Snapshot[] = []
  const server: Record<string, Handler> = {
    [SNAPSHOT]: () => {
      const snap = world(me)
      snapshots.push(snap)
      return answer(snap)
    },
    'GET /me': () => answer({}),
    ...routes,
  }
  const request: Requester = (method, path, body) => {
    const route = `${method} ${path}`
    calls.push(route)
    const handler = server[route]
    if (handler === undefined) throw new Error(`no answer for ${route}`)
    return handler(body)
  }
  store.listen(() => {
    if (statuses.at(-1) !== store.conn) statuses.push(store.conn)
  })
  const session = new Session({
    workspace: WS,
    store,
    request,
    open: (url) => {
      const socket = new FakeSocket(url)
      sockets.push(socket)
      return socket as unknown as WebSocket
    },
    location: { protocol: 'https:', host: 'board.example.com' },
    onLive: (kind, data) => lives.push([kind, data]),
  })
  session.start()
  return {
    store,
    session,
    server,
    sockets,
    calls,
    lives,
    statuses,
    snapshots,
    last: () => sockets.at(-1)!,
    /** Lets the session take what came in. (The fake clock runs a timer set to 0 ms inside
     * another timer 1 ms later.) */
    settle: () => vi.advanceTimersByTimeAsync(1),
  }
}

/** A session that is live, from the snapshot of `world(me)`. */
async function live(me = OWNER, routes: Record<string, Handler> = {}) {
  const h = harness(me, routes)
  await h.settle()
  h.last().hello()
  await h.settle()
  expect(h.store.conn).toBe('live')
  return h
}

const ev = (seq: number, kind: string, data: unknown) => ({ t: 'ev', ...event(seq, OWNER, kind, data) })
const title = (snap: Snapshot | null, n: number) => snap?.tasks[uid(n)]?.title

beforeEach(() => {
  vi.useFakeTimers({ now: T0 })
})

afterEach(() => {
  vi.useRealTimers()
})

describe('the live session', () => {
  it('goes to the workspace over wss when the page is https, ws otherwise', () => {
    expect(liveUrl('w', { protocol: 'https:', host: 'board.example.com' })).toBe(
      'wss://board.example.com/api/v1/workspaces/w/ws',
    )
    expect(liveUrl('w', { protocol: 'http:', host: '127.0.0.1:8787' })).toBe(
      'ws://127.0.0.1:8787/api/v1/workspaces/w/ws',
    )
  })

  it('loads the snapshot while the socket opens, and resumes after it once greeted', async () => {
    const snapshot = later<Answer<unknown>>()
    const h = harness(OWNER, { [SNAPSHOT]: () => snapshot.promise })
    expect(h.last().url).toBe(`wss://board.example.com/api/v1/workspaces/${WS}/ws`)
    await h.settle()
    expect(h.calls).toEqual([SNAPSHOT])
    // Greeted before the snapshot came: the resume waits for it, and names its seq.
    h.last().hello(50)
    await h.settle()
    expect(h.last().sent).toEqual([])
    expect(h.store.conn).toBe('connecting')
    snapshot.give({ data: world(OWNER), seq: null })
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 10 }])
    expect(h.store.conn).toBe('live')
    expect(title(h.store.shown, 11)).toBe('Header')
  })

  it('gives a burst of events to the store at once, and resumes from the last one after a drop', async () => {
    const h = await live()
    let shown = 0
    h.store.listen(() => shown++)
    for (const [seq, n, name] of [[11, 11, 'Header v2'], [12, 12, 'Footer v2'], [13, 11, 'Header v3']] as const) {
      h.last().receive(ev(seq, 'task.updated', { ...task(n, TODO, n - 10, name, 'a') }))
    }
    await h.settle()
    expect(shown).toBe(1)
    expect([title(h.store.shown, 11), title(h.store.shown, 12)]).toEqual(['Header v3', 'Footer v2'])

    h.last().drop()
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.store.shown, 'what was shown stays').not.toBeNull()
    await vi.advanceTimersByTimeAsync(1000)
    expect(h.sockets).toHaveLength(2)
    h.last().hello(20)
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 13 }])
    expect(h.calls.filter((c) => c === SNAPSHOT), 'no second snapshot').toHaveLength(1)
    expect(h.statuses).toEqual(['connecting', 'live', 'offline', 'connecting', 'live'])
  })

  it('reloads when the server says its cursor is too old, and resumes from the new snapshot', async () => {
    const h = await live()
    h.server[SNAPSHOT] = () => answer({ ...world(OWNER), head_seq: 70 })
    h.last().receive({ t: 'resync', head_seq: 70 })
    await h.settle()
    expect(h.calls.filter((c) => c === SNAPSHOT)).toHaveLength(2)
    expect(h.last().sent.at(-1)).toEqual({ t: 'resume', after_seq: 70 })
    expect(h.store.replica?.head_seq).toBe(70)
  })

  it('reloads when the store asks, as when this person’s own role changed', async () => {
    const h = await live()
    const me = world(OWNER).people[uid(OWNER)]!
    h.server[SNAPSHOT] = () => answer({ ...world(OWNER), head_seq: 30 })
    h.last().receive(ev(11, 'member.updated', { user_id: me.id, person: { ...me, role: 'admin' } }))
    await h.settle()
    expect(h.calls.filter((c) => c === SNAPSHOT)).toHaveLength(2)
    expect(h.last().sent.at(-1)).toEqual({ t: 'resume', after_seq: 30 })
  })

  it('fetches a project’s bundle when let in, and applies what came meanwhile after it', async () => {
    const bundle = later<Answer<unknown>>()
    const route = `GET /projects/${uid(SECRET)}/snapshot`
    const h = await live(GUEST, { [route]: () => bundle.promise })
    h.last().receive(ev(11, 'access.project_granted', { user_id: uid(GUEST), project_id: uid(SECRET) }))
    await h.settle()
    expect(h.calls.at(-1)).toBe(route)
    // A change to the project comes while its bundle is on its way; the bundle was read before it.
    h.last().receive(ev(12, 'task.updated', { ...task(21, 201, 1, 'Secret plan v2', 'a') }))
    await h.settle()
    expect(h.store.shown?.projects[uid(SECRET)]).toBeUndefined()
    const secret = world(OWNER)
    const full: ProjectBundle = {
      head_seq: 11,
      project: secret.projects[uid(SECRET)]!,
      project_members: [],
      lanes: [secret.lanes[uid(201)]!],
      labels: [],
      modules: [],
      tasks: [secret.tasks[uid(21)]!],
      channel: null,
      read: null,
      docs: [],
      leases: [],
    }
    bundle.give({ data: full, seq: null })
    await h.settle()
    expect(h.store.shown?.projects[uid(SECRET)]?.name).toBe('Secret')
    expect(title(h.store.shown, 21), 'the later change is not undone by the bundle').toBe('Secret plan v2')
    expect(h.store.replica?.head_seq).toBe(12)
  })

  it('takes a bundle that is gone again as nothing: the event that takes access away follows', async () => {
    const route = `GET /projects/${uid(SECRET)}/snapshot`
    const h = await live(GUEST, { [route]: () => Promise.reject(new ApiError(404, 'not_found', 'Not found.')) })
    h.last().receive(ev(11, 'access.project_granted', { user_id: uid(GUEST), project_id: uid(SECRET) }))
    await h.settle()
    expect(h.calls.at(-1)).toBe(route)
    expect(h.store.conn).toBe('live')
    expect(h.sockets).toHaveLength(1)
  })

  it('starts again from a snapshot when a bundle could not be fetched', async () => {
    const route = `GET /projects/${uid(SECRET)}/snapshot`
    const h = await live(GUEST, { [route]: () => Promise.reject(unreachable()) })
    h.last().receive(ev(11, 'access.project_granted', { user_id: uid(GUEST), project_id: uid(SECRET) }))
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
    await vi.advanceTimersByTimeAsync(1000)
    await h.settle()
    expect(h.calls.filter((c) => c === SNAPSHOT), 'the project would be missing otherwise').toHaveLength(2)
    h.last().hello(30)
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 10 }])
  })

  it('tries again after 1, 2, 4, 8, 16 and then every 30 seconds, and after 1 second again once it was live', async () => {
    const h = await live()
    const waits: number[] = []
    for (let n = 0; n < 8; n++) {
      const before = h.sockets.length
      h.last().drop()
      await h.settle()
      let waited = 0
      while (h.sockets.length === before) {
        await vi.advanceTimersByTimeAsync(500)
        waited += 500
      }
      waits.push(waited / 1000)
      await h.settle()
    }
    expect(waits).toEqual([1, 2, 4, 8, 16, MAX_BACKOFF, MAX_BACKOFF, MAX_BACKOFF])
    h.last().hello()
    await h.settle()
    h.last().drop()
    await vi.advanceTimersByTimeAsync(999)
    expect(h.sockets).toHaveLength(9)
    await vi.advanceTimersByTimeAsync(1)
    expect(h.sockets).toHaveLength(10)
  })

  it('says when it will try again, and forgets it once it tries', async () => {
    const h = await live()
    expect(h.store.retryAt).toBeNull()
    let at = Date.now()
    h.last().drop()
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.store.retryAt).toBe(at + 1000)
    await vi.advanceTimersByTimeAsync(1000)
    expect(h.store.conn).toBe('connecting')
    expect(h.store.retryAt).toBeNull()
    at = Date.now()
    h.last().drop()
    await h.settle()
    expect(h.store.retryAt).toBe(at + 2000)
    h.session.retryNow()
    expect(h.store.retryAt).toBeNull()
  })

  it('comes back at once when the server found it too slow', async () => {
    const h = await live()
    h.last().drop(CLOSE_SLOW)
    await h.settle()
    expect(h.sockets).toHaveLength(2)
    h.last().hello()
    await h.settle()
    expect(h.last().sent).toEqual([{ t: 'resume', after_seq: 10 }])
  })

  it('tries at once when asked, as when the browser is online again', async () => {
    const h = await live()
    h.last().drop()
    await h.settle()
    h.session.retryNow()
    expect(h.sockets).toHaveLength(2)
    await vi.advanceTimersByTimeAsync(5000)
    expect(h.sockets, 'the wait it skipped does not connect again').toHaveLength(2)
  })

  it('drops the connection at once when the browser says the network is gone', async () => {
    const h = await live()
    h.session.networkLost()
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
    // Tries go on (the browser can be wrong), and the browser's word that it is back skips the wait.
    h.session.retryNow()
    expect(h.sockets).toHaveLength(2)
    h.session.networkLost()
    h.session.networkLost()
    expect(h.statuses.filter((s) => s === 'offline'), 'once a connection').toHaveLength(2)
  })

  it('stops when the server says the person signed out', async () => {
    const h = await live()
    h.last().drop(CLOSE_SIGNED_OUT)
    await h.settle()
    expect(h.store.conn).toBe('signed-out')
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.sockets).toHaveLength(1)
  })

  it('stops when it was refused and the sign-in has ended', async () => {
    const h = harness(OWNER, { 'GET /me': () => Promise.reject(new ApiError(401, 'unauthorized', 'Sign in.')) })
    await h.settle()
    h.last().drop()
    await h.settle()
    expect(h.statuses).toEqual(['connecting', 'signed-out'])
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.sockets).toHaveLength(1)
  })

  it('tries again when it was refused but the sign-in still holds', async () => {
    const h = harness()
    await h.settle()
    h.last().drop()
    await h.settle()
    expect(h.store.conn).toBe('offline')
    expect(h.calls).toContain('GET /me')
    await vi.advanceTimersByTimeAsync(1000)
    expect(h.sockets).toHaveLength(2)
  })

  it('stops when the snapshot answers that nobody is signed in', async () => {
    const h = harness(OWNER, { [SNAPSHOT]: () => Promise.reject(new ApiError(401, 'unauthorized', 'Sign in.')) })
    await h.settle()
    expect(h.store.conn).toBe('signed-out')
    expect(h.sockets[0]!.closedWith).toBe(1000)
  })

  it('does nothing more when stopped while it asks whether the sign-in holds', async () => {
    const me = later<Answer<unknown>>()
    const h = harness(OWNER, { 'GET /me': () => me.promise })
    await h.settle()
    h.last().drop()
    await h.settle()
    h.session.stop()
    me.fail(new ApiError(401, 'unauthorized', 'Sign in.'))
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.statuses).toEqual(['connecting'])
    expect(h.sockets).toHaveLength(1)
  })

  it('closes for good when stopped', async () => {
    const h = await live()
    const socket = h.last()
    h.session.stop()
    expect(socket.closedWith).toBe(1000)
    socket.drop()
    await vi.advanceTimersByTimeAsync(60_000)
    expect(h.sockets).toHaveLength(1)
    expect(h.store.conn).toBe('live')
  })

  it('asks a quiet connection whether it still works, and drops it when there is no answer', async () => {
    const h = await live()
    await vi.advanceTimersByTimeAsync(QUIET_MS)
    expect(h.last().sent.at(-1)).toEqual({ t: 'ping' })
    h.last().receive({ t: 'pong' })
    await vi.advanceTimersByTimeAsync(ANSWER_MS)
    expect(h.store.conn, 'it answered').toBe('live')
    await vi.advanceTimersByTimeAsync(QUIET_MS - ANSWER_MS)
    expect(h.last().sent.filter((f) => f.t === 'ping')).toHaveLength(2)
    await vi.advanceTimersByTimeAsync(ANSWER_MS)
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
  })

  it('gives up on a connection the server doesn’t greet in time', async () => {
    const h = harness()
    await vi.advanceTimersByTimeAsync(ANSWER_MS)
    expect(h.store.conn).toBe('offline')
    expect(h.sockets[0]!.closedWith).toBe(1000)
  })

  it('passes on what is live (who is online, typing, editing) in order with the events', async () => {
    const h = await live()
    h.last().receive({ t: 'live', kind: 'online', data: { users: [uid(OWNER)] } })
    h.last().receive({ t: 'live', kind: 'typing', data: { channel_id: uid(1), user_id: uid(2) } })
    await h.settle()
    expect(h.lives).toEqual([
      ['online', { users: [uid(OWNER)] }],
      ['typing', { channel_id: uid(1), user_id: uid(2) }],
    ])
  })

  it('sends changes one at a time, in the order they were made', async () => {
    const first = later<Answer<unknown>>()
    const sent: unknown[] = []
    const h = await live(OWNER, {
      [`POST /tasks/${uid(12)}/move`]: (body) => {
        sent.push(body)
        return first.promise
      },
      [`PATCH /tasks/${uid(12)}`]: (body) => {
        sent.push(body)
        return answer({}, 12)
      },
    })
    const move = { type: 'MoveTask', id: uid(12), lane_id: uid(TODO), after: null, before: uid(11) } as const
    expect(h.session.change(move)).toBeNull()
    expect(h.session.change({ type: 'UpdateTask', id: uid(12), patch: { title: 'Footer v2' } })).toBeNull()
    await h.settle()
    expect(sent, 'the second waits for the first').toHaveLength(1)
    expect(title(h.store.shown, 12), 'shown at once').toBe('Footer v2')
    first.give({ data: {}, seq: 11 })
    await h.settle()
    expect(sent).toHaveLength(2)
    expect(h.store.pendingCount).toBe(2)
    // Their events come: nothing is left on its way.
    h.last().receive(ev(11, 'task.updated', { ...task(12, TODO, 2, 'Footer', '0') }))
    h.last().receive(ev(12, 'task.updated', { ...task(12, TODO, 2, 'Footer v2', '0') }))
    await h.settle()
    expect(h.store.pendingCount).toBe(0)
    expect(title(h.store.shown, 12)).toBe('Footer v2')
  })

  it('makes a call after the changes made before it, and gives its answer or the refusal', async () => {
    const first = later<Answer<unknown>>()
    const asked: string[] = []
    const made = { id: uid(1), token: 'k3Fz9Q', expires_at: t0 }
    const h = await live(OWNER, {
      [`POST /workspaces/${WS}/projects`]: () => {
        asked.push('project')
        return first.promise
      },
      [`PATCH /projects/${uid(500)}`]: () => {
        asked.push('rename')
        return answer({})
      },
      [`POST /workspaces/${WS}/invites`]: (body) => {
        asked.push(`invite ${JSON.stringify(body)}`)
        return answer(made)
      },
      [`GET /workspaces/${WS}/audit?limit=100`]: () =>
        Promise.reject(new ApiError(403, 'forbidden', 'Only the owner and admins see the audit log.')),
    })
    const project = { id: uid(500), name: 'Kitchen', key: 'KIT', visibility: 'private', color: 'blue' } as const
    expect(h.session.change({ type: 'CreateProject', project })).toBeNull()
    expect(h.session.change({ type: 'UpdateProject', id: uid(500), patch: { name: 'Kitchen v2' } })).toBeNull()
    const link = h.session.call<MadeLink>({
      type: 'CreateInvite',
      role: 'guest',
      projects: [{ project_id: uid(500), role: 'editor' }],
      max_uses: 1,
    })
    await h.settle()
    expect(asked, 'the invite waits for the project it names').toEqual(['project'])
    first.give({ data: {}, seq: null })
    await h.settle()
    await expect(link).resolves.toEqual(made)
    expect(asked).toEqual([
      'project',
      'rename',
      `invite {"role":"guest","projects":[{"project_id":"${uid(500)}","role":"editor"}],"max_uses":1}`,
    ])
    const audit = h.session.call({ type: 'Audit', before: null }).catch((e: unknown) => e)
    await h.settle()
    expect(await audit).toMatchObject({ status: 403, message: 'Only the owner and admins see the audit log.' })
    expect(h.store.conn, 'a refused call changes nothing else').toBe('live')
  })

  it('signs out when a call finds the sign-in ended, and refuses calls once stopped', async () => {
    const h = await live(OWNER, {
      'GET /me/sessions': () => Promise.reject(new ApiError(401, 'unauthorized', 'Sign in again.')),
    })
    const sessions = h.session.call({ type: 'Sessions' }).catch((e: unknown) => e)
    await h.settle()
    expect(await sessions).toMatchObject({ status: 401 })
    expect(h.store.conn).toBe('signed-out')
    await expect(h.session.call({ type: 'Sessions' })).rejects.toMatchObject({ status: 0 })
    expect(h.calls.filter((c) => c === 'GET /me/sessions'), 'nothing more was sent').toHaveLength(1)
  })

  it('takes a refused change back and says why; one that never got there too', async () => {
    const h = await live(OWNER, {
      [`PATCH /tasks/${uid(11)}`]: () =>
        Promise.reject(new ApiError(422, 'invalid', 'A title has at most 200 characters.')),
      [`PATCH /tasks/${uid(12)}`]: () => Promise.reject(unreachable()),
    })
    const long: Op = { type: 'UpdateTask', id: uid(11), patch: { title: 'x'.repeat(201) } }
    const lost: Op = { type: 'UpdateTask', id: uid(12), patch: { title: 'Footer v2' } }
    h.session.change(long)
    h.session.change(lost)
    await h.settle()
    expect([title(h.store.shown, 11), title(h.store.shown, 12)]).toEqual(['Header', 'Footer'])
    expect(h.store.takeNotices()).toEqual([
      { type: 'refused', message: 'A title has at most 200 characters.', op: long },
      { type: 'refused', message: 'The server could not be reached; the change was not saved.', op: lost },
    ])
  })

  it('refuses changes while offline, before sending anything', async () => {
    const h = await live()
    h.last().drop()
    await h.settle()
    const calls = h.calls.length
    expect(h.session.change({ type: 'UpdateTask', id: uid(11), patch: { title: 'x' } })).toBe('offline')
    expect(h.calls).toHaveLength(calls)
  })

  it('stops showing an accepted change whose event never comes', async () => {
    const h = await live(OWNER, { [`PATCH /tasks/${uid(11)}`]: () => answer({}, 99) })
    h.session.change({ type: 'UpdateTask', id: uid(11), patch: { title: 'Header v2' } })
    await h.settle()
    expect(h.store.pendingCount).toBe(1)
    await vi.advanceTimersByTimeAsync(ACK_WAIT + 1000)
    expect(h.store.pendingCount).toBe(0)
    expect(title(h.store.shown, 11)).toBe('Header')
  })
})
