// The app's addresses. Everything in a workspace lives under `/w/<workspace>/…`, so a link to a
// board or a work item opens it, and back and forward move between screens. Invite and reset
// links carry their token after `#` (`/join#TOKEN`, `/join#reset-TOKEN`), which the browser never
// sends to the server, so no log keeps it.

export type Route =
  | { screen: 'sign-in' }
  | { screen: 'setup' }
  /** `/join` without a token: paste the link someone gave you. */
  | { screen: 'link' }
  | { screen: 'join'; token: string }
  | { screen: 'reset'; token: string }
  /** A workspace's screens; `path` is the rest of the address, read by the shell. */
  | { screen: 'workspace'; slug: string; path: string[] }
  | { screen: 'not-found' }

/** A token as it may appear in a link: letters, digits, `-` and `_` (`ob_sdk::auth::path_part`). */
function tokenPart(text: string): string {
  return text.replace(/[^A-Za-z0-9_-]/g, '')
}

function linkToken(fragment: string): { kind: 'invite' | 'reset'; token: string } | null {
  let text = fragment
  try {
    text = decodeURIComponent(fragment)
  } catch {
    // Kept as it is; the characters a token can't have are dropped below.
  }
  const reset = text.startsWith('reset-')
  const token = tokenPart(reset ? text.slice('reset-'.length) : text)
  return token === '' ? null : { kind: reset ? 'reset' : 'invite', token }
}

export function parseRoute(pathname: string, hash: string): Route {
  let parts: string[]
  try {
    parts = pathname
      .split('/')
      .filter((part) => part !== '')
      .map((part) => decodeURIComponent(part))
  } catch {
    return { screen: 'not-found' }
  }
  const [first, ...rest] = parts
  if (first === undefined) return { screen: 'sign-in' }
  if (first === 'setup' && rest.length === 0) return { screen: 'setup' }
  if (first === 'join' && rest.length === 0) {
    const link = linkToken(hash.replace(/^#/, ''))
    if (link === null) return { screen: 'link' }
    return link.kind === 'reset' ? { screen: 'reset', token: link.token } : { screen: 'join', token: link.token }
  }
  if (first === 'w' && rest.length > 0) return { screen: 'workspace', slug: rest[0]!, path: rest.slice(1) }
  return { screen: 'not-found' }
}

export function workspacePath(slug: string, ...path: string[]): string {
  return ['', 'w', slug, ...path].map(encodeURIComponent).join('/')
}

/** What a pasted invite or reset link leads to (`ob_sdk::auth::parse_link`): its token, and the
 * link itself when it is a whole web address (it may be another server's), or null when it is
 * neither a link nor a token. */
export function parseLink(text: string): { kind: 'invite' | 'reset'; token: string; url: string | null } | null {
  const trimmed = text.trim()
  if (trimmed === '') return null
  const hash = trimmed.indexOf('#')
  if (hash < 0) {
    if (trimmed.includes('://')) return null
    const link = linkToken(trimmed)
    return link === null ? null : { ...link, url: null }
  }
  const link = linkToken(trimmed.slice(hash + 1))
  const web = /^https?:\/\//.test(trimmed)
  // An address in another scheme isn't a link the server made.
  if (link === null || (!web && trimmed.slice(0, hash).includes('://'))) return null
  return { ...link, url: web ? trimmed : null }
}

/** A click, as far as following a link goes. */
export interface Click {
  button: number
  metaKey: boolean
  ctrlKey: boolean
  shiftKey: boolean
  altKey: boolean
  defaultPrevented: boolean
}

/** The address a click on a link opens in the app without loading the page again, or null when
 * the browser should follow it itself: in a new tab or window (a modifier key, the middle button,
 * a target), a download, another site, or the API. */
export function inAppTarget(
  click: Click,
  link: { href: string; target: string; download: boolean },
  origin: string,
): string | null {
  if (click.defaultPrevented || click.button !== 0) return null
  if (click.metaKey || click.ctrlKey || click.shiftKey || click.altKey) return null
  if ((link.target !== '' && link.target !== '_self') || link.download) return null
  let url: URL
  try {
    url = new URL(link.href)
  } catch {
    return null
  }
  if (url.origin !== origin || url.pathname.startsWith('/api/')) return null
  return url.pathname + url.search + url.hash
}
