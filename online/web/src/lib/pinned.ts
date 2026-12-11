// Pinned's rules (the prototype's page, by project as M6's): what a pin's row is called, and which
// pins can be moved or taken away: not one the server hasn't made yet, which has no id there.
import { standInPinId } from './state/ops'
import type { Pinned } from './state/query'

export const NOTHING_PINNED =
  'Nothing pinned. Open a work item and choose Pin, or pin a module from Labels and modules.'
export const DRAG_NOTE = "Drag a pin to change its place among its project's pins."

/** What a pin's row is called: its work item's title, or its module's name. */
export function pinTitle(p: Pinned): string {
  return p.kind === 'task' ? p.task.title : p.module.name
}

/** Whether the server has made the pin (it names pins). */
export function made(p: Pinned): boolean {
  return p.pin.id !== standInPinId(p.pin.item_id)
}

/** The pins of a project that can be moved, in their order: the ones the server has made. */
export function movablePins(pins: readonly Pinned[]): string[] {
  return pins.filter(made).map((p) => p.pin.id)
}
