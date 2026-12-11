import { describe, expect, it } from 'vitest'
import { dropAnchors, lineOn, stepAnchors } from './reorder'

const ids = ['1', '2', '3']

describe('moving a row of a list', () => {
  // The desktop app's reorder.rs test, as it was.
  it('puts a row dropped on another above or below it, and moves nothing that stays put', () => {
    expect(dropAnchors(ids, '3', '1', false)).toEqual({ after: null, before: '1' })
    expect(dropAnchors(ids, '3', '1', true)).toEqual({ after: '1', before: '2' })
    expect(dropAnchors(ids, '1', '3', true)).toEqual({ after: '3', before: null })
    // Onto itself, or onto the half of a neighbour next to it: where it already is.
    expect(dropAnchors(ids, '2', '2', true)).toBeNull()
    expect(dropAnchors(ids, '1', '2', false)).toBeNull()
    expect(dropAnchors(ids, '3', '2', true)).toBeNull()
    // Not in the list: nothing.
    expect(dropAnchors(ids, '9', '1', false)).toBeNull()
    expect(dropAnchors(ids, '9', '2', true)).toBeNull()
    expect(dropAnchors(ids, '1', '9', false)).toBeNull()
  })

  it('moves a row one place up or down from the keyboard, and not past either end', () => {
    expect(stepAnchors(ids, '2', -1)).toEqual({ after: null, before: '1' })
    expect(stepAnchors(ids, '3', -1)).toEqual({ after: '1', before: '2' })
    expect(stepAnchors(ids, '2', 1)).toEqual({ after: '3', before: null })
    expect(stepAnchors(ids, '1', 1)).toEqual({ after: '2', before: '3' })
    expect(stepAnchors(ids, '1', -1)).toBeNull()
    expect(stepAnchors(ids, '3', 1)).toBeNull()
    expect(stepAnchors(['1'], '1', 1)).toBeNull()
    expect(stepAnchors(ids, '9', 1)).toBeNull()
  })

  it('shows the line above the row it goes before, or below the last when it goes last', () => {
    const before2 = { after: '1', before: '2' }
    expect(ids.map((id) => lineOn(before2, id))).toEqual([null, 'above', null])
    const last = { after: '3', before: null }
    expect(ids.map((id) => lineOn(last, id))).toEqual([null, null, 'below'])
    const first = { after: null, before: '1' }
    expect(ids.map((id) => lineOn(first, id))).toEqual(['above', null, null])
    // Nowhere new: no line.
    expect(ids.map((id) => lineOn(null, id))).toEqual([null, null, null])
  })
})
