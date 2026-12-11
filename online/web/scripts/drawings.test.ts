import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { absoluteStart, pathOf, source, SYMBOLS, TARGET, UI } from './drawings.mjs'

const svg = (shapes: string) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor">${shapes}</svg>`

describe('the project icons’ drawings', () => {
  it('draw each of an SVG’s shapes as one path', () => {
    expect(pathOf(svg('<path d="M12 2v2" /><path d="M2 12h2" />'))).toBe('M12 2v2M2 12h2')
    expect(pathOf(svg('<circle cx="17.5" cy="17.5" r="3.5" />'))).toBe('M14 17.5a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0 -7 0')
    expect(pathOf(svg('<ellipse cx="12" cy="12" rx="10" ry="6" />'))).toBe('M2 12a10 6 0 1 0 20 0a10 6 0 1 0 -20 0')
    expect(pathOf(svg('<rect x="3" y="14" width="7" height="7" />'))).toBe('M3 14h7v7h-7z')
    expect(pathOf(svg('<rect width="7" height="7" x="3" y="14" rx="1" />'))).toBe(
      'M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1 -1 1h-5a1 1 0 0 1 -1 -1v-5a1 1 0 0 1 1 -1z',
    )
    // A corner can't be rounder than half the side.
    expect(pathOf(svg('<rect x="0" y="0" width="4" height="10" rx="3" />'))).toBe(
      'M2 0h0a2 2 0 0 1 2 2v6a2 2 0 0 1 -2 2h0a2 2 0 0 1 -2 -2v-6a2 2 0 0 1 2 -2z',
    )
    expect(pathOf(svg('<line x1="12" x2="12" y1="8" y2="12" />'))).toBe('M12 8L12 12')
    expect(pathOf(svg('<polyline points="22 12 18 12 15 21" />'))).toBe('M22 12L18 12L15 21')
    expect(pathOf(svg('<polygon points="1,2 3,4 5,6" />'))).toBe('M1 2L3 4L5 6z')
  })

  it('make a path that starts with a relative move absolute, so it can follow another', () => {
    expect(absoluteStart('m4.93 4.93 1.41 1.41')).toBe('M4.93 4.93l1.41 1.41')
    expect(absoluteStart('m19.07 4.93-1.41 1.41')).toBe('M19.07 4.93l-1.41 1.41')
    expect(absoluteStart('m15 9 6-6')).toBe('M15 9l6-6')
    expect(absoluteStart('m2 2h4')).toBe('M2 2h4')
    expect(absoluteStart('M3 3l4 4')).toBe('M3 3l4 4')
    expect(pathOf(svg('<path d="M12 2v2" /><path d="m4.93 4.93 1.41 1.41" />'))).toBe('M12 2v2M4.93 4.93l1.41 1.41')
  })

  it('cover each of the Mac picker’s symbols and the screens’ own icons, from the installed package', () => {
    expect(SYMBOLS).toHaveLength(112)
    expect(new Set(SYMBOLS.map(([symbol]) => symbol)).size).toBe(112)
    expect(UI).toEqual(['moon-star', 'medal', 'chevron-left', 'chevron-right', 'minus'])
    // src/lib/drawings.ts is what the script writes now (run `node scripts/drawings.mjs` after an
    // update of lucide-static), with Lucide's license kept in the code browsers get.
    const written = readFileSync(TARGET, 'utf8')
    expect(written).toBe(source())
    expect(written.startsWith('/*! Lucide ')).toBe(true)
    expect(written).toContain('ISC License')
  })
})
