// The theme editor's rules, the Mac app's (Arc's) as M6 ported them (`theme_editor.rs`): a panel
// beside the sidebar over a page that isn't dimmed, so every change shows on the sidebar and the
// page at once; closing it saves.
//
// - Top: an Auto, Light or Dark sidebar. The editor turns light or dark with it.
// - Field: up to three color handles. The angle around the center picks the hue, the distance
//   from it the saturation. The big handle turns the whole set, so the colors stay in harmony; the
//   small ones move alone. Plus adds a matching color, minus removes the selected one.
// - Swatches: vivid, pastel and neutral pages. A swatch recolors every handle and keeps their
//   spacing. The empty ring turns the tint off.
// - The wave slider: how strongly the theme tints. The dial: grain.
import { named } from './colors'
import type { ProjectRecord } from './types/ProjectRecord'
import type { Theme } from './types/Theme'
import type { ThemeMode } from './types/ThemeMode'

/** A color as hue, saturation and brightness, each 0 to 1, kept as `#RRGGBB`. */
export interface Hsb {
  hue: number
  saturation: number
  brightness: number
}

const turn = (x: number) => ((x % 1) + 1) % 1
const clamp = (x: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, x))

export function hsbFromHex(hex: string): Hsb | null {
  const digits = hex.startsWith('#') ? hex.slice(1) : hex
  if (!/^[0-9a-fA-F]{6}$/.test(digits)) return null
  const byte = (at: number) => parseInt(digits.slice(at, at + 2), 16) / 255
  const [r, g, b] = [byte(0), byte(2), byte(4)]
  const max = Math.max(r, g, b)
  const delta = max - Math.min(r, g, b)
  let hue = 0
  if (delta !== 0) {
    if (max === r) hue = ((((g - b) / delta) % 6) + 6) % 6
    else if (max === g) hue = (b - r) / delta + 2
    else hue = (r - g) / delta + 4
  }
  return { hue: hue / 6, saturation: max === 0 ? 0 : delta / max, brightness: max }
}

/** The color as `#RRGGBB`. */
export function hexOf(h: Hsb): string {
  const sector = turn(h.hue) * 6
  const [s, v] = [clamp(h.saturation, 0, 1), clamp(h.brightness, 0, 1)]
  const c = v * s
  const x = c * (1 - Math.abs((sector % 2) - 1))
  const rgb = [
    [c, x, 0],
    [x, c, 0],
    [0, c, x],
    [0, x, c],
    [x, 0, c],
    [c, 0, x],
  ][Math.min(5, Math.floor(sector))]!
  const byte = (n: number) =>
    Math.round(clamp(n + v - c, 0, 1) * 255)
      .toString(16)
      .toUpperCase()
      .padStart(2, '0')
  return `#${rgb.map(byte).join('')}`
}

/** The swatch pages: vivid, pastel and neutral, the Mac app's. */
export const SWATCHES: readonly (readonly string[])[] = [
  ['#E5484D', '#F76B15', '#FFC53D', '#46A758', '#12A594', '#0090FF', '#3E63DD', '#8E4EC6', '#D6409F'],
  ['#F4C2C2', '#F8D5B5', '#F6E7A8', '#C8E6C0', '#B8E3DC', '#BBD8F2', '#C9C8F2', '#DCC6EE', '#F1C4DD'],
  ['#FFFFFF', '#E4E4E4', '#C4C4C4', '#9C9C9C', '#747474', '#4E4E4E', '#2C2C2C', '#000000'],
]
export const PAGE_NAMES = ['Vivid', 'Pastel', 'Neutral'] as const
/** The page that starts with the empty ring. */
export const NEUTRAL = 2

/** What the editor holds while it is open: the handles, and the rest of the theme. */
export interface ThemeDraft {
  handles: Hsb[]
  selected: number
  mode: ThemeMode
  intensity: number
  grain: number
  /** The theme's colors as stored; replaced by the handles once one moves. */
  colors: string[]
  touched: boolean
}

/** The project's theme, its handles from its colors (the project's color when it has none). */
export function draftOf(project: ProjectRecord, theme: Theme): ThemeDraft {
  const handles = theme.colors.map(hsbFromHex).filter((h): h is Hsb => h !== null)
  if (handles.length === 0) handles.push(hsbFromHex(named(project.color))!)
  return {
    handles,
    selected: 0,
    mode: theme.mode,
    intensity: clamp(theme.intensity, 0, 100),
    grain: clamp(theme.grain, 0, 100),
    colors: [...theme.colors],
    touched: false,
  }
}

/** The theme to show and save: the handles' colors once they changed, else the stored ones. */
export function themeOf(d: ThemeDraft): Theme {
  return {
    colors: d.touched ? d.handles.map(hexOf) : [...d.colors],
    mode: d.mode,
    intensity: d.intensity,
    grain: d.grain,
  }
}

export function sameTheme(a: Theme, b: Theme): boolean {
  return (
    a.mode === b.mode &&
    a.intensity === b.intensity &&
    a.grain === b.grain &&
    a.colors.length === b.colors.length &&
    a.colors.every((c, i) => c === b.colors[i])
  )
}

function moved(d: ThemeDraft, handles: Hsb[], selected = d.selected): ThemeDraft {
  return { ...d, handles, selected, touched: true }
}

/** Moves the first handle to `swatch` and turns the others with it, keeping their spacing. A gray
 * swatch makes every handle that gray. Turns the tint back on when it was off. */
export function recolor(d: ThemeDraft, swatch: Hsb): ThemeDraft {
  const first = d.handles[0]
  if (first === undefined) return d
  const handles = d.handles.map((h) =>
    swatch.saturation < 0.05
      ? { hue: h.hue, saturation: 0, brightness: swatch.brightness }
      : {
          hue: turn(swatch.hue + h.hue - first.hue + 1),
          saturation: clamp(swatch.saturation + h.saturation - first.saturation, 0.15, 1),
          brightness: swatch.brightness,
        },
  )
  handles[0] = swatch
  return { ...moved(d, handles), intensity: d.intensity === 0 ? 50 : d.intensity }
}

/** The empty ring: no tint. */
export function noColor(d: ThemeDraft): ThemeDraft {
  return { ...d, intensity: 0 }
}

/** A matching color after the last (at most three), selected. */
export function add(d: ThemeDraft): ThemeDraft {
  const last = d.handles.at(-1)
  if (last === undefined || d.handles.length >= 3) return d
  const next = { hue: turn(last.hue + 0.18), saturation: Math.max(last.saturation, 0.35), brightness: last.brightness }
  return moved(d, [...d.handles, next], d.handles.length)
}

/** Removes the selected color; the last one stays. */
export function remove(d: ThemeDraft): ThemeDraft {
  if (d.handles.length <= 1) return d
  const at = Math.min(d.selected, d.handles.length - 1)
  const handles = d.handles.filter((_, i) => i !== at)
  return moved(d, handles, Math.min(d.selected, handles.length - 1))
}

/** Handle `index` dragged to `hue` and `saturation`: the first turns the whole set by the same
 * hue and saturation, the others move alone. */
export function drag(d: ThemeDraft, index: number, hue: number, saturation: number): ThemeDraft {
  const old = d.handles[index]
  if (old === undefined) return d
  if (index !== 0) {
    const handles = d.handles.map((h, i) => (i === index ? { ...h, hue, saturation } : h))
    return moved(d, handles)
  }
  const [by, reach] = [hue - old.hue, saturation - old.saturation]
  return moved(
    d,
    d.handles.map((h, i) =>
      i === 0
        ? { hue, saturation, brightness: h.brightness }
        : { hue: turn(h.hue + by + 1), saturation: clamp(h.saturation + reach, 0, 1), brightness: h.brightness },
    ),
  )
}

/** The swatch page the first color is on, else the first. */
export function startPage(d: ThemeDraft): number {
  const first = d.handles[0] === undefined ? '' : hexOf(d.handles[0])
  const page = SWATCHES.findIndex((swatches) => swatches.includes(first))
  return Math.max(0, page)
}

export type Point = readonly [number, number]

/** The field's hue and saturation at `p`: the angle around `center` (counterclockwise from the
 * right) and the distance from it, a full color at `radius`. */
export function hueSaturationAt(p: Point, center: Point, radius: number): [number, number] {
  const [dx, dy] = [p[0] - center[0], center[1] - p[1]]
  return [turn(Math.atan2(dy, dx) / (2 * Math.PI)), Math.min(1, Math.hypot(dx, dy) / radius)]
}

/** Where a handle of `hue` and `saturation` sits in the field. */
export function pointOf(h: Hsb, center: Point, radius: number): [number, number] {
  const [angle, distance] = [h.hue * 2 * Math.PI, h.saturation * radius]
  return [center[0] + Math.cos(angle) * distance, center[1] - Math.sin(angle) * distance]
}

/** The handle under `p` (within 28 pixels), the nearest when several are. */
export function nearestHandle(handles: readonly Hsb[], p: Point, center: Point, radius: number): number | null {
  let [best, nearest]: [number | null, number] = [null, 28]
  for (const [i, h] of handles.entries()) {
    const spot = pointOf(h, center, radius)
    const distance = Math.hypot(spot[0] - p[0], spot[1] - p[1])
    if (distance < nearest) [best, nearest] = [i, distance]
  }
  return best
}

/** How far the dial turns each way from straight up, in degrees. */
export const SWEEP = 150

/** The dial's value for a point `dx` right of and `dy` above its center: straight up is the
 * middle, 150 degrees either way the ends. */
export function dialValue(dx: number, dy: number): number {
  const degrees = (Math.atan2(dx, dy) * 180) / Math.PI
  return (clamp(degrees, -SWEEP, SWEEP) / SWEEP + 1) / 2
}
