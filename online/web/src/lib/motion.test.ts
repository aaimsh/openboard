import { describe, expect, it } from 'vitest'
import { inSight } from './motion'

/** A list showing `height` px of its content from `scrollTop`, holding `count` items of 70 px
 * with 6 px between them, from 4 px down; those at `hidden` have no box (`display: none`). Counts
 * the positions read. */
function list(count: number, scrollTop: number, height: number, hidden: readonly number[] = []) {
  let reads = 0
  let top = 4
  const children = Array.from({ length: count }, (_, i) => {
    const none = hidden.includes(i)
    const at = top
    if (!none) top += 76
    return {
      name: none ? `hidden ${i}` : `item ${i}`,
      get offsetTop() {
        reads++
        return none ? 0 : at
      },
      get offsetHeight() {
        reads++
        return none ? 0 : 70
      },
    }
  })
  const element = { children, scrollTop, clientHeight: height } as unknown as HTMLElement
  return { element, reads: () => reads }
}

const names = (items: HTMLElement[]) => items.map((i) => (i as unknown as { name: string }).name)
const items = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, k) => `item ${from + k}`)

describe('the items of a list in sight', () => {
  it('are those that reach into the part that shows, or within the margin of it', () => {
    // Shows 500..900; with 120 px either side, 380..1020: items 5 (384..454) to 13 (992..1062).
    expect(names(inSight(list(30, 500, 400).element, 120))).toEqual(items(5, 13))
    // An item ending at the line above is out, as is one starting at the line below.
    expect(names(inSight(list(30, 498, 400).element, 120)), 'item 4 ends at 378').toEqual(items(5, 13))
    expect(names(inSight(list(30, 497, 400).element, 120))).toEqual(items(4, 13))
    expect(names(inSight(list(30, 548, 400).element, 120)), 'item 14 starts at 1068').toEqual(items(5, 13))
    expect(names(inSight(list(30, 549, 400).element, 120))).toEqual(items(5, 14))
    expect(names(inSight(list(30, 500, 400).element, 0))).toEqual(items(6, 11))
    expect(names(inSight(list(30, 0, 400).element, 120)), 'at the top').toEqual(items(0, 6))
    expect(names(inSight(list(6, 0, 400).element, 120)), 'all of a short list').toEqual(items(0, 5))
    expect(inSight(list(0, 0, 400).element, 120), 'an empty one').toEqual([])
  })

  it('leave out items with no box, wherever they are, and find the others all the same', () => {
    for (let at = 0; at <= 30; at++) {
      const shown = names(inSight(list(31, 500, 400, [at]).element, 120))
      // The hidden item takes no room: the items after it are where the ones before were.
      const expected = items(5, 13).map((name) => {
        const n = Number(name.split(' ')[1])
        return `item ${n >= at ? n + 1 : n}`
      })
      expect(shown, `hidden at ${at}`).toEqual(expected)
    }
  })

  it('reads a few positions of a long list', () => {
    const long = list(1000, 30000, 600)
    expect(inSight(long.element, 120).length).toBeGreaterThan(5)
    expect(long.reads()).toBeLessThan(100)
  })
})
