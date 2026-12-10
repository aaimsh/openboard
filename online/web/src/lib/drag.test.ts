import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { slotIn } from './drag.svelte'

const GAP = 6
const PADDING = 4

/** A lane's list as the page lays it out, one under the other: cards (their heights), the slot
 * ('slot', as tall as the dragged card) and the dragged card ('away', out of sight: no box). */
function column(items: readonly (number | 'slot' | 'away')[], slotHeight = 40): HTMLElement {
  let top = PADDING
  const children = items.map((item, i) => {
    const away = item === 'away'
    const height = item === 'slot' ? slotHeight : away ? 0 : item
    const child = {
      dataset: item === 'slot' ? {} : { task: `t${i}` },
      classList: { contains: (name: string) => name === 'away' && away },
      offsetTop: away ? 0 : top,
      offsetHeight: height,
    }
    if (!away) top += height + GAP
    return child
  })
  return { children } as unknown as HTMLElement
}

describe('the slot under the pointer in a lane', () => {
  beforeEach(() => vi.stubGlobal('getComputedStyle', () => ({ rowGap: `${GAP}px` })))
  afterEach(() => vi.unstubAllGlobals())

  it('is after every card whose middle is above the pointer', () => {
    const list = column([40, 200, 40])
    // Middles: 24, 150, 276.
    expect(slotIn(list, 0)).toBe(0)
    expect(slotIn(list, 24)).toBe(0)
    expect(slotIn(list, 25)).toBe(1)
    expect(slotIn(list, 150)).toBe(1)
    expect(slotIn(list, 151)).toBe(2)
    expect(slotIn(list, 277)).toBe(3)
    expect(slotIn(column([]), 50), 'an empty lane').toBe(0)
  })

  it('measures the cards as if the slot weren’t there, so it stays put as the slot moves', () => {
    // The slot first: the cards below it are a slot further down, and measured where they'd be
    // without it (middles 24, 150, 276), the slot itself not counting.
    const list = column(['slot', 40, 200, 40])
    expect(slotIn(list, 24)).toBe(0)
    expect(slotIn(list, 100)).toBe(1)
    expect(slotIn(list, 150), 'the gap is part of what the slot takes').toBe(1)
    expect(slotIn(list, 153)).toBe(2)
    expect(slotIn(list, 277)).toBe(3)
    // The slot between cards: those above it are where they are.
    const between = column([40, 'slot', 200, 40])
    expect(slotIn(between, 24)).toBe(0)
    expect(slotIn(between, 100)).toBe(1)
    expect(slotIn(between, 151)).toBe(2)
    expect(slotIn(between, 277)).toBe(3)
  })

  it('leaves out the dragged card, wherever it is', () => {
    expect(slotIn(column(['away', 40, 200, 40]), 100)).toBe(1)
    expect(slotIn(column([40, 'away', 200, 40]), 151)).toBe(2)
    expect(slotIn(column([40, 200, 'away', 40]), 25)).toBe(1)
    expect(slotIn(column([40, 200, 40, 'away']), 500)).toBe(3)
    expect(slotIn(column(['away', 'slot', 40, 200, 40]), 151), 'with the slot').toBe(2)
    expect(slotIn(column([40, 'slot', 200, 'away', 40]), 277)).toBe(3)
  })
})
