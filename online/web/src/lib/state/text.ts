// Text as the Rust rules see it, so the web app answers as the server does. Rust's whitespace
// (`char::is_whitespace`, the Unicode White_Space property) differs from JavaScript's `\s` in
// U+0085 (a space to Rust) and U+FEFF (not one); and Rust orders strings by code point, where
// JavaScript compares UTF-16 units.

const SPACE = String.raw`[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]`
const EDGES = new RegExp(`^${SPACE}+|${SPACE}+$`, 'g')
const START = new RegExp(`^${SPACE}+`)
const END = new RegExp(`${SPACE}+$`)
const SPACES = new RegExp(`${SPACE}+`)
const ONE_SPACE = new RegExp(`^${SPACE}$`)

/** `str::trim`. */
export function trim(text: string): string {
  return text.replace(EDGES, '')
}

/** `str::trim_start`. */
export function trimStart(text: string): string {
  return text.replace(START, '')
}

/** `str::trim_end`. */
export function trimEnd(text: string): string {
  return text.replace(END, '')
}

/** `char::is_whitespace`, for one character. */
export function isSpace(char: string): boolean {
  return ONE_SPACE.test(char)
}

/** `str::split_whitespace`. */
export function words(text: string): string[] {
  return text.split(SPACES).filter((word) => word !== '')
}

/** Rust's order of strings: by code point (the order of their UTF-8 bytes). */
export function compareText(a: string, b: string): number {
  if (a === b) return 0
  const n = Math.min(a.length, b.length)
  for (let i = 0; i < n; i++) {
    let x = a.charCodeAt(i)
    let y = b.charCodeAt(i)
    if (x === y) continue
    // UTF-16 puts U+E000..U+FFFF after the surrogates that spell U+10000 and up; code points
    // come before them. Only a difference between two such units needs the fix.
    if (x >= 0xd800 && y >= 0xd800) {
      x = x >= 0xe000 ? x - 0x800 : x + 0x2000
      y = y >= 0xe000 ? y - 0x800 : y + 0x2000
    }
    return x < y ? -1 : 1
  }
  return a.length < b.length ? -1 : 1
}

/** Compares ASCII keys (order keys, ids, dates): by code unit, which is their byte order. */
export function compareAscii(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0
}

/** A name in a sentence, isolated (FSI before it, PDI after it) as `<bdi>` isolates one in markup:
 * an Arabic name in English words keeps its place, and so do the words and numbers after it.
 * Without it, "Deactivated <an Arabic name>; 1 open task unassigned" shows the 1 before the name. */
export function isolated(text: string): string {
  return `\u2068${text}\u2069`
}
