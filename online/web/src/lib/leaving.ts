// Signing out saves first (M7's state/ui.rs "Leaving" and views/leaving.rs, for Sign Out): "Saving…"
// while the person's last changes are on their way, and once waiting won't do (a change refused, no
// answer in ten seconds) the question whether to sign out anyway. A browser's sign-in is a cookie
// only the server can end, so offline signing out waits for the connection instead of asking (the
// desktop app could quit offline). Closing the tab asks with the browser's own question (Shell).

/** How long signing out waits for the server before asking (M7's SAVE_WAIT). */
export const SAVE_WAIT_MS = 10_000

/** Why the last changes can't reach the server now. */
export type Stuck =
  /** The connection is down: the changes wait for it, and so does signing out. */
  | { kind: 'offline' }
  /** The server hasn't answered in SAVE_WAIT_MS. */
  | { kind: 'slow' }
  /** The server refused changes meanwhile, in its words. */
  | { kind: 'refused'; reasons: readonly string[] }

/** Signing out, while the last changes go to the server. */
export interface Leaving {
  /** When the wait began (again, once the connection came back). */
  since: number
  /** Why waiting won't do, once it won't: the person is asked (or, offline, told). */
  stuck: Stuck | null
  /** What the server refused since signing out began. */
  refused: readonly string[]
  /** The person said to sign out anyway: only the connection is waited for. */
  anyway: boolean
}

/** What the page knows of the person's changes now. */
export interface Saving {
  /** Every change has reached the server (`Store.allSaved`). */
  saved: boolean
  /** The connection is live: changes go, and signing out can. */
  live: boolean
}

export function startLeaving(at: number): Leaving {
  return { since: at, stuck: null, refused: [], anyway: false }
}

/** Sign Out Anyway: what is on its way is given up, and signing out goes once the server can be
 * told. */
export function leaveAnyway(leaving: Leaving): Leaving {
  return { ...leaving, anyway: true }
}

/** A change refused while signing out: the question says so, rather than a toast. */
export function refusedWhileLeaving(leaving: Leaving, why: string): Leaving {
  return { ...leaving, refused: [...leaving.refused, why] }
}

/** Signing out goes once every change has reached the server and the server can be told; until
 * then it waits, and it asks once a change was refused or no answer came in SAVE_WAIT_MS (going
 * after all if the answer comes). Offline it waits for the connection; once back, the ten seconds
 * start again. The same object comes back when nothing changed. */
export function followLeaving(leaving: Leaving, saving: Saving, at: number): Leaving | 'go' {
  const { stuck, refused } = leaving
  const offline = (): Leaving => (stuck?.kind === 'offline' ? leaving : { ...leaving, stuck: { kind: 'offline' } })
  if (leaving.anyway) return saving.live ? 'go' : offline()
  if (refused.length > 0) {
    return stuck?.kind === 'refused' && stuck.reasons === refused
      ? leaving
      : { ...leaving, stuck: { kind: 'refused', reasons: refused } }
  }
  if (!saving.live) return offline()
  if (saving.saved) return 'go'
  if (stuck?.kind === 'offline') return { ...leaving, since: at, stuck: null }
  if (stuck === null && at - leaving.since >= SAVE_WAIT_MS) return { ...leaving, stuck: { kind: 'slow' } }
  return leaving
}

/** When "Saving…" turns into the question if nothing else happens; null once it has. */
export function askAt(leaving: Leaving): number | null {
  return leaving.stuck === null ? leaving.since + SAVE_WAIT_MS : null
}

/** What the dialog says. */
export interface LeavingWords {
  title: string
  text: string
  /** The button that stays signed in: Cancel while waiting, Stay once asked. */
  stay: 'Cancel' | 'Stay'
  /** It asks: Sign Out Anyway shows. */
  anyway: boolean
}

/** The dialog's words; `saved`: every change has reached the server (only the sign-in waits, as
 * after Sign Out Anyway). */
export function leavingWords(leaving: Leaving, saved: boolean): LeavingWords {
  const stuck = leaving.stuck
  if (stuck === null) {
    return {
      title: 'Saving…',
      text: 'Your last changes are on their way to the server. You are signed out once they arrive.',
      stay: 'Cancel',
      anyway: false,
    }
  }
  switch (stuck.kind) {
    case 'offline':
      return {
        title: 'Waiting for the connection',
        text:
          saved || leaving.anyway
            ? "You're offline, and signing out needs the server. You are signed out once the connection is back."
            : "You're offline, so your last changes haven't reached the server, and signing out needs the server " +
              'too. You are signed out once the connection is back and they arrive.',
        stay: 'Cancel',
        anyway: false,
      }
    case 'slow':
      return {
        title: 'Sign out anyway?',
        text:
          `The server hasn't confirmed your last changes in ${SAVE_WAIT_MS / 1000} seconds. Sign out now, and ` +
          'they may be lost.',
        stay: 'Stay',
        anyway: true,
      }
    case 'refused': {
      const what = stuck.reasons.length === 1 ? "A change wasn't saved" : "Some changes weren't saved"
      return { title: 'Sign out anyway?', text: `${what}: ${stuck.reasons.join(' ')}`, stay: 'Stay', anyway: true }
    }
  }
}
