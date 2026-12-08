import { describe, expect, it } from 'vitest'
import { named } from './colors'

describe('colors', () => {
  it('give the stored names their colors (M2’s palette)', () => {
    expect(
      ['indigo', 'blue', 'teal', 'green', 'yellow', 'orange', 'red', 'pink', 'purple'].map((name) => named(name)),
    ).toEqual(['#5f3dc4', '#1c7ed6', '#0c8599', '#2f9e44', '#f59f00', '#e8590c', '#e03131', '#d6336c', '#9c36b5'])
  })

  it('take a color written as #RRGGBB as it is, and anything else as gray', () => {
    expect(named('#6E5BF0')).toBe('#6E5BF0')
    for (const odd of ['', 'gray', 'Blue', '#fff', '#12345g', 'red; background: url(x)']) {
      expect(named(odd), odd).toBe('#868e96')
    }
  })
})
