// API tokens (M7's views/tokens.rs), on the Account screen: what a person may name one and how long
// it may last (ob_shared::rules::tokens), the New API Token dialog's choices and request, the sheet
// that shows a new token once with how to sign `ob` in with it, and Account's rows. They load with
// Account and the token dialogs; the person's tokens themselves are `token-list.svelte.ts`'s.
import { ago } from './sheet'
import { shortDate } from './shell'
import type { Call } from './state/calls'
import { Invalid } from './state/invalid'
import { trim } from './state/text'
import { compareTimes, localDate, timeAt } from './state/time'
import type { ApiTokenRecord } from './types/ApiTokenRecord'
import type { TokenScope } from './types/TokenScope'

/** The longest name the server takes (MAX_TOKEN_NAME). */
export const MAX_TOKEN_NAME = 60
/** How long a token lasts unless its maker picks otherwise (DEFAULT_TOKEN_DAYS). */
export const DEFAULT_TOKEN_DAYS = 90

/** `token_name`: a token's name as stored, one line, trimmed, 1 to 60 characters. */
export function tokenName(value: string): string | Invalid {
  const name = trim(value)
  if (name === '') return new Invalid('Name the token, such as the agent or computer that uses it.', 'name')
  if (/[\n\r]/.test(name)) return new Invalid("A token's name is one line.", 'name')
  // Characters as Rust counts them: an Arabic letter or an emoji is one.
  if ([...name].length > MAX_TOKEN_NAME) {
    return new Invalid(`A token's name has at most ${MAX_TOKEN_NAME} characters.`, 'name')
  }
  return name
}

/** How long a new token lasts, as the dialog offers it, the default (90 days) second. */
export const EXPIRES = ['30', '90', '365', 'never'] as const
export type Expires = (typeof EXPIRES)[number]
export const EXPIRES_TITLES: Readonly<Record<Expires, string>> = {
  '30': '30 days',
  '90': '90 days',
  '365': 'a year',
  never: 'never',
}

/** Days until a token expires; null: never. */
export function expiresInDays(expires: Expires): number | null {
  return expires === 'never' ? null : Number(expires)
}

/** What a token may do, as the dialog offers it: reading and changing first, the default. */
export const SCOPES: readonly TokenScope[] = ['write', 'read']
export const SCOPE_TITLES: Readonly<Record<TokenScope, string>> = {
  write: 'Read and change: works on what you can change, as you',
  read: 'Read only: never changes anything',
}

/** A scope's name (`TokenScope::display`). */
const SCOPE_NAMES: Readonly<Record<TokenScope, string>> = { write: 'Read and change', read: 'Read only' }

/** What the New API Token dialog holds besides the name. */
export interface TokenForm {
  scope: TokenScope
  expires: Expires
}

/** Read and change, for 90 days: what an agent doing work needs, for a while. */
export function newTokenForm(): TokenForm {
  return { scope: 'write', expires: '90' }
}

export type MakeToken = Extract<Call, { type: 'MakeApiToken' }>

/** The token as the server gets it, or why it can't be asked for (the server's rule for a name). */
export function tokenCall(form: TokenForm, name: string): { call: MakeToken } | { error: string } {
  const stored = tokenName(name)
  if (stored instanceof Invalid) return { error: stored.message }
  const call: MakeToken = {
    type: 'MakeApiToken',
    name: stored,
    scope: form.scope,
    expires_in_days: expiresInDays(form.expires),
  }
  return { call }
}

/** The lines that sign `ob` in to this server and add it to Claude Code (any MCP client takes the
 * same command). The token isn't in them: `ob login` asks for it. */
export function commands(server: string): string {
  return `ob login ${server}\nclaude mcp add openboard-online -- ob mcp`
}

/** A token's date on this browser's calendar: "Mar 6", with the year when it isn't this one
 * ("Mar 6, 2027": a token that lasts a year ends on today's date). */
export function tokenDate(at: string, now: Date): string {
  const then = new Date(at)
  const day = shortDate(localDate(then))
  return then.getFullYear() === now.getFullYear() ? day : `${day}, ${then.getFullYear()}`
}

/** What the sheet that shows a new token says of it: what it may do, and until when. */
export function readyNote(scope: TokenScope, expiresAt: string | null, now: Date): string {
  const can = scope === 'write' ? 'It reads and changes what you can' : 'It only reads what you can see'
  const until = expiresAt === null ? 'and never expires' : `until ${tokenDate(expiresAt, now)}`
  return `Copy the token now: this is the only time it is shown. ${can}, as you, in this workspace, ${until}.`
}

/** Under the New API Token dialog's heading. */
export const NEW_TOKEN_NOTE =
  "For an agent or a script that works as you through ob, OpenBoard Online's command. It sees and changes " +
  'what you can, in this workspace only.'
/** Before the commands, on the sheet that shows a new token. */
export const SIGN_IN_NOTE =
  'On the computer the agent runs on, sign ob in and paste the token when it asks. Then add ob to Claude ' +
  'Code, or any MCP client, with the second line:'
/** Where `ob` comes from. (The desktop app said where its own was; a browser has none.) */
export const WHERE_OB = 'ob for macOS, Windows and Linux comes with each OpenBoard Online release.'
/** Under Account's API Tokens heading. */
export const TOKENS_NOTE =
  'Agents and scripts sign in with a token through ob. A token acts as you, with your access, in this ' +
  'workspace only. Revoking one stops it at once.'
export const NO_TOKENS = 'No API tokens yet.'
/** The question before a token is revoked. */
export const REVOKE_NOTE =
  "Anything that uses it, such as ob or an MCP client, stops working at once. This can't be undone."
export const TOKEN_REVOKED = 'API token revoked. Anything using it stops working now.'

/** A token as Account's list shows it. */
export interface TokenRow {
  token: ApiTokenRecord
  /** Under its name: what it may do and when it was made ("Read only · made Dec 1"). */
  about: string
  /** When it was last used: "never", "5m ago", "Dec 3". */
  used: string
  /** When it stops working: "Mar 1", "expired Dec 1" or "never". */
  expires: string
  /** It has expired. It stays listed, so the person sees why an agent stopped. */
  expired: boolean
}

export function tokenRow(token: ApiTokenRecord, now: Date): TokenRow {
  const at = token.expires_at
  const expired = at !== null && compareTimes(at, timeAt(now.getTime())) <= 0
  return {
    token,
    about: `${SCOPE_NAMES[token.scope]} · made ${tokenDate(token.created_at, now)}`,
    used: token.last_used_at === null ? 'never' : ago(token.last_used_at, now),
    expires: at === null ? 'never' : `${expired ? 'expired ' : ''}${tokenDate(at, now)}`,
    expired,
  }
}
