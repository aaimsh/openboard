// The shared rules the web app checks before it sends a change (ob_shared::rules): project keys,
// required text, dates, theme colors and project icons. A refusal here is null; the server
// still decides, with its own words.
import { MAX_THEME_COLORS } from './model'
import { trim } from './text'

// --- Project keys: `WEB` in `WEB-12`. ---

const ALNUM = /^[A-Za-z0-9]+$/
const LETTER = /^[A-Za-z]/

/** Initials of a multi-word name, else its first three letters: "Personal Website" -> "PW",
 * "Website" -> "WEB". */
export function suggestedKey(name: string): string {
  const words = name.split(/[^A-Za-z0-9]/).filter((w) => w !== '')
  const raw = words.length === 0 ? '' : words.length === 1 ? words[0]!.slice(0, 3) : words.map((w) => w[0]).join('')
  const key = raw.toUpperCase().slice(0, 5)
  return LETTER.test(key) ? key : 'PRJ'
}

/** A key as stored: 1 to 5 letters or digits, starting with a letter, upper case. */
export function normalizedKey(value: string): string | null {
  const key = trim(value).replace(/[a-z]/g, (c) => c.toUpperCase())
  return key.length >= 1 && key.length <= 5 && LETTER.test(key) && ALNUM.test(key) ? key : null
}

export const KEY_RULE = 'A project key is 1 to 5 letters or digits and starts with a letter.'

/** `wanted` if no other project uses it, else with the smallest free number added, kept to five
 * characters ("WEB" -> "WEB2"; "ABCDE" -> "ABCD2"). */
export function uniqueKey(wanted: string, taken: (key: string) => boolean): string {
  if (!taken(wanted)) return wanted
  for (let n = 2; ; n++) {
    const suffix = String(n)
    const key = [...wanted].slice(0, 5 - suffix.length).join('') + suffix
    if (!taken(key)) return key
  }
}

/** `WEB-12` -> ['WEB', 12]. */
export function parseRef(value: string): [string, number] | null {
  const text = trim(value)
  const dash = text.lastIndexOf('-')
  if (dash < 0) return null
  const key = normalizedKey(text.slice(0, dash))
  // Rust's integer parse: an optional sign, then ASCII digits.
  const digits = text.slice(dash + 1)
  if (key === null || !/^\+?[0-9]+$/.test(digits)) return null
  const number = Number(digits)
  return number > 0 && Number.isSafeInteger(number) ? [key, number] : null
}

// --- Text ---

/** Trimmed, or null when nothing is left. */
export function requiredText(value: string): string | null {
  const trimmed = trim(value)
  return trimmed === '' ? null : trimmed
}

/** A real date in `YYYY-MM-DD` form. */
export function validDate(value: string): boolean {
  if (!/^[0-9]{4}-[0-9]{2}-[0-9]{2}$/.test(value)) return false
  const year = Number(value.slice(0, 4))
  const month = Number(value.slice(5, 7))
  const day = Number(value.slice(8, 10))
  return month >= 1 && month <= 12 && day >= 1 && day <= daysInMonth(year, month)
}

function daysInMonth(year: number, month: number): number {
  if (month === 2) return year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0) ? 29 : 28
  return [4, 6, 9, 11].includes(month) ? 30 : 31
}

/** Theme colors as stored: `#RRGGBB` in upper case, at most three. */
export function normalizedThemeColors(colors: readonly string[]): string[] | null {
  if (colors.length > MAX_THEME_COLORS) return null
  const out: string[] = []
  for (const color of colors) {
    const c = trim(color).replace(/[a-z]/g, (x) => x.toUpperCase())
    if (!/^#[0-9A-F]{6}$/.test(c)) return null
    out.push(c)
  }
  return out
}

// --- Project icons: nothing (shown as a folder), one emoji, or a symbol name. ---

/** The longest symbol name, in bytes. */
export const MAX_SYMBOL_NAME = 64

/** Exactly one emoji (with its skin tone or flag, if any). The server checks against the full
 * emoji list; this is the Unicode emoji sequences, which agree on what people pick. */
export function isEmoji(icon: string): boolean {
  return icon !== '' && (EMOJI?.test(icon) ?? false)
}

const EMOJI: RegExp | null = (() => {
  try {
    return new RegExp('^\\p{RGI_Emoji}$', 'v')
  } catch {
    return null
  }
})()

/** Lowercase letters and digits in parts joined by dots, at most `MAX_SYMBOL_NAME` bytes. */
export function isSymbolName(icon: string): boolean {
  return icon.length <= MAX_SYMBOL_NAME && icon.split('.').every((part) => /^[a-z0-9]+$/.test(part))
}

/** The icon as stored: trimmed; nothing, one emoji, or a symbol name. */
export function normalizedIcon(icon: string): string | null {
  const trimmed = trim(icon)
  return trimmed === '' || isEmoji(trimmed) || isSymbolName(trimmed) ? trimmed : null
}
