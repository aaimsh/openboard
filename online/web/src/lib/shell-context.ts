// What the signed-in page offers the screens inside it.
import { createContext } from 'svelte'
import type { Overlay } from './overlay'
import type { Call } from './state/calls'
import type { Op } from './state/ops'

export interface ShellContext {
  /** Shows the change at once and sends it. False when it can't be made; the person is told why. */
  change(op: Op): boolean
  /** Opens something over the page, in place of what was open. When it closes, the keyboard goes
   * back to what had it, or to `fallback` if that is gone (a row it deleted). */
  open(overlay: Overlay, fallback?: HTMLElement | null): void
  /** Asks the server for something that isn't a change shown at once (a link, the audit log), after
   * the changes made before it. Fails with the server's reason (an `ApiError`); once the page signs
   * out or leaves the workspace, it never answers. */
  call<T>(call: Call): Promise<T>
}

export const [shellContext, setShellContext] = createContext<ShellContext>()
