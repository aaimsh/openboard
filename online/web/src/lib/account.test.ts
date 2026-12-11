// The Account screen's rules: the name Save sends, when a password can be sent (M3's people.rs
// account), and each session's last use.
import { describe, expect, it } from 'vitest'
import { lastUsed, nameToSave, PASSWORD_NOTE, passwordProblem } from './account'
import type { SessionInfo } from './types/SessionInfo'

describe('the name', () => {
  it('is sent trimmed, only when it changed, and never empty', () => {
    expect(nameToSave('  Maya C.  ', 'Maya Chen')).toEqual({ name: 'Maya C.' })
    expect(nameToSave('  Maya Chen ', 'Maya Chen')).toBeNull()
    expect(nameToSave('   ', 'Maya Chen')).toEqual({ problem: 'Name cannot be empty.' })
    // No-break spaces are spaces too, as the server trims them.
    expect(nameToSave(String.fromCharCode(0xa0, 0x2003), 'Maya Chen')).toEqual({ problem: 'Name cannot be empty.' })
    expect(nameToSave(' مايا ', 'Maya Chen')).toEqual({ name: 'مايا' })
  })
})

describe('the password', () => {
  it('says what a new one signs out, and that API tokens keep working (M7)', () => {
    expect(PASSWORD_NOTE).toBe(
      'Changing your password signs out your other sessions. API tokens keep working until they expire or you ' +
        'revoke them below.',
    )
  })

  it('needs the current one, and a new one of at least 10 characters', () => {
    expect(passwordProblem('', 'a new one 123')).toBe('Type your current password.')
    expect(passwordProblem('the old one', '123456789')).toBe('Use at least 10 characters.')
    expect(passwordProblem('the old one', '1234567890')).toBeNull()
    expect(passwordProblem('the old one', 'كلمةسرقوي')).toBe('Use at least 10 characters.')
    expect(passwordProblem('the old one', 'كلمةسرقوية')).toBeNull()
  })

  it('counts characters as the server does, not the page’s code units', () => {
    const smile = String.fromCodePoint(0x1f600)
    expect(smile.repeat(5).length, 'ten code units').toBe(10)
    expect(passwordProblem('the old one', smile.repeat(5))).toBe('Use at least 10 characters.')
    expect(passwordProblem('the old one', smile.repeat(10))).toBeNull()
  })
})

describe('a session', () => {
  const now = new Date('2026-12-08T12:00:00Z')
  const session: SessionInfo = {
    id: 'a',
    kind: 'session',
    label: 'Firefox on macOS',
    created_at: '2026-12-08T09:00:00Z',
    last_used_at: null,
    current: false,
  }

  it('was last used now when it is this one, else when it was last used or made', () => {
    expect(lastUsed({ ...session, current: true }, now)).toBe('now')
    expect(lastUsed(session, now)).toBe('3h ago')
    expect(lastUsed({ ...session, last_used_at: '2026-12-08T11:55:00Z' }, now)).toBe('5m ago')
  })
})
