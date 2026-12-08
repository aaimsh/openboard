// How things move on the page. Someone who asks their system for less motion gets none: things
// take their new place at once.

export function reducedMotion(): boolean {
  return matchMedia('(prefers-reduced-motion: reduce)').matches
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
 * slides without stretching. Items are known by their `data-task`.
 */
export class ListGlide {
  #before = new Map<string, { left: number; top: number }>()
  #running = new Set<Animation>()

  /** Notes where the items in sight show: call before the list changes. */
  measure(list: HTMLElement) {
    this.#before.clear()
    if (reducedMotion()) return
    const sight = list.getBoundingClientRect()
    for (const item of list.children as HTMLCollectionOf<HTMLElement>) {
      const key = item.dataset.task
      if (key === undefined) continue
      const r = item.getBoundingClientRect()
      if (r.height > 0 && r.bottom > sight.top - MARGIN && r.top < sight.bottom + MARGIN) {
        this.#before.set(key, { left: r.left, top: r.top })
      }
    }
  }

  /** Slides the items that moved: call once the list changed. */
  play(list: HTMLElement) {
    if (this.#before.size === 0) return
    // What still slides is stopped first, so every item is measured where the list puts it.
    for (const a of this.#running) a.cancel()
    this.#running.clear()
    const moves: { item: HTMLElement; dx: number; dy: number }[] = []
    for (const item of list.children as HTMLCollectionOf<HTMLElement>) {
      const key = item.dataset.task
      const from = key === undefined ? undefined : this.#before.get(key)
      if (from === undefined) continue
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
