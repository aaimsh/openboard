// The Account screen (M3's people.rs account): the person's name, their password, and where they
// are signed in. Its API tokens (M7's) are tokens.ts's.
import { ago } from './sheet'
import { requiredText } from './state/rules'
import type { SessionInfo } from './types/SessionInfo'

/** The shortest password the server takes (ob-server's MIN_PASSWORD_LEN). */
export const MIN_PASSWORD = 10

/** M7's: API tokens are for agents, which a new password doesn't stop. */
export const PASSWORD_NOTE =
  'Changing your password signs out your other sessions. API tokens keep working until they expire or you revoke ' +
  'them below.'
export const PASSWORD_CHANGED = 'Password changed. Your other sessions are signed out.'
export const SESSION_ENDED = 'Session revoked. That computer is signed out at its next request.'

/** What Save does with the name typed: `problem` when it can't be a name (the server's words),
 * `name` to send, trimmed, or nothing when it is the name already. */
export function nameToSave(typed: string, current: string): { problem: string } | { name: string } | null {
  const name = requiredText(typed)
  if (name === null) return { problem: 'Name cannot be empty.' }
  return name === current ? null : { name }
}

/** Why the password can't be sent yet, or null. Characters are counted as the server counts them,
 * so an Arabic letter or an emoji is one. */
export function passwordProblem(current: string, next: string): string | null {
  if (current === '') return 'Type your current password.'
  if ([...next].length < MIN_PASSWORD) return `Use at least ${MIN_PASSWORD} characters.`
  return null
}

/** When a session was last used: "now" for this one, else as the prototype says it. */
export function lastUsed(session: SessionInfo, now: Date): string {
  return session.current ? 'now' : ago(session.last_used_at ?? session.created_at, now)
}
