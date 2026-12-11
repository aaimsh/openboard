// API tokens (M7's views/tokens.rs and the desktop app's state/ui.rs tests), with the cases the
// Rust rules write (tests/spec/tokens.json): names, lifetimes, the dialog's request, the sheet that
// shows a new token once, Account's rows, and the list as the person makes and revokes tokens.
import { describe, expect, it } from 'vitest'
import spec from '../../tests/spec/tokens.json'
import { ApiError } from './api'
import type { Call } from './state/calls'
import { uid } from './state/fixtures'
import { Invalid } from './state/invalid'
import {
  commands,
  DEFAULT_TOKEN_DAYS,
  EXPIRES,
  EXPIRES_TITLES,
  expiresInDays,
  MAX_TOKEN_NAME,
  newTokenForm,
  readyNote,
  SCOPE_TITLES,
  SCOPES,
  tokenCall,
  tokenDate,
  tokenName,
  tokenRow,
} from './tokens'
import { Tokens } from './token-list.svelte'
import type { ApiTokenRecord } from './types/ApiTokenRecord'
import type { MadeApiToken } from './types/MadeApiToken'

/** Noon in UTC, so the date is the same on the calendar of any browser near it. */
const NOW = new Date('2026-12-11T12:00:00Z')

function token(n: number, name: string, more: Partial<ApiTokenRecord> = {}): ApiTokenRecord {
  return {
    id: uid(n),
    name,
    scope: 'write',
    created_at: '2026-12-01T12:00:00Z',
    last_used_at: null,
    expires_at: '2027-03-01T12:00:00Z',
    ...more,
  }
}

describe('API token rules', () => {
  it('name a token as the server does: one line, trimmed, 1 to 60 characters', () => {
    expect(MAX_TOKEN_NAME).toBe(spec.max_name)
    expect(spec.names.length).toBeGreaterThan(15)
    for (const [name, stored, why] of spec.names as [string, string | null, string | null][]) {
      const answer = tokenName(name)
      expect(answer instanceof Invalid ? [null, answer.message] : [answer, null], JSON.stringify(name)).toEqual([
        stored,
        why,
      ])
      if (answer instanceof Invalid) expect(answer.field).toBe('name')
    }
  })

  it('offer lifetimes the server takes, 90 days by default, and say what a token may do', () => {
    expect(EXPIRES).toEqual(['30', '90', '365', 'never'])
    expect(EXPIRES.map((e) => EXPIRES_TITLES[e])).toEqual(['30 days', '90 days', 'a year', 'never'])
    expect(EXPIRES.map(expiresInDays)).toEqual([30, 90, 365, null])
    const takes = new Map((spec.days as [number | null, boolean][]).map(([days, ok]) => [days, ok]))
    for (const e of EXPIRES) expect(takes.get(expiresInDays(e)), e).toBe(true)
    expect(DEFAULT_TOKEN_DAYS).toBe(spec.default_days)
    expect(expiresInDays(newTokenForm().expires)).toBe(spec.default_days)
    expect(spec.max_days).toBe(365)

    expect(SCOPES).toEqual(['write', 'read'])
    expect(SCOPES.map((s) => SCOPE_TITLES[s])).toEqual([
      'Read and change: works on what you can change, as you',
      'Read only: never changes anything',
    ])
  })

  it('ask for a token with a name the server takes, reading and changing for 90 days unless picked otherwise', () => {
    const form = newTokenForm()
    expect(form).toEqual({ scope: 'write', expires: '90' })
    expect(tokenCall(form, '  Claude on my laptop ')).toEqual({
      call: { type: 'MakeApiToken', name: 'Claude on my laptop', scope: 'write', expires_in_days: 90 },
    })
    expect(tokenCall(form, '   ')).toEqual({ error: 'Name the token, such as the agent or computer that uses it.' })
    expect(tokenCall(form, 'x'.repeat(61))).toEqual({ error: "A token's name has at most 60 characters." })
    expect(tokenCall({ scope: 'read', expires: 'never' }, 'CI')).toEqual({
      call: { type: 'MakeApiToken', name: 'CI', scope: 'read', expires_in_days: null },
    })
    expect(tokenCall({ scope: 'write', expires: '365' }, 'وكيل المساء')).toEqual({
      call: { type: 'MakeApiToken', name: 'وكيل المساء', scope: 'write', expires_in_days: 365 },
    })
  })

  it('sign ob in to this server and add it to Claude Code, without the secret', () => {
    expect(commands('https://board.acme.test')).toBe(
      'ob login https://board.acme.test\nclaude mcp add openboard-online -- ob mcp',
    )
    expect(commands('http://127.0.0.1:8787')).toBe(
      'ob login http://127.0.0.1:8787\nclaude mcp add openboard-online -- ob mcp',
    )
  })

  it('say once what a new token may do and until when, the year when it isn’t this one', () => {
    expect(tokenDate('2027-01-10T12:00:00Z', NOW)).toBe('Jan 10, 2027')
    expect(tokenDate('2026-12-20T12:00:00Z', NOW)).toBe('Dec 20')
    expect(tokenDate('2025-12-20T12:00:00Z', NOW)).toBe('Dec 20, 2025')
    expect(readyNote('write', '2027-03-11T12:00:00Z', NOW)).toBe(
      'Copy the token now: this is the only time it is shown. It reads and changes what you can, as you, ' +
        'in this workspace, until Mar 11, 2027.',
    )
    expect(readyNote('read', null, NOW)).toBe(
      'Copy the token now: this is the only time it is shown. It only reads what you can see, as you, ' +
        'in this workspace, and never expires.',
    )
    expect(readyNote('read', '2026-12-31T12:00:00Z', NOW)).toMatch(/, until Dec 31\.$/)
  })

  it('show each token with what it may do, when it was made, last used and expires', () => {
    const fresh = tokenRow(token(1, 'Laptop'), NOW)
    expect(fresh).toEqual({
      token: token(1, 'Laptop'),
      about: 'Read and change · made Dec 1',
      used: 'never',
      expires: 'Mar 1, 2027',
      expired: false,
    })
    const read = tokenRow(
      token(2, 'Reports', {
        scope: 'read',
        created_at: '2025-11-30T12:00:00Z',
        last_used_at: '2026-12-11T11:55:00Z',
        expires_at: null,
      }),
      NOW,
    )
    expect([read.about, read.used, read.expires, read.expired]).toEqual([
      'Read only · made Nov 30, 2025',
      '5m ago',
      'never',
      false,
    ])
    // Expired ones stay listed, so the person sees why an agent stopped; at its time it has expired.
    const gone = tokenRow(token(3, 'Old', { expires_at: '2026-12-01T12:00:00Z' }), NOW)
    expect([gone.expires, gone.expired]).toEqual(['expired Dec 1', true])
    const now = tokenRow(token(4, 'Now', { expires_at: NOW.toISOString() }), NOW)
    expect([now.expires, now.expired]).toEqual(['expired Dec 11', true])
    const later = tokenRow(token(5, 'Later', { expires_at: new Date(NOW.getTime() + 1000).toISOString() }), NOW)
    expect([later.expires, later.expired]).toEqual(['Dec 11', false])
    expect(tokenRow(token(6, 'Used', { last_used_at: '2026-12-03T12:00:00Z' }), NOW).used).toBe('Dec 3')
  })
})

/** The list with a fake server: each call waits until the test answers it. */
function tokens() {
  const calls: { call: Call; answer: (data: unknown) => void; refuse: (e: unknown) => void }[] = []
  const list = new Tokens(
    <T>(call: Call) =>
      new Promise<T>((answer, refuse) => {
        calls.push({ call, answer: (data) => answer(data as T), refuse })
      }),
  )
  return { list, calls }
}

/** Lets the answer's handling run. */
const settled = () => new Promise((done) => setTimeout(done, 0))

const MAKE: Extract<Call, { type: 'MakeApiToken' }> = {
  type: 'MakeApiToken',
  name: 'Claude',
  scope: 'write',
  expires_in_days: 90,
}

describe('the person’s API tokens', () => {
  it('are read when Account opens, and a list that didn’t come can be read again', async () => {
    const { list, calls } = tokens()
    expect([list.list, list.failed]).toEqual([null, null])
    const reading = list.read()
    expect(calls.map((c) => c.call)).toEqual([{ type: 'ApiTokens' }])
    calls[0]!.refuse(new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again."))
    await reading
    expect([list.list, list.failed]).toEqual([null, "Can't reach the server. Check the connection and try again."])

    const again = list.read()
    calls[1]!.answer([token(60, 'Laptop', { scope: 'read' })])
    await again
    expect([list.list?.map((t) => t.name), list.failed]).toEqual([['Laptop'], null])

    // Read again each time: what was read before shows meanwhile, and stays if the reading fails.
    const third = list.read()
    expect(list.list?.map((t) => t.name)).toEqual(['Laptop'])
    calls[2]!.refuse(new ApiError(500, 'internal', 'Something went wrong on the server.'))
    await third
    expect([list.list?.map((t) => t.name), list.failed]).toEqual([['Laptop'], 'Something went wrong on the server.'])
  })

  it('put a new token first, with its secret for the sheet that shows it once', async () => {
    const { list, calls } = tokens()
    const reading = list.read()
    calls[0]!.answer([token(60, 'Laptop', { scope: 'read' })])
    await reading

    const making = list.make(MAKE)
    expect(calls[1]!.call).toEqual(MAKE)
    const secret = `obo_${'a'.repeat(43)}`
    const made: MadeApiToken = { token: token(61, 'Claude'), secret }
    calls[1]!.answer(made)
    expect(await making).toEqual(made)
    expect(list.list?.map((t) => t.name)).toEqual(['Claude', 'Laptop'])

    // Refused: the server's reason comes back, and the list is as it was.
    const refused = list.make({ ...MAKE, name: 'Two' })
    calls[2]!.refuse(new ApiError(422, 'invalid', "A token's name is one line.", 'name'))
    await expect(refused).rejects.toThrow("A token's name is one line.")
    expect(list.list?.map((t) => t.name)).toEqual(['Claude', 'Laptop'])

    // Read again while one was being made, and the list came first with it: listed once.
    const racing = list.make({ ...MAKE, name: 'Night' })
    const night: MadeApiToken = { token: token(63, 'Night'), secret }
    const rereading = list.read()
    calls[4]!.answer([night.token, token(61, 'Claude'), token(60, 'Laptop', { scope: 'read' })])
    await rereading
    calls[3]!.answer(night)
    await racing
    expect(list.list?.map((t) => t.name)).toEqual(['Night', 'Claude', 'Laptop'])

    // Made before the list was read: the reading brings it.
    const fresh = tokens()
    const early = fresh.list.make(MAKE)
    fresh.calls[0]!.answer(made)
    await early
    expect(fresh.list.list).toBeNull()
  })

  it('leave the list once revoked, or once the server says it was gone already', async () => {
    const { list, calls } = tokens()
    const reading = list.read()
    calls[0]!.answer([token(60, 'Laptop'), token(61, 'CI'), token(62, 'Spare')])
    await reading

    const revoking = list.revoke(uid(60))
    expect(calls[1]!.call).toEqual({ type: 'RevokeApiToken', id: uid(60) })
    expect(list.revoking).toEqual([uid(60)])
    expect(
      list.list?.map((t) => t.name),
      'it stays until the server answers',
    ).toEqual(['Laptop', 'CI', 'Spare'])
    calls[1]!.answer(undefined)
    expect(await revoking).toBe(true)
    expect([list.list?.map((t) => t.name), list.revoking]).toEqual([['CI', 'Spare'], []])

    // Revoked meanwhile in another tab: gone here too, and nothing to tell.
    const gone = list.revoke(uid(61))
    calls[2]!.refuse(new ApiError(404, 'not_found', 'Not found.'))
    expect(await gone).toBe(false)
    expect(list.list?.map((t) => t.name)).toEqual(['Spare'])

    // Refused otherwise: it stays, and the reason comes back.
    const offline = list.revoke(uid(62))
    calls[3]!.refuse(new ApiError(0, 'offline', "Can't reach the server. Check the connection and try again."))
    await expect(offline).rejects.toThrow("Can't reach the server.")
    expect([list.list?.map((t) => t.name), list.revoking]).toEqual([['Spare'], []])
    await settled()
  })
})
