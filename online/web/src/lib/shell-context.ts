// What the signed-in page offers the screens inside it.
import { createContext } from 'svelte'
import type { Overlay } from './overlay'
import type { Op } from './state/ops'

export interface ShellContext {
  /** Shows the change at once and sends it. False when it can't be made; the person is told why. */
  change(op: Op): boolean
  /** Opens something over the page, in place of what was open. When it closes, the keyboard goes
   * back to what had it, or to `fallback` if that is gone (a row it deleted). */
  open(overlay: Overlay, fallback?: HTMLElement | null): void
}

export const [shellContext, setShellContext] = createContext<ShellContext>()
