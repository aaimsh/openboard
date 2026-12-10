// People's live sessions (src/lib/session.ts and the store under it) run under Node against the
// server, as the web app runs them but without a page: for what someone else does while a page
// watches, and for M5's exit check (docs-session.spec.ts).
import './app-version.ts'
import { expect } from '@playwright/test'
import { send } from '../../src/lib/api.ts'
import { Session } from '../../src/lib/session.ts'
import { Store } from '../../src/lib/state/store.ts'
import type { SignedIn } from '../../src/lib/types/SignedIn.ts'
import { PASSWORD } from './people.ts'

const running: Session[] = []

/** Stops the sessions started since it last ran (after each test). */
export function stopSessions(): void {
  for (const session of running.splice(0)) session.stop()
}

/** Someone's session and store, signed in with a sign-in of their own as in the web app, but with
 * a token where a page has its cookie. While `net.offline`, nothing reaches the server. */
export async function client(baseURL: string, email: string) {
  const login = await fetch(`${baseURL}/api/v1/auth/login`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ email, password: PASSWORD, device: 'session check', cookie: false }),
  })
  const text = await login.text()
  expect(login.ok, text).toBe(true)
  const signed = JSON.parse(text) as SignedIn
  const auth = { authorization: `Bearer ${signed.token}` }
  const net = { offline: false }
  const store = new Store()
  const { protocol, host } = new URL(baseURL)
  const session = new Session({
    workspace: signed.workspaces[0]!.id,
    store,
    request: (method, path, body) =>
      send(method, path, body, (input, init) =>
        net.offline
          ? Promise.reject(new TypeError('offline'))
          : fetch(`${baseURL}${input}`, { ...init, headers: { ...(init.headers as Record<string, string>), ...auth } }),
      ),
    // Node's WebSocket (undici's) takes headers.
    open: (url) => new WebSocket(net.offline ? 'ws://127.0.0.1:9/' : url, { headers: auth } as unknown as string),
    location: { protocol, host },
  })
  running.push(session)
  session.start()
  await expect.poll(() => store.conn).toBe('live')
  return { id: signed.user.id, store, session, net }
}
