// Moving a row of a list to a new place (a project's pins on Pinned, the active projects in Manage
// Projects): where a row dropped on another lands, as the anchors its move sends, and where the line
// shows meanwhile (the desktop app's reorder.rs). Dragging them is reorder.svelte.ts.

/** Where a row goes: after one row and before another (null at either end). */
export interface Anchors {
  after: string | null
  before: string | null
}

/** Where `dragged` lands when dropped on the upper or lower (`below`) half of `target`, among `ids`
 * in their order: the rows it goes after and before; null when it would stay where it is, or
 * either isn't in the list. */
export function dropAnchors(ids: readonly string[], dragged: string, target: string, below: boolean): Anchors | null {
  const from = ids.indexOf(dragged)
  if (from < 0) return null
  const others = ids.filter((id) => id !== dragged)
  // Not among the others: not in the list, or the dragged row itself.
  const i = others.indexOf(target)
  if (i < 0) return null
  const anchors = below
    ? { after: others[i]!, before: others[i + 1] ?? null }
    : { after: others[i - 1] ?? null, before: others[i]! }
  const after = ids[from - 1] ?? null
  const before = ids[from + 1] ?? null
  return anchors.after === after && anchors.before === before ? null : anchors
}

/** Where `id` goes one place up (-1) or down (1) among `ids`, from the keyboard: null at the end it
 * can't pass. */
export function stepAnchors(ids: readonly string[], id: string, by: -1 | 1): Anchors | null {
  const from = ids.indexOf(id)
  const next = ids[from + by]
  if (from < 0 || next === undefined) return null
  return dropAnchors(ids, id, next, by === 1)
}

/** Where the line shows on `row` while a row being dragged would land at `anchors`: above the row it
 * goes before, or below the row it goes after when it goes last. */
export function lineOn(anchors: Anchors | null, row: string): 'above' | 'below' | null {
  if (anchors === null) return null
  if (anchors.before === row) return 'above'
  return anchors.before === null && anchors.after === row ? 'below' : null
}
