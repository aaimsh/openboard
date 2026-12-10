import { describe, expect, it } from 'vitest'
import { banner, connection, firstName, greeting, keptByDialog, longDate, secondsLeft, shortDate } from './shell'

const T = Date.parse('2026-12-08T09:00:00Z')

describe('what the shell says', () => {
  it('greets by the hour', () => {
    expect([0, 11, 12, 17, 18, 23].map(greeting)).toEqual([
      'Good morning',
      'Good morning',
      'Good afternoon',
      'Good afternoon',
      'Good evening',
      'Good evening',
    ])
  })

  it('calls people by their first name', () => {
    expect(firstName('Maya Chen')).toBe('Maya')
    expect(firstName('  ليلى  أحمد ')).toBe('ليلى')
    expect(firstName('Cher')).toBe('Cher')
  })

  it('writes dates as M2 did', () => {
    expect(longDate('2026-12-08')).toBe('Tuesday, December 8, 2026')
    expect(longDate('2027-01-01')).toBe('Friday, January 1, 2027')
    expect(shortDate('2026-12-05')).toBe('Dec 5')
    expect(shortDate('2027-01-31')).toBe('Jan 31')
  })

  it('says how the connection is', () => {
    expect(connection('live')).toBe('Connected')
    expect(connection('connecting')).toBe('Connecting')
    expect(connection('offline')).toBe('Offline')
    expect(connection('signed-out')).toBe('Signed out')
  })

  it('says when what is shown is old and can’t be changed', () => {
    const old = 'Showing what you saw last; nothing can be changed until the connection is back.'
    expect(banner('live', true, null)).toBeNull()
    expect(banner('connecting', false, null), 'the page says it is loading').toBeNull()
    expect(banner('connecting', true, null)).toBe(`Reconnecting… ${old}`)
    expect(banner('offline', true, 4)).toBe(`Disconnected. ${old} Retrying in 4 s.`)
    expect(banner('offline', false, 1), 'nothing was shown yet').toBe('Disconnected. Retrying in 1 s.')
    expect(banner('signed-out', true, null), 'sign-in says it').toBeNull()
  })

  it('counts down whole seconds to the next try, never below one', () => {
    expect(secondsLeft(T + 4000, T)).toBe(4)
    expect(secondsLeft(T + 3001, T)).toBe(4)
    expect(secondsLeft(T + 3000, T)).toBe(3)
    expect(secondsLeft(T, T)).toBe(1)
    expect(secondsLeft(T - 500, T)).toBe(1)
  })

  it('keeps the person signed in while a dialog shows them text that would be lost, and says why', () => {
    const conflict = 'Your save conflicted: choose what to keep before you sign out.'
    const unsaved = "Your change wasn't saved: copy your text before you sign out."
    expect(keptByDialog([])).toBeNull()
    expect(keptByDialog(['palette', 'invite'])).toBeNull()
    expect(keptByDialog(['page-conflict'])).toBe(conflict)
    expect(keptByDialog(['notes-conflict'])).toBe(conflict)
    expect(keptByDialog(['page-unsaved'])).toBe(unsaved)
    expect(keptByDialog(['palette', 'page-unsaved', 'page-conflict']), 'the first one shown').toBe(unsaved)
  })
})
