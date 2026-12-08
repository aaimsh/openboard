// What the sign-in screens show and where their links go. The server builds these answers with
// json!, so their types are written here (as in me.ts).
import { api, ApiError } from './api'
import { parseLink } from './route'

/** The link under a sign-in screen's card. */
export interface Back {
  href: string
  label: string
}

/** `GET /api/v1/meta`. */
export interface Meta {
  product: string
  version: string
  api: number
  /** A workspace exists: first-time setup has run. */
  set_up: boolean
  min_client_version: string
}

/** `GET /api/v1/invites/{token}`: who invites, to which workspace, as what, and to which projects
 * in which role, in the sidebar's order. */
export interface InvitePreview {
  workspace_name: string
  role: string
  invited_by: string
  invited_by_color: string
  projects: { name: string; role: string }[]
}

/** `GET /api/v1/password-resets/{token}`: whose password the link sets. */
export interface ResetPreview {
  name: string
}

/** "Join as a member", "Join as an admin". */
export function joinTitle(role: string): string {
  return `Join as ${/^[aeiou]/i.test(role) ? 'an' : 'a'} ${role}`
}

/** Where a pasted invite or reset link opens: its screen in this app when the link is this
 * server's or only a token, the link itself when it is another server's, or null when it isn't an
 * invite or reset link. */
export function linkAddress(text: string, origin: string): string | null {
  const link = parseLink(text)
  if (link === null) return null
  const path = `/join#${link.kind === 'reset' ? 'reset-' : ''}${link.token}`
  if (link.url === null) return path
  let url: URL
  try {
    url = new URL(link.url)
  } catch {
    return null
  }
  return url.origin === origin ? path : link.url
}

/** What checking an invite or reset link found. */
export type Checked<T> =
  | { state: 'ready'; preview: T }
  /** Used, revoked or expired (410). */
  | { state: 'gone' }
  /** The server couldn't say: unreachable, or failing. */
  | { state: 'problem'; message: string }

/** Asks the server about a link before its screen shows: who sent the invite, or whose password
 * the reset link sets. */
export async function checkLink<T>(path: string, fetcher?: Parameters<typeof api>[3]): Promise<Checked<T>> {
  try {
    return { state: 'ready', preview: await api<T>('GET', path, undefined, fetcher) }
  } catch (e) {
    if (e instanceof ApiError && e.status === 410) return { state: 'gone' }
    return { state: 'problem', message: e instanceof Error ? e.message : String(e) }
  }
}
