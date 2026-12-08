// The colors the server stores by name (people, projects, labels), as M2's app drew them. A theme
// color is stored as `#RRGGBB` and kept as it is; anything else is gray.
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
