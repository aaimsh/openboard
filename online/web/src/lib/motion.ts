// How things move on the page. Someone who asks their system for less motion gets none: things
// take their new place at once.
import type { AnimationConfig } from 'svelte/animate'
import { cubicOut } from 'svelte/easing'

export function reducedMotion(): boolean {
  return matchMedia('(prefers-reduced-motion: reduce)').matches
}

/** For `animate:` on a list's items: an item the list moved slides from where it was, by moving
 * only (one whose size changed doesn't stretch on the way), and one that was out of sight (the
 * dragged card) or new just takes its place. */
export function glide(_node: Element, { from, to }: { from: DOMRect; to: DOMRect }): AnimationConfig {
  const dx = from.left - to.left
  const dy = from.top - to.top
  if (from.width === 0 || from.height === 0 || (dx === 0 && dy === 0) || reducedMotion()) return { duration: 0 }
  return { duration: 150, easing: cubicOut, css: (_t, u) => `transform: translate(${u * dx}px, ${u * dy}px)` }
}
