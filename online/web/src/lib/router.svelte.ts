// The address bar as state the screens read. `go` changes it without loading the page; back and
// forward, and a link typed or pasted into the address bar, change it too. Links in the app are
// plain `<a href>`s: a click on one opens its screen here (`inAppTarget` says which clicks).
import { inAppTarget } from './route'

export const here = $state({ path: location.pathname, search: location.search, hash: location.hash })

/** What the app keeps with an address it opened: the address it came from. */
interface Entry {
  from: string
}

function read() {
  here.path = location.pathname
  here.search = location.search
  here.hash = location.hash
}

/** Opens an address of the app. `replace` takes the place of the current one in the history, for
 * an address that shouldn't come back with Back (`/` once it has opened the workspace, a link
 * whose token was used). Opening the address that is open adds nothing to the history. */
export function go(address: string, { replace = false } = {}) {
  const url = new URL(address, location.href)
  const to = url.pathname + url.search + url.hash
  if (replace || url.href === location.href) {
    history.replaceState(history.state, '', to)
  } else {
    const entry: Entry = { from: location.pathname + location.search }
    history.pushState(entry, '', to)
  }
  read()
}

/** Closes the work item open over the screen (`?item=…`). When the app opened it from that screen,
 * this goes back there, so Back doesn't open it again; otherwise (a link from elsewhere, another
 * item opened from this one) the screen takes the item's place. */
export function closeItem() {
  const from = (history.state as Partial<Entry> | null)?.from
  if (from === location.pathname) history.back()
  else go(location.pathname, { replace: true })
}

/** Follows the address bar and the app's links until the returned function is called. */
export function followAddresses(): () => void {
  const click = (event: MouseEvent) => {
    const link = event.target instanceof Element ? event.target.closest('a[href]') : null
    if (!(link instanceof HTMLAnchorElement)) return
    const download = link.hasAttribute('download')
    const address = inAppTarget(event, { href: link.href, target: link.target, download }, location.origin)
    if (address === null) return
    event.preventDefault()
    go(address)
  }
  addEventListener('popstate', read)
  addEventListener('hashchange', read)
  document.addEventListener('click', click)
  return () => {
    removeEventListener('popstate', read)
    removeEventListener('hashchange', read)
    document.removeEventListener('click', click)
  }
}
