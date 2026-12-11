// The colors the server stores by name (people, projects, labels), as M2's app drew them. A theme
// color is stored as `#RRGGBB` and kept as it is; anything else is gray.
import type { Accent } from './settings'
import type { Priority } from './types/Priority'
import type { ProjectRecord } from './types/ProjectRecord'
import type { TaskKind } from './types/TaskKind'

const NAMED: Record<string, string> = {
  indigo: '#5f3dc4',
  blue: '#1c7ed6',
  teal: '#0c8599',
  green: '#2f9e44',
  yellow: '#f59f00',
  orange: '#e8590c',
  red: '#e03131',
  pink: '#d6336c',
  purple: '#9c36b5',
}

const GRAY = '#868e96'

export function named(color: string): string {
  if (Object.hasOwn(NAMED, color)) return NAMED[color]!
  return /^#[0-9a-fA-F]{6}$/.test(color) ? color : GRAY
}

/** A project's glyph goes from its theme's first color to its second (the prototype's `pglyph`);
 * without a theme it is the project's own color. */
export function glyphColors(project: ProjectRecord): [string, string] {
  const [first, second] = project.theme.colors
  const from = named(first ?? project.color)
  return [from, second === undefined ? from : named(second)]
}

/** A work item's type, as its mark shows it (the prototype's KIND). */
export const KIND_COLORS: Readonly<Record<TaskKind, string>> = {
  task: '#1c7ed6',
  feature: '#5f3dc4',
  improvement: '#2f9e44',
  bug: '#e03131',
}

/** A priority's mark on a card and its color (the prototype's PRI); cards show none for none. */
export const PRIORITY_MARKS: Readonly<Record<Priority, readonly [string, string]>> = {
  urgent: ['!!', '#e03131'],
  high: ['▮▮▮', '#e8590c'],
  medium: ['▮▮', '#f08c00'],
  low: ['▮', '#1c7ed6'],
  none: ['–', '#adb5bd'],
}

/** `a` moved toward `b` by `t` (0 is `a`, 1 is `b`), channel by channel; both `#rrggbb`. */
export function mix(a: string, b: string, t: number): string {
  const channel = (at: number) => {
    const [x, y] = [parseInt(a.slice(at, at + 2), 16), parseInt(b.slice(at, at + 2), 16)]
    return Math.min(255, Math.round(x + (y - x) * t))
      .toString(16)
      .padStart(2, '0')
  }
  return `#${channel(1)}${channel(3)}${channel(5)}`
}

/** An accent's colors: its own, for buttons and focus rings, the same in light and dark; its text
 * (links), light then dark; a selected row's background, light then dark. */
export interface AccentLook {
  color: string
  ink: readonly [string, string]
  selected: readonly [string, string]
}

const ACCENT_COLORS: Readonly<Record<Accent, string>> = {
  indigo: '#5b54e8',
  blue: '#1c7ed6',
  purple: '#9c36b5',
  pink: '#d6336c',
  red: '#e03131',
  orange: '#e8590c',
  green: '#2f9e44',
  teal: '#0c8599',
  graphite: '#868e96',
}

/** Indigo is the prototype's, with its own text and selection colors; the others are made from
 * their color as M6 made them. */
export function accentLook(accent: Accent): AccentLook {
  const color = ACCENT_COLORS[accent]
  if (accent === 'indigo') return { color, ink: ['#4a43d4', '#a5a1ff'], selected: ['#e2e1fb', '#35345a'] }
  return {
    color,
    ink: [mix(color, '#000000', 0.15), mix(color, '#ffffff', 0.45)],
    selected: [mix(color, '#ffffff', 0.82), mix(color, '#1c1c1f', 0.63)],
  }
}
