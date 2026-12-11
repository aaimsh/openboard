import { describe, expect, it } from 'vitest'
import { mix } from './colors'
import { SYMBOL_DRAWINGS } from './drawings'
import {
  glyph,
  glyphColors,
  grainOpacity,
  ground,
  headerTint,
  OVER_THEME,
  pageTint,
  sidebarDark,
  stops,
  strength,
  themeColors,
  tintBackground,
  tintedGreys,
  tintOf,
  withAlpha,
  type Tint,
} from './look'
import { project, WEB } from './state/fixtures'
import type { Theme } from './types/Theme'
import type { ThemeMode } from './types/ThemeMode'

const theme = (colors: string[], mode: ThemeMode = 'auto', intensity = 50, grain = 0): Theme => ({
  colors,
  mode,
  intensity,
  grain,
})

describe("a project's look", () => {
  it('has three stops, and falls back to the project color', () => {
    expect(themeColors('teal', theme([]))).toEqual(['#0c8599'])
    expect(stops(themeColors('red', theme(['#E86FA8'])))).toEqual(['#E86FA8', '#E86FA8', '#E86FA8'])
    const two = stops(themeColors('indigo', theme(['#000000', '#FFFFFF'])))
    expect(two).toEqual(['#000000', '#808080', '#FFFFFF'])
    expect(stops(['#111111', '#222222', '#333333'])).toEqual(['#111111', '#222222', '#333333'])
    expect(themeColors('blue', theme(['teal', '#12345'])), 'only #RRGGBB counts').toEqual(['#1c7ed6'])
    expect(stops([])).toEqual(['#868e96', '#868e96', '#868e96'])
  })

  it("draws the glyph from the theme's first color to its second, and the header's tint from its first", () => {
    const p = { ...project(WEB, 'WEB', 'Website', 'open', 'a'), color: 'teal' }
    expect(glyphColors(p)).toEqual(['#0c8599', '#0c8599'])
    expect(glyphColors({ ...p, theme: theme(['#6E5BF0', '#C45BD8', '#000000']) })).toEqual(['#6E5BF0', '#C45BD8'])
    // While the theme editor is open, the theme it shows.
    expect(glyphColors(p, theme(['#E86FA8']))).toEqual(['#E86FA8', '#E86FA8'])
    expect(headerTint(p)).toBe('linear-gradient(90deg,#0c859918,transparent 60%)')
    expect(headerTint(p, theme(['#3D8BF2', '#5FD3C6']))).toBe('linear-gradient(90deg,#3D8BF218,transparent 60%)')
  })

  it("tints the sidebar and the window by the Mac app's formula", () => {
    const t = tintOf({ ...project(WEB, 'WEB', 'Website', 'open', 'a'), theme: theme(['#3D8BF2'], 'auto', 50, 40) })
    expect([t.intensity, t.grain]).toEqual([0.5, 0.4])
    // Sidebar: 0.25 + 0.55 × intensity, less in dark; the ground at 0.92 × intensity.
    expect(strength(t, false, false)).toBeCloseTo(0.525, 9)
    expect(strength(t, false, true)).toBeCloseTo(0.42, 9)
    expect(ground(t, false)).toEqual(['#f6f6f6', 0.46])
    expect(ground(t, true)[0]).toBe('#212121')
    // Window: 0.22 × intensity × 0.7, or 0.55 in dark.
    expect(strength(t, true, false)).toBeCloseTo(0.077, 9)
    expect(strength(t, true, true)).toBeCloseTo(0.0605, 9)
    // Grain: 0.14 (light) or 0.08 (dark), half behind the page.
    expect(grainOpacity(t, false, false)).toBeCloseTo(0.056, 9)
    expect(grainOpacity(t, true, true)).toBeCloseTo(0.016, 9)
    // A light or dark theme draws the sidebar light or dark whatever the app is.
    expect(sidebarDark({ ...t, mode: 'light' }, true)).toBe(false)
    expect(sidebarDark({ ...t, mode: 'dark' }, false)).toBe(true)
    expect([sidebarDark(t, true), sidebarDark(t, false)], 'Auto follows the app').toEqual([true, false])
    expect(ground({ ...t, mode: 'dark' }, false)[0]).toBe('#212121')
    // Out of range, as an older file might hold: kept within 0 to 100.
    expect(tintOf({ ...project(WEB, 'WEB', 'W', 'open', 'a'), theme: theme([], 'auto', 140, -5) })).toMatchObject({
      intensity: 1,
      grain: 0,
    })
  })

  it('writes the layers as CSS: the colors top to bottom, over the ground on the sidebar', () => {
    const t: Tint = { stops: ['#3D8BF2', '#3D8BF2', '#5FD3C6'], mode: 'auto', intensity: 0.5, grain: 0 }
    expect(withAlpha('#3D8BF2', 0.525)).toBe('rgb(61 139 242 / 0.525)')
    expect(tintBackground(t, true, false)).toBe(
      'linear-gradient(rgb(61 139 242 / 0.077),rgb(61 139 242 / 0.077),rgb(95 211 198 / 0.077))',
    )
    expect(tintBackground(t, false, true)).toBe(
      'linear-gradient(rgb(61 139 242 / 0.42),rgb(61 139 242 / 0.42),rgb(95 211 198 / 0.42)),' +
        'linear-gradient(rgb(33 33 33 / 0.46),rgb(33 33 33 / 0.46))',
    )
  })

  it('tints the sidebar, and behind the page too, as Settings say', () => {
    const t: Tint = { stops: ['#3D8BF2', '#3D8BF2', '#5FD3C6'], mode: 'auto', intensity: 0.5, grain: 0.4 }
    const both = pageTint(t, 'window', false)
    expect(both).toEqual({
      side: { dark: false, background: tintBackground(t, false, false), grain: grainOpacity(t, false, false) },
      wash: { background: tintBackground(t, true, false), grain: grainOpacity(t, true, false) },
    })
    expect(pageTint(t, 'sidebar', false)).toEqual({ side: both.side, wash: null })
    expect(pageTint(t, 'off', false)).toEqual({ side: null, wash: null })
    expect(pageTint(null, 'window', true), 'no project on screen').toEqual({ side: null, wash: null })
    // A dark theme draws the sidebar dark in a light app; behind the page, the app's own.
    const dark = { ...t, mode: 'dark' as const }
    expect(pageTint(dark, 'window', false)).toEqual({
      side: { dark: true, background: tintBackground(dark, false, true), grain: grainOpacity(dark, false, true) },
      wash: { background: tintBackground(dark, true, false), grain: grainOpacity(dark, true, false) },
    })
    expect(pageTint(t, 'window', true).side!.dark, 'Auto follows the app').toBe(true)
    // No intensity: nothing shows behind the page, its grain neither; the sidebar keeps its tint.
    expect(pageTint({ ...t, intensity: 0 }, 'window', false).wash!.grain).toBe(0)
    expect(pageTint({ ...t, intensity: 0 }, 'window', false).side!.grain).toBeCloseTo(0.056, 9)
  })

  it("keeps the sidebar's grey text readable on every color of the demo's themes, light and dark", () => {
    // The demo's five themes (samples/sample-data.json), with the app light and dark; the
    // prototype's sidebar and text colors under them.
    const demo: [string[], ThemeMode, number, string][] = [
      [['#6E5BF0', '#C45BD8'], 'auto', 60, 'indigo'],
      [['#3D8BF2', '#5FD3C6'], 'auto', 50, 'teal'],
      [['#F2A65A', '#F2D16B', '#E8736B'], 'light', 45, 'orange'],
      [['#E86FA8'], 'auto', 55, 'red'],
      [[], 'dark', 30, 'gray'],
    ]
    for (const [colors, mode, intensity, color] of demo) {
      const t = tintOf({ ...project(WEB, 'WEB', 'W', 'open', 'a'), color, theme: theme(colors, mode, intensity) })
      for (const appDark of [false, true]) {
        const dark = sidebarDark(t, appDark)
        const [side, ink] = dark ? ['#232327', '#ececf1'] : ['#f3f3f5', '#18181b']
        const [base, baseOpacity] = ground(t, dark)
        const under = mix(side, base, baseOpacity)
        for (const stop of t.stops) {
          const back = mix(under, stop, strength(t, false, dark))
          const note = mix(back, ink, OVER_THEME.mute)
          const count = mix(back, ink, OVER_THEME.faint)
          expect(contrast(note, back), `notes on ${colors.join()} (dark ${dark})`).toBeGreaterThanOrEqual(3)
          expect(contrast(count, back), `counts on ${colors.join()} (dark ${dark})`).toBeGreaterThanOrEqual(2)
        }
      }
    }
    expect(tintedGreys()).toEqual({
      '--mute': 'color-mix(in srgb,var(--ink) 66%,transparent)',
      '--faint': 'color-mix(in srgb,var(--ink) 42%,transparent)',
      '--line': 'color-mix(in srgb,var(--ink) 10%,transparent)',
      '--hover': 'color-mix(in srgb,var(--ink) 7%,transparent)',
    })
  })

  it("shows an icon as a dot, an emoji, a drawing or the key's first letter", () => {
    expect(glyph('', 'WEB', SYMBOL_DRAWINGS)).toEqual({ kind: 'dot' })
    expect(glyph('  ', 'WEB', null)).toEqual({ kind: 'dot' })
    expect(glyph('🚀', 'WEB', null)).toEqual({ kind: 'emoji', text: '🚀' })
    expect(glyph('hammer.fill', 'WEB', SYMBOL_DRAWINGS)).toEqual({ kind: 'drawing', path: SYMBOL_DRAWINGS.hammer })
    expect(glyph('hammer', 'WEB', SYMBOL_DRAWINGS)).toEqual({ kind: 'drawing', path: SYMBOL_DRAWINGS.hammer })
    expect(glyph('airplane.circle', 'web', SYMBOL_DRAWINGS), 'no drawing: the key’s letter').toEqual({
      kind: 'letter',
      text: 'W',
    })
    expect(glyph('hammer', 'WEB', null), 'the drawings still loading').toEqual({ kind: 'waiting' })
    // The names the Mac app used before its filled ones, as the sample file has them.
    for (const [name, drawn] of [
      ['hammer', 'hammer'],
      ['globe', 'globe'],
      ['house', 'house'],
      ['graduationcap', 'graduationcap'],
      ['doc.text', 'doc.text'],
      ['folder', 'folder'],
    ]) {
      expect(glyph(name!, 'WEB', SYMBOL_DRAWINGS), name).toEqual({ kind: 'drawing', path: SYMBOL_DRAWINGS[drawn!] })
    }
  })
})

/** WCAG's contrast ratio of two opaque colors. */
function contrast(a: string, b: string): number {
  const lum = (c: string) => {
    const ch = (at: number) => {
      const v = parseInt(c.slice(at, at + 2), 16) / 255
      return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4
    }
    return 0.2126 * ch(1) + 0.7152 * ch(3) + 0.0722 * ch(5)
  }
  const [x, y] = [lum(a), lum(b)]
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05)
}
