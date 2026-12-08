// The address bar as state the screens read. `go` changes it without loading the page; back and
// forward, and a link typed or pasted into the address bar, change it too. Links in the app are
// plain `<a href>`s: a click on one opens its screen here (`inAppTarget` says which clicks).
import { inAppTarget } from './route'

export const here = $state({ path: location.pathname, hash: location.hash })

function read() {
  here.path = location.pathname
  here.hash = location.hash
}

/** Opens an address of the app. `replace` takes the place of the current one in the history, for
 * an address that shouldn't come back with Back (`/` once it has opened the workspace, a link
 * whose token was used). Opening the address that is open adds nothing to the history. */
export function go(address: string, { replace = false } = {}) {
  const url = new URL(address, location.href)
  const same = url.href === location.href
  history[replace || same ? 'replaceState' : 'pushState'](null, '', url.pathname + url.search + url.hash)
  read()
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
