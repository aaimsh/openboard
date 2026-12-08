import { describe, expect, it } from 'vitest'
import { glyphColors, named, PRIORITY_MARKS } from './colors'
import { project } from './state/fixtures'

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

  it('draw a project’s glyph in its theme’s first two colors, else in its own color', () => {
    const p = project(1, 'WEB', 'Website', 'open', 'a')
    expect(glyphColors(p)).toEqual(['#5f3dc4', '#5f3dc4'])
    p.theme.colors = ['#6E5BF0']
    expect(glyphColors(p)).toEqual(['#6E5BF0', '#6E5BF0'])
    p.theme.colors = ['#6E5BF0', '#C45BD8', '#2F9E44']
    expect(glyphColors(p)).toEqual(['#6E5BF0', '#C45BD8'])
  })

  it('mark each priority as the prototype does', () => {
    expect(PRIORITY_MARKS).toEqual({
      urgent: ['!!', '#e03131'],
      high: ['▮▮▮', '#e8590c'],
      medium: ['▮▮', '#f08c00'],
      low: ['▮', '#1c7ed6'],
      none: ['–', '#adb5bd'],
    })
  })
})
