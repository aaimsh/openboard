// What the signed-in page offers the screens inside it.
import { createContext } from 'svelte'
import type { Overlay } from './overlay'
import type { Op } from './state/ops'

export interface ShellContext {
  /** Shows the change at once and sends it. False when it can't be made; the person is told why. */
  change(op: Op): boolean
  /** Opens something over the page, in place of what was open. */
  open(overlay: Overlay): void
}

export const [shellContext, setShellContext] = createContext<ShellContext>()
