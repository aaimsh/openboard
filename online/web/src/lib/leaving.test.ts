// Signing out saves first: M7's rules (ob-app state/ui.rs, "Leaving"), for Sign Out in a browser.
import { describe, expect, it } from 'vitest'
import {
  askAt,
  followLeaving,
  leaveAnyway,
  leavingWords,
  refusedWhileLeaving,
  SAVE_WAIT_MS,
  startLeaving,
  type Leaving,
} from './leaving'

const LIVE = { saved: false, live: true }
const SAVED = { saved: true, live: true }
const OFFLINE = { saved: false, live: false }

/** Follows a wait that hasn't gone. */
function waiting(next: Leaving | 'go'): Leaving {
  expect(next).not.toBe('go')
  return next as Leaving
}

describe('signing out', () => {
  it('goes at once with nothing on its way', () => {
    expect(followLeaving(startLeaving(0), SAVED, 0)).toBe('go')
  })

  it('waits until the server has every change, then goes', () => {
    const saving = waiting(followLeaving(startLeaving(1_000), LIVE, 1_000))
    expect(saving).toEqual({ since: 1_000, stuck: null, refused: [], anyway: false })
    expect(followLeaving(saving, LIVE, 4_000), 'still waiting, as it was').toBe(saving)
    expect(followLeaving(saving, SAVED, 4_000), 'the server has it').toBe('go')
  })

  it('asks once the server hasn’t answered in ten seconds, and goes if the answer comes after all', () => {
    expect(SAVE_WAIT_MS).toBe(10_000)
    const saving = waiting(followLeaving(startLeaving(0), LIVE, 0))
    expect(askAt(saving)).toBe(10_000)
    expect(followLeaving(saving, LIVE, 9_900)).toBe(saving)
    const asked = waiting(followLeaving(saving, LIVE, 10_000))
    expect(asked.stuck).toEqual({ kind: 'slow' })
    expect(askAt(asked), 'asked: nothing more to wait for').toBeNull()
    expect(followLeaving(asked, LIVE, 60_000), 'only if the person says so').toBe(asked)
    expect(followLeaving(asked, SAVED, 61_000)).toBe('go')
  })

  it('offline, waits for the connection, since the server ends the sign-in; once back it waits for the changes again', () => {
    const offline = waiting(followLeaving(startLeaving(0), OFFLINE, 0))
    expect(offline.stuck, 'at once').toEqual({ kind: 'offline' })
    expect(askAt(offline)).toBeNull()
    expect(followLeaving(offline, OFFLINE, 30_000)).toBe(offline)
    const saved = waiting(followLeaving(startLeaving(0), { saved: true, live: false }, 0))
    expect(saved.stuck, 'saved, but offline').toEqual({ kind: 'offline' })

    // Back: what waited is on its way now, and the ten seconds start again.
    const back = waiting(followLeaving(offline, LIVE, 40_000))
    expect(back).toEqual({ since: 40_000, stuck: null, refused: [], anyway: false })
    expect(followLeaving(back, LIVE, 49_999)).toBe(back)
    expect(waiting(followLeaving(back, LIVE, 50_000)).stuck).toEqual({ kind: 'slow' })
    expect(followLeaving(back, SAVED, 41_000)).toBe('go')

    // Gone again while asked about a slow server: waiting for the connection instead.
    const slow = waiting(followLeaving(back, LIVE, 50_000))
    expect(waiting(followLeaving(slow, OFFLINE, 51_000)).stuck).toEqual({ kind: 'offline' })
  })

  it('asks when the server refuses a change meanwhile, with its words, even once the rest is saved', () => {
    const saving = waiting(followLeaving(startLeaving(0), LIVE, 0))
    const refused = refusedWhileLeaving(saving, 'You can view this project but not change it.')
    const asked = waiting(followLeaving(refused, SAVED, 100))
    expect(asked.stuck).toEqual({ kind: 'refused', reasons: ['You can view this project but not change it.'] })
    expect(followLeaving(asked, SAVED, 200), 'asked once').toBe(asked)
    expect(waiting(followLeaving(asked, OFFLINE, 300)).stuck?.kind, 'offline too').toBe('refused')
    const twice = refusedWhileLeaving(asked, 'This page is archived. Restore it to change it.')
    expect(waiting(followLeaving(twice, SAVED, 400)).stuck).toEqual({
      kind: 'refused',
      reasons: ['You can view this project but not change it.', 'This page is archived. Restore it to change it.'],
    })
  })

  it('once the person says to sign out anyway, waits only for the connection', () => {
    const asked = waiting(followLeaving(startLeaving(0), LIVE, 10_000))
    expect(asked.stuck).toEqual({ kind: 'slow' })
    const anyway = leaveAnyway(asked)
    expect(followLeaving(anyway, LIVE, 10_100), 'what is on its way is let go').toBe('go')
    const refused = waiting(followLeaving(refusedWhileLeaving(startLeaving(0), 'Not yours.'), SAVED, 0))
    expect(followLeaving(leaveAnyway(refused), SAVED, 100)).toBe('go')

    // Offline the server can't end the sign-in: it waits for the connection, then goes.
    const offline = waiting(followLeaving(anyway, OFFLINE, 10_200))
    expect(offline.stuck).toEqual({ kind: 'offline' })
    expect(followLeaving(offline, OFFLINE, 20_000)).toBe(offline)
    expect(leavingWords(offline, false).text, 'what was on its way is given up').toBe(
      "You're offline, and signing out needs the server. You are signed out once the connection is back.",
    )
    expect(followLeaving(offline, LIVE, 30_000)).toBe('go')
  })

  it('says what it waits for, and once it asks, what signing out now costs', () => {
    const saving = startLeaving(0)
    expect(leavingWords(saving, false)).toEqual({
      title: 'Saving…',
      text: 'Your last changes are on their way to the server. You are signed out once they arrive.',
      stay: 'Cancel',
      anyway: false,
    })
    expect(leavingWords({ ...saving, stuck: { kind: 'offline' } }, false)).toEqual({
      title: 'Waiting for the connection',
      text:
        "You're offline, so your last changes haven't reached the server, and signing out needs the server too. " +
        'You are signed out once the connection is back and they arrive.',
      stay: 'Cancel',
      anyway: false,
    })
    expect(leavingWords({ ...saving, stuck: { kind: 'offline' } }, true).text).toBe(
      "You're offline, and signing out needs the server. You are signed out once the connection is back.",
    )
    expect(leavingWords({ ...saving, stuck: { kind: 'slow' } }, false)).toEqual({
      title: 'Sign out anyway?',
      text: "The server hasn't confirmed your last changes in 10 seconds. Sign out now, and they may be lost.",
      stay: 'Stay',
      anyway: true,
    })
    expect(leavingWords({ ...saving, stuck: { kind: 'refused', reasons: ['Not yours.'] } }, true)).toEqual({
      title: 'Sign out anyway?',
      text: "A change wasn't saved: Not yours.",
      stay: 'Stay',
      anyway: true,
    })
    expect(leavingWords({ ...saving, stuck: { kind: 'refused', reasons: ['Not yours.', 'Gone.'] } }, true).text).toBe(
      "Some changes weren't saved: Not yours. Gone.",
    )
  })
})
