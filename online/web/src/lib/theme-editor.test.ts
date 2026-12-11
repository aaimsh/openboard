import { describe, expect, it } from 'vitest'
import { project, WEB } from './state/fixtures'
import {
  add,
  dialValue,
  drag,
  draftOf,
  hexOf,
  hsbFromHex,
  hueSaturationAt,
  nearestHandle,
  noColor,
  pointOf,
  recolor,
  remove,
  sameTheme,
  startPage,
  themeOf,
  type Hsb,
} from './theme-editor'

const draft = (colors: string[]) =>
  draftOf(project(WEB, 'WEB', 'Website', 'open', 'a'), { colors, mode: 'auto', intensity: 50, grain: 0 })
const hsb = (hex: string) => hsbFromHex(hex)!

describe('the theme editor', () => {
  it('reads and writes a color as #RRGGBB through hue, saturation and brightness', () => {
    for (const hex of ['#E5484D', '#0090FF', '#FFFFFF', '#000000', '#46A758', '#9C9C9C'])
      expect(hexOf(hsb(hex))).toBe(hex)
    expect(hsb('#FF0000')).toEqual({ hue: 0, saturation: 1, brightness: 1 })
    expect(hsb('#0000FF').hue).toBeCloseTo(2 / 3, 9)
    expect(hsb('#FF00FF').hue).toBeCloseTo(5 / 6, 9)
    expect(hexOf({ hue: 1.25, saturation: 2, brightness: 1 }), 'kept to a turn and to full').toBe('#80FF00')
    expect(hsbFromHex('#12345')).toBeNull()
    expect(hsbFromHex('red')).toBeNull()
  })

  it("starts from the theme's colors or the project's color, and saves colors only once one moved", () => {
    const d = draft(['#E5484D', '#0090FF'])
    expect(d.handles).toHaveLength(2)
    expect(themeOf(d).colors).toEqual(['#E5484D', '#0090FF'])
    // No theme colors: one handle in the project's color, and the theme keeps no colors until a
    // handle moves (the glyph keeps following the project's color).
    const plain = draft([])
    expect(plain.handles).toHaveLength(1)
    expect(hexOf(plain.handles[0]!), 'indigo').toBe('#5F3DC4')
    expect(themeOf(plain).colors).toEqual([])
    expect(themeOf({ ...plain, mode: 'dark' }).colors, 'the mode isn’t a color').toEqual([])
    expect(themeOf(add(plain)).colors).toHaveLength(2)
    expect(sameTheme(themeOf(plain), { colors: [], mode: 'auto', intensity: 50, grain: 0 })).toBe(true)
    expect(sameTheme(themeOf(plain), { colors: [], mode: 'auto', intensity: 50, grain: 1 })).toBe(false)
    expect(sameTheme(themeOf(d), { colors: ['#E5484D'], mode: 'auto', intensity: 50, grain: 0 })).toBe(false)
  })

  it('recolors every handle from a swatch, keeping their spacing; the empty ring turns the tint off', () => {
    let d = draft(['#FF0000', '#00FF00'])
    const spacing = d.handles[1]!.hue - d.handles[0]!.hue
    const swatch = hsb('#0090FF')
    d = recolor(d, swatch)
    expect(hexOf(d.handles[0]!)).toBe('#0090FF')
    expect((((d.handles[1]!.hue - d.handles[0]!.hue) % 1) + 1) % 1).toBeCloseTo((spacing + 1) % 1, 9)
    // Gray makes every handle that gray.
    d = recolor(d, hsb('#9C9C9C'))
    expect(d.handles.map(hexOf)).toEqual(['#9C9C9C', '#9C9C9C'])
    d = noColor(d)
    expect(themeOf(d).intensity).toBe(0)
    d = recolor(d, swatch)
    expect(themeOf(d).intensity, 'a swatch turns the tint back on').toBe(50)
    expect(recolor({ ...d, intensity: 80 }, swatch).intensity).toBe(80)
  })

  it('adds a matching color with plus, up to three, and removes the selected one with minus', () => {
    let d = draft(['#FF0000'])
    d = add(d)
    expect(d.handles).toHaveLength(2)
    expect(d.selected).toBe(1)
    expect(d.handles[1]!.hue).toBeCloseTo(0.18, 9)
    d = add(add(d))
    expect(d.handles, 'at most three').toHaveLength(3)
    d = remove({ ...d, selected: 0 })
    expect(d.handles).toHaveLength(2)
    expect(d.handles[0]!.hue, 'the selected one went').toBeCloseTo(0.18, 9)
    d = remove(remove(d))
    expect(d.handles, 'the last stays').toHaveLength(1)
  })

  it('turns the whole set with the big handle, and moves a small one alone', () => {
    let d = draft(['#FF0000', '#00FF00'])
    const second = d.handles[1]!
    d = drag(d, 0, 0.25, 0.5)
    expect(d.handles[0]).toEqual({ hue: 0.25, saturation: 0.5, brightness: 1 })
    expect(d.handles[1]!.hue).toBeCloseTo((second.hue + 0.25) % 1, 9)
    expect(d.handles[1]!.saturation).toBeCloseTo(0.5, 9)
    const first = d.handles[0]
    d = drag(d, 1, 0.9, 0.2)
    expect(d.handles[0]).toEqual(first)
    expect(d.handles[1]).toEqual({ hue: 0.9, saturation: 0.2, brightness: 1 })
    expect(drag(d, 5, 0, 0), 'no such handle').toBe(d)
  })

  it('maps angle to hue and distance to saturation in the field', () => {
    const [center, radius] = [[100, 100] as const, 80]
    expect(hueSaturationAt([180, 100], center, radius), 'right: red, full').toEqual([0, 1])
    const [hue, sat] = hueSaturationAt([100, 60], center, radius)
    expect([hue, sat], 'up: a quarter turn, half way').toEqual([0.25, 0.5])
    expect(hueSaturationAt([400, 100], center, radius)[1], 'past the edge is full').toBe(1)
    const h: Hsb = { hue: 0.25, saturation: 0.5, brightness: 1 }
    const p = pointOf(h, center, radius)
    expect(p[0]).toBeCloseTo(100, 9)
    expect(p[1]).toBeCloseTo(60, 9)
    expect(nearestHandle([h], [105, 62], center, radius)).toBe(0)
    expect(nearestHandle([h], [150, 150], center, radius)).toBeNull()
    const near: Hsb = { hue: 0.25, saturation: 0.55, brightness: 1 }
    expect(nearestHandle([h, near], [100, 57], center, radius), 'the nearest of two').toBe(1)
  })

  it('runs the dial from 150 degrees left of straight up to 150 right', () => {
    expect(dialValue(0, 1)).toBeCloseTo(0.5, 9)
    expect(dialValue(-0.0001, -1), 'past the left end is none').toBeCloseTo(0, 9)
    expect(dialValue(-1, 0)).toBeCloseTo(0.5 - 90 / 300, 9)
    expect(dialValue(1, 0)).toBeCloseTo(0.5 + 90 / 300, 9)
  })

  it('opens on the swatch page that has the first color', () => {
    expect(startPage(draft(['#F4C2C2']))).toBe(1)
    expect(startPage(draft(['#9C9C9C']))).toBe(2)
    expect(startPage(draft(['#123456']))).toBe(0)
  })
})
