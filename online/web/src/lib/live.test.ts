import { describe, expect, it } from 'vitest'
import { CLOSE_SIGNED_OUT, CLOSE_SLOW, connectLive, liveUrl, retryDelay, type LiveState } from './live'

/** A WebSocket the test drives by hand. */
class FakeSocket {
  sent: string[] = []
  closedWith: number | null = null
  onmessage: ((message: { data: string }) => void) | null = null
  onclose: ((event: { code: number }) => void | Promise<void>) | null = null
  constructor(readonly url: string) {}
  send(text: string) {
    this.sent.push(text)
  }
  close(code: number) {
    this.closedWith = code
  }
  receive(frame: object) {
    this.onmessage?.({ data: JSON.stringify(frame) })
  }
  async drop(code = 1006) {
    await this.onclose?.({ code })
  }
}

function harness(options: { cursor?: number | null; signedIn?: boolean | (() => Promise<boolean>) } = {}) {
  const sockets: FakeSocket[] = []
  const states: LiveState[] = []
  const timers: { run: () => void; ms: number }[] = []
  const stop = connectLive({
    workspace: 'ws-1',
    cursor: () => options.cursor ?? null,
    onState: (state) => states.push(state),
    open: (url) => {
      const socket = new FakeSocket(url)
      sockets.push(socket)
      return socket as unknown as WebSocket
    },
    signedIn: typeof options.signedIn === 'function' ? options.signedIn : async () => (options.signedIn as boolean | undefined) ?? true,
    setTimer: (run, ms) => timers.push({ run, ms }),
    clearTimer: () => {},
    location: { protocol: 'https:', host: 'board.example.com' },
  })
  return { sockets, states, timers, stop, last: () => sockets[sockets.length - 1]! }
}

describe('the live connection', () => {
  it('goes to the workspace over wss when the page is https, ws otherwise', () => {
    expect(liveUrl('w', { protocol: 'https:', host: 'board.example.com' })).toBe('wss://board.example.com/api/v1/workspaces/w/ws')
    expect(liveUrl('w', { protocol: 'http:', host: '127.0.0.1:8787' })).toBe('ws://127.0.0.1:8787/api/v1/workspaces/w/ws')
  })

  it('answers hello with where it is, and is live', () => {
    const h = harness({ cursor: 41 })
    expect(h.last().url).toBe('wss://board.example.com/api/v1/workspaces/ws-1/ws')
    expect(h.states).toEqual(['connecting'])
    h.last().receive({ t: 'hello', conn_id: 'c', head_seq: 50 })
    expect(h.last().sent).toEqual(['{"t":"resume","after_seq":41}'])
    expect(h.states).toEqual(['connecting', 'live'])
  })

  it('starts at the server’s head when it has nothing yet', () => {
    const h = harness({ cursor: null })
    h.last().receive({ t: 'hello', conn_id: 'c', head_seq: 50 })
    expect(h.last().sent).toEqual(['{"t":"resume","after_seq":50}'])
  })

  it('comes back after 1, 2, 5 and then every 10 seconds, and sooner again once it was live', async () => {
    expect([0, 1, 2, 3, 4, 9].map(retryDelay)).toEqual([1000, 2000, 5000, 10000, 10000, 10000])
    const h = harness()
    h.last().receive({ t: 'hello', conn_id: 'c', head_seq: 1 })
    for (const wait of [1000, 2000, 5000]) {
      await h.last().drop()
      expect(h.timers.at(-1)?.ms).toBe(wait)
      h.timers.at(-1)?.run()
    }
    h.last().receive({ t: 'hello', conn_id: 'c', head_seq: 1 })
    await h.last().drop()
    expect(h.timers.at(-1)?.ms).toBe(1000)
    expect(h.states.filter((s) => s === 'offline')).toHaveLength(4)
  })

  it('comes back at once when the server found it too slow', async () => {
    const h = harness()
    h.last().receive({ t: 'hello', conn_id: 'c', head_seq: 1 })
    await h.last().drop(CLOSE_SLOW)
    expect(h.timers.at(-1)?.ms).toBe(0)
  })

  it('stops when the server says the person signed out', async () => {
    const h = harness()
    h.last().receive({ t: 'hello', conn_id: 'c', head_seq: 1 })
    await h.last().drop(CLOSE_SIGNED_OUT)
    expect(h.states.at(-1)).toBe('signed-out')
    expect(h.timers).toHaveLength(0)
  })

  it('stops when it was refused and the sign-in has ended', async () => {
    const h = harness({ signedIn: false })
    await h.last().drop()
    expect(h.states).toEqual(['connecting', 'signed-out'])
    expect(h.timers).toHaveLength(0)
  })

  it('tries again when it was refused but the sign-in still holds', async () => {
    const h = harness({ signedIn: true })
    await h.last().drop()
    expect(h.states).toEqual(['connecting', 'offline'])
    expect(h.timers).toHaveLength(1)
  })

  it('does nothing more when stopped while it asks whether the sign-in holds', async () => {
    let answer: (signedIn: boolean) => void = () => {}
    const h = harness({ signedIn: () => new Promise((resolve) => (answer = resolve)) })
    const dropped = h.last().drop()
    h.stop()
    answer(false)
    await dropped
    expect(h.states).toEqual(['connecting'])
    expect(h.timers).toHaveLength(0)
  })

  it('closes for good when stopped', async () => {
    const h = harness()
    h.last().receive({ t: 'hello', conn_id: 'c', head_seq: 1 })
    const socket = h.last()
    h.stop()
    expect(socket.closedWith).toBe(1000)
    await socket.drop()
    expect(h.timers).toHaveLength(0)
    expect(h.states.at(-1)).toBe('live')
  })
})
