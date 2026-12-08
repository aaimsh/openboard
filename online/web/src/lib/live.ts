// The live connection to one workspace: its events, who is online and who is typing, over one
// WebSocket. The server greets with `hello`; the client answers `resume` with the seq of the last
// event it has, and the server sends what came after. A dropped connection comes back by itself:
// after 1 s, then 2, 5 and every 10 s. A connection the server refuses before `hello` may mean the
// sign-in ended, which the API then confirms.
import { api, ApiError } from './api'

export type LiveState = 'connecting' | 'live' | 'offline' | 'signed-out'

/** A frame from the server (`ob_shared::wire::ServerFrame`). */
export type ServerFrame =
  | { t: 'hello'; conn_id: string; head_seq: number }
  | { t: 'ev'; seq: number; at: string; actor: string | null; scope: string; scope_id: string | null; kind: string; data: unknown }
  | { t: 'resync'; head_seq: number }
  | { t: 'live'; kind: string; data: unknown }
  | { t: 'pong' }

/** Close codes the server uses (`ob_server::realtime::ws`). */
export const CLOSE_SLOW = 4008
export const CLOSE_SIGNED_OUT = 4401

const DELAYS = [1000, 2000, 5000, 10000]

/** How long to wait before the `attempt`th reconnection (0 is the first). */
export function retryDelay(attempt: number): number {
  return DELAYS[Math.min(attempt, DELAYS.length - 1)]!
}

export interface LiveOptions {
  workspace: string
  /** The seq of the last event this client has, or null to start at the server's head. */
  cursor: () => number | null
  onState: (state: LiveState) => void
  onFrame?: (frame: ServerFrame) => void
  /** Makes the socket (tests pass a fake). */
  open?: (url: string) => WebSocket
  /** Asks whether someone is still signed in (tests pass their own). */
  signedIn?: () => Promise<boolean>
  setTimer?: (run: () => void, ms: number) => unknown
  clearTimer?: (timer: unknown) => void
  /** Where the page is (tests pass their own). */
  location?: { protocol: string; host: string }
}

export function liveUrl(workspace: string, location: { protocol: string; host: string }): string {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws'
  return `${scheme}://${location.host}/api/v1/workspaces/${workspace}/ws`
}

async function stillSignedIn(): Promise<boolean> {
  try {
    await api('GET', '/me')
    return true
  } catch (e) {
    return !(e instanceof ApiError && e.signedOut)
  }
}

/** Connects and keeps the connection up until the returned function is called. */
export function connectLive(options: LiveOptions): () => void {
  const open = options.open ?? ((url: string) => new WebSocket(url))
  const signedIn = options.signedIn ?? stillSignedIn
  const setTimer = options.setTimer ?? ((run: () => void, ms: number) => setTimeout(run, ms))
  const clearTimer = options.clearTimer ?? ((timer: unknown) => clearTimeout(timer as ReturnType<typeof setTimeout>))
  let socket: WebSocket | null = null
  let timer: unknown = null
  let attempt = 0
  let stopped = false

  const connect = () => {
    if (stopped) return
    options.onState('connecting')
    let greeted = false
    const ws = open(liveUrl(options.workspace, options.location ?? globalThis.location))
    socket = ws
    ws.onmessage = (message) => {
      let frame: ServerFrame
      try {
        frame = JSON.parse(String(message.data)) as ServerFrame
      } catch {
        return
      }
      if (frame.t === 'hello') {
        greeted = true
        attempt = 0
        ws.send(JSON.stringify({ t: 'resume', after_seq: options.cursor() ?? frame.head_seq }))
        options.onState('live')
      }
      options.onFrame?.(frame)
    }
    ws.onclose = async (event) => {
      if (stopped || socket !== ws) return
      socket = null
      const signedOut = event.code === CLOSE_SIGNED_OUT || (!greeted && !(await signedIn()))
      if (stopped) return
      if (signedOut) {
        options.onState('signed-out')
        return
      }
      options.onState('offline')
      const delay = event.code === CLOSE_SLOW ? 0 : retryDelay(attempt++)
      timer = setTimer(connect, delay)
    }
  }

  connect()
  return () => {
    stopped = true
    if (timer !== null) clearTimer(timer)
    socket?.close(1000)
    socket = null
  }
}
