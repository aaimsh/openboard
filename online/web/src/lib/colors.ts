// The colors the server stores by name (people, projects, labels), as M2's app drew them. A theme
// color is stored as `#RRGGBB` and kept as it is; anything else is gray.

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
