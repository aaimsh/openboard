import { describe, expect, it } from 'vitest'
import { checkLink, joinTitle, linkAddress } from './auth'

describe('the join screen', () => {
  it('says what the invite makes you, in good English', () => {
    expect(joinTitle('guest')).toBe('Join as a guest')
    expect(joinTitle('member')).toBe('Join as a member')
    expect(joinTitle('admin')).toBe('Join as an admin')
  })
})

describe('a pasted link', () => {
  const HERE = 'https://board.acme.test'

  it('opens in this app when it is this server’s, or only a token', () => {
    expect(linkAddress(' https://board.acme.test/join#k3Fz9Q ', HERE)).toBe('/join#k3Fz9Q')
    expect(linkAddress('https://board.acme.test/join#reset-abc_1', HERE)).toBe('/join#reset-abc_1')
    expect(linkAddress('k3Fz9Q', HERE)).toBe('/join#k3Fz9Q')
    expect(linkAddress('reset-abc_1', HERE)).toBe('/join#reset-abc_1')
  })

  it('opens on its own server when it is another’s, as it was given', () => {
    expect(linkAddress('http://127.0.0.1:8787/join#reset-abc_1', HERE)).toBe('http://127.0.0.1:8787/join#reset-abc_1')
    expect(linkAddress('https://board.acme.test:8443/join#k3Fz9Q', HERE)).toBe(
      'https://board.acme.test:8443/join#k3Fz9Q',
    )
  })

  it('is refused when it isn’t an invite or reset link', () => {
    for (const text of ['', '   ', 'https://board.acme.test/join', 'https://board.acme.test/join#', 'ftp://x/join#a']) {
      expect(linkAddress(text, HERE), text).toBeNull()
    }
  })
})

describe('checking a link before its screen shows', () => {
  const answer = (status: number, body: unknown) => async () => new Response(JSON.stringify(body), { status })

  it('gives what the link is for', async () => {
    const preview = { name: 'Maya Chen' }
    expect(await checkLink('/password-resets/abc', answer(200, preview))).toEqual({ state: 'ready', preview })
  })

  it('says when the link was used or has expired', async () => {
    const used = { error: { code: 'link_used', message: 'This link was used or has expired.' } }
    expect(await checkLink('/password-resets/abc', answer(410, used))).toEqual({ state: 'gone' })
  })

  it('says why it couldn’t check, so the person can try again', async () => {
    const down = { error: { code: 'internal', message: 'Something went wrong on the server.' } }
    expect(await checkLink('/invites/abc', answer(500, down))).toEqual({
      state: 'problem',
      message: 'Something went wrong on the server.',
    })
    const unreachable = async (): Promise<Response> => {
      throw new TypeError('Failed to fetch')
    }
    expect(await checkLink('/invites/abc', unreachable)).toEqual({
      state: 'problem',
      message: "Can't reach the server. Check the connection and try again.",
    })
  })
})
