// How things move on the page. Someone who asks their system for less motion gets none: things
// take their new place at once.
import { firstWhere } from './search'

let lessMotion: MediaQueryList | undefined

export function reducedMotion(): boolean {
  lessMotion ??= matchMedia('(prefers-reduced-motion: reduce)')
  return lessMotion.matches
}

/** How far outside a list's box an item still counts as in sight: one that slides in from there
 * shows on the way. */
const MARGIN = 120
/** Svelte's cubicOut, as CSS. */
const EASE_OUT = 'cubic-bezier(0.33, 1, 0.68, 1)'

/**
 * Slides the items of a list that a change moved, from where they showed to their new place, as
 * Svelte's `animate:` does, but for a list of hundreds: only the items in sight are measured and
 * moved, and every read comes before any write, so a change costs one layout. An item that was out
 * of sight, hidden (the dragged card) or new just takes its place, and one whose size changed
 * slides without stretching. Items are the list's children with a `data-task`.
 */
export class ListGlide {
  #before = new Map<HTMLElement, { left: number; top: number }>()
  #running = new Set<Animation>()

  /** Notes where the items in sight show: call before the list changes. */
  measure(list: HTMLElement) {
    this.#before.clear()
    if (reducedMotion()) return
    for (const item of inSight(list, MARGIN)) {
      if (item.dataset.task === undefined) continue
      const r = item.getBoundingClientRect()
      this.#before.set(item, { left: r.left, top: r.top })
    }
  }

  /** Slides the items that moved: call once the list changed. */
  play(list: HTMLElement) {
    if (this.#before.size === 0) return
    // What still slides is stopped first, so every item is measured where the list puts it.
    for (const a of this.#running) a.cancel()
    this.#running.clear()
    const moves: { item: HTMLElement; dx: number; dy: number }[] = []
    for (const [item, from] of this.#before) {
      if (item.parentElement !== list) continue
      const r = item.getBoundingClientRect()
      const dx = from.left - r.left
      const dy = from.top - r.top
      if (r.height > 0 && (dx !== 0 || dy !== 0)) moves.push({ item, dx, dy })
    }
    this.#before.clear()
    for (const { item, dx, dy } of moves) {
      const a = item.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: 'none' }], {
        duration: 150,
        easing: EASE_OUT,
      })
      this.#running.add(a)
      a.onfinish = a.oncancel = () => this.#running.delete(a)
    }
  }
}

/**
 * The children of a list, one under the other, that reach into the part of it that shows or come
 * within `margin` px of it, in order, leaving out those with no height (`display: none`). Found by
 * halving, so a list of hundreds reads a few dozen positions: layout ones, which items sliding into
 * place don't change. The list must be positioned, so it is its children's offset parent.
 */
export function inSight(list: HTMLElement, margin: number): HTMLElement[] {
  const items = list.children as HTMLCollectionOf<HTMLElement>
  const top = list.scrollTop - margin
  const bottom = list.scrollTop + list.clientHeight + margin
  const first = firstWhere(0, items.length, (i) => edge(items, i, 'end') > top)
  const end = firstWhere(first, items.length, (i) => edge(items, i, 'start') >= bottom)
  const found: HTMLElement[] = []
  for (let i = first; i < end; i++) {
    const item = items[i]!
    if (item.offsetHeight > 0) found.push(item)
  }
  return found
}

/** Where the child at `i` starts or ends in its list; for one with no height, where the next one
 * with a height does (or Infinity), so that edges only grow along the list. */
function edge(items: HTMLCollectionOf<HTMLElement>, i: number, side: 'start' | 'end'): number {
  for (; i < items.length; i++) {
    const item = items[i]!
    const height = item.offsetHeight
    if (height > 0) return side === 'start' ? item.offsetTop : item.offsetTop + height
  }
  return Infinity
}

