import { describe, expect, it } from 'vitest'
import { api, ApiError, APP_VERSION, send } from './api'

type Call = { url: string; init: RequestInit }

function server(status: number, body: string, calls: Call[] = []) {
  return async (url: string, init: RequestInit) => {
    calls.push({ url, init })
    return new Response(status === 204 ? null : body, { status })
  }
}

async function failure(promise: Promise<unknown>): Promise<ApiError> {
  try {
    await promise
  } catch (e) {
    if (e instanceof ApiError) return e
    throw e
  }
  throw new Error('no error')
}

describe('api', () => {
  it('sends JSON to /api/v1 with the app version and the browser’s own cookie', async () => {
    const calls: Call[] = []
    const answer = await api<{ ok: boolean }>(
      'POST',
      '/auth/login',
      { email: 'a@b.c' },
      server(200, '{"ok":true}', calls),
    )
    expect(answer).toEqual({ ok: true })
    const [call] = calls
    expect(call?.url).toBe('/api/v1/auth/login')
    expect(call?.init.method).toBe('POST')
    expect(call?.init.body).toBe('{"email":"a@b.c"}')
    expect(call?.init.credentials).toBe('same-origin')
    expect(call?.init.headers).toEqual({ 'x-ob-client': APP_VERSION, 'content-type': 'application/json' })
  })

  it('sends no body and no content type when there is nothing to send', async () => {
    const calls: Call[] = []
    await api('GET', '/me', undefined, server(200, '{}', calls))
    expect(calls[0]?.init.body).toBeUndefined()
    expect(calls[0]?.init.headers).toEqual({ 'x-ob-client': APP_VERSION })
  })

  it('gives a change’s answer with the seq of the event it wrote, when it wrote one', async () => {
    const wrote = async () => new Response('{"id":"t"}', { status: 200, headers: { 'x-ob-seq': '42' } })
    expect(await send('PATCH', '/tasks/t', { title: 'x' }, wrote)).toEqual({ data: { id: 't' }, seq: 42 })
    expect(await send('POST', '/auth/logout', undefined, server(204, ''))).toEqual({ data: undefined, seq: null })
    const odd = async () => new Response('{}', { status: 200, headers: { 'x-ob-seq': 'soon' } })
    expect((await send('PATCH', '/tasks/t', {}, odd)).seq).toBeNull()
  })

  it('sends a request that outlives the page only when asked', async () => {
    const calls: Call[] = []
    const body = { base_version: 1, content: 'x' }
    await send('PUT', '/docs/d/content', body, server(200, '{}', calls), { keepalive: true })
    await send('PUT', '/docs/d/content', { base_version: 2, content: 'y' }, server(200, '{}', calls))
    expect(calls.map((c) => c.init.keepalive)).toEqual([true, undefined])
  })

  it('answers nothing for 204', async () => {
    expect(await api('POST', '/auth/logout', undefined, server(204, ''))).toBeUndefined()
  })

  it('throws what the server says went wrong', async () => {
    const body = '{"error":{"code":"invalid","message":"A password has at least 10 characters.","field":"password"}}'
    const e = await failure(api('POST', '/setup', {}, server(422, body)))
    expect([e.status, e.code, e.message, e.field]).toEqual([
      422,
      'invalid',
      'A password has at least 10 characters.',
      'password',
    ])
    expect(e.signedOut).toBe(false)
  })

  it('knows when nobody is signed in', async () => {
    const e = await failure(
      api('GET', '/me', undefined, server(401, '{"error":{"code":"unauthorized","message":"Sign in again."}}')),
    )
    expect(e.signedOut).toBe(true)
  })

  it('says something useful when the answer is not the API’s', async () => {
    const e = await failure(api('GET', '/me', undefined, server(502, '<html>Bad gateway</html>')))
    expect([e.status, e.code, e.message]).toEqual([502, 'http_502', 'The server answered 502. Try again.'])
  })

  it('says when the server can’t be reached', async () => {
    const e = await failure(
      api('GET', '/me', undefined, async () => {
        throw new TypeError('Failed to fetch')
      }),
    )
    expect([e.status, e.code]).toEqual([0, 'offline'])
    expect(e.message).toBe("Can't reach the server. Check the connection and try again.")
  })
})
