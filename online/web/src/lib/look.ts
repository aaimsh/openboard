// A project's look, as M6 made it (`look.rs`, `icons.rs`): its colors on its glyph and its header,
// its theme over the sidebar and the window (the Mac app's `ThemeBackground`: a light or dark
// ground, the colors from top to bottom, and grain), and how its icon shows.
import { mix, named } from './colors'
import type { ProjectThemes } from './settings'
import { isEmoji } from './state/rules'
import type { ProjectRecord } from './types/ProjectRecord'
import type { Theme } from './types/Theme'
import type { ThemeMode } from './types/ThemeMode'

/** The theme's colors (`#RRGGBB`), or the project's color when it has none. */
export function themeColors(color: string, theme: Theme): string[] {
  const parsed = theme.colors.filter((c) => /^#[0-9a-fA-F]{6}$/.test(c))
  return parsed.length === 0 ? [named(color)] : parsed
}

/** Three stops, so any theme blends the same way: one color three times, two with their mix
 * between, three as they are. */
export function stops(colors: readonly string[]): [string, string, string] {
  const [a, b, c] = colors
  if (a === undefined) return [named('gray'), named('gray'), named('gray')]
  if (b === undefined) return [a, a, a]
  return c === undefined ? [a, mix(a, b, 0.5), b] : [a, b, c]
}

/** A project's glyph goes from its theme's first color to its second (the prototype's `pglyph`). */
export function glyphColors(project: ProjectRecord, theme: Theme = project.theme): [string, string] {
  const [from, to] = themeColors(project.color, theme)
  return [from!, to ?? from!]
}

/** The project header's tint: its first color, faint (24 of 255), fading out by 60 % of the width. */
export function headerTint(project: ProjectRecord, theme: Theme = project.theme): string {
  return `linear-gradient(90deg,${themeColors(project.color, theme)[0]}18,transparent 60%)`
}

/** A project's theme as the page draws it. */
export interface Tint {
  stops: [string, string, string]
  mode: ThemeMode
  /** 0 to 1. */
  intensity: number
  /** 0 to 1. */
  grain: number
}

const unit = (n: number) => Math.min(100, Math.max(0, n)) / 100

export function tintOf(project: ProjectRecord, theme: Theme = project.theme): Tint {
  return {
    stops: stops(themeColors(project.color, theme)),
    mode: theme.mode,
    intensity: unit(theme.intensity),
    grain: unit(theme.grain),
  }
}

/** Whether the sidebar draws dark: a light or dark theme says so; Auto follows the app. */
export function sidebarDark(t: Tint, appDark: boolean): boolean {
  return t.mode === 'auto' ? appDark : t.mode === 'dark'
}

/** How strongly the colors show: on the sidebar, from a light tint at no intensity to almost
 * solid; behind the page (`wash`), much fainter. */
export function strength(t: Tint, wash: boolean, dark: boolean): number {
  return wash ? t.intensity * (dark ? 0.55 : 0.7) * 0.22 : (0.25 + 0.55 * t.intensity) * (dark ? 0.8 : 1)
}

/** The light or dark ground under the sidebar's colors (white at 96.5 % or 13 %), and how opaque
 * it is. */
export function ground(t: Tint, dark: boolean): [string, number] {
  return [(t.mode === 'auto' ? dark : t.mode === 'dark') ? '#212121' : '#f6f6f6', 0.92 * t.intensity]
}

export function grainOpacity(t: Tint, wash: boolean, dark: boolean): number {
  return t.grain * (dark ? 0.08 : 0.14) * (wash ? 0.5 : 1)
}

/** `#rrggbb` at `alpha`, as CSS writes it. */
export function withAlpha(color: string, alpha: number): string {
  const channel = (at: number) => parseInt(color.slice(at, at + 2), 16)
  return `rgb(${channel(1)} ${channel(3)} ${channel(5)} / ${Math.round(alpha * 1000) / 1000})`
}

/** The layers behind the sidebar (`wash` false) or the page (`wash` true), as a CSS background,
 * over the element's own: the colors top to bottom, and the sidebar's ground. Grain is drawn
 * apart, since a background layer has no opacity of its own. */
export function tintBackground(t: Tint, wash: boolean, dark: boolean): string {
  const s = strength(t, wash, dark)
  const colors = `linear-gradient(${t.stops.map((c) => withAlpha(c, s)).join(',')})`
  if (wash) return colors
  const [base, opacity] = ground(t, dark)
  return `${colors},linear-gradient(${withAlpha(base, opacity)},${withAlpha(base, opacity)})`
}

/** What the theme of the project on screen does to the page, as Settings' "Project themes" say: the
 * sidebar light or dark, its layers and grain; and with "Sidebar and window", the layers and grain
 * behind the page (in the app's own light or dark). Grain shows only where the colors do. */
export interface PageTint {
  side: { dark: boolean; background: string; grain: number } | null
  wash: { background: string; grain: number } | null
}

export function pageTint(t: Tint | null, themes: ProjectThemes, appDark: boolean): PageTint {
  if (t === null || themes === 'off') return { side: null, wash: null }
  const dark = sidebarDark(t, appDark)
  const side = { dark, background: tintBackground(t, false, dark), grain: grainOpacity(t, false, dark) }
  if (themes === 'sidebar') return { side, wash: null }
  const grain = strength(t, true, appDark) > 0 ? grainOpacity(t, true, appDark) : 0
  return { side, wash: { background: tintBackground(t, true, appDark), grain } }
}

/** Grey text, lines and hover over a project's theme (the sidebar): the text color, partly
 * transparent (as the Mac app's secondary and tertiary styles), which shows on any color. */
export const OVER_THEME = { mute: 0.66, faint: 0.42, line: 0.1, hover: 0.07 } as const

/** The CSS variables that give the sidebar those greys. */
export function tintedGreys(): Record<string, string> {
  return Object.fromEntries(
    Object.entries(OVER_THEME).map(([name, a]) => [
      `--${name}`,
      `color-mix(in srgb,var(--ink) ${Math.round(a * 100)}%,transparent)`,
    ]),
  )
}

/** How a project's icon shows: a dot (no icon, like the Mac app's projects without one), an emoji,
 * a drawing, or (a symbol name with no drawing here) the key's first letter. Until the drawings
 * have loaded, a symbol shows nothing. */
export type Glyph =
  | { kind: 'dot' }
  | { kind: 'emoji'; text: string }
  | { kind: 'drawing'; path: string }
  | { kind: 'letter'; text: string }
  | { kind: 'waiting' }

/** A symbol's drawing, with or without `.fill`. */
export function drawingOf(symbol: string, drawings: Readonly<Record<string, string>>): string | undefined {
  const base = symbol.endsWith('.fill') ? symbol.slice(0, -'.fill'.length) : symbol
  return Object.hasOwn(drawings, base) ? drawings[base] : undefined
}

export function glyph(icon: string, key: string, drawings: Readonly<Record<string, string>> | null): Glyph {
  const trimmed = icon.trim()
  if (trimmed === '') return { kind: 'dot' }
  if (isEmoji(trimmed)) return { kind: 'emoji', text: trimmed }
  if (drawings === null) return { kind: 'waiting' }
  const path = drawingOf(trimmed, drawings)
  return path === undefined ? { kind: 'letter', text: [...key][0]?.toUpperCase() ?? '' } : { kind: 'drawing', path }
}
