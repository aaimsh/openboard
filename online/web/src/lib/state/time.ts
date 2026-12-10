// Times and dates as the server sends them. A time is UTC with as many digits of the second as it
// needs (`2026-12-05T09:00:00Z`, `…00.5Z`, up to nine), so two of them can't be compared as text
// ("…00.5Z" sorts before "…00Z"); this browser's own times (`toISOString`) always have three. A
// date is `YYYY-MM-DD`, which compares as text.
import { isSpace, trimStart } from './text'

/** The first and last years chrono holds. */
const MIN_YEAR = -262_143
const MAX_YEAR = 262_142

/** Reads a time as serde reads a `DateTime<Utc>` (chrono's relaxed RFC 3339: `T`, `t` or a space
 * between the date and the time, white space around their parts, the second's fraction to nine
 * digits (more are dropped), then `Z`, `UTC` or an offset), and writes it as serde writes one: in
 * UTC, with as many digits of the second as it needs. Null for anything else, as serde refuses
 * it. A live frame's time goes through this, so it is held as the server's records hold one. */
export function readTime(value: unknown): string | null {
  if (typeof value !== 'string') return null
  let rest = value
  // Up to `max` ASCII digits, at least one.
  const digits = (max: number): number | null => {
    let n = 0
    let i = 0
    for (; i < max && i < rest.length; i++) {
      const c = rest.charCodeAt(i) - 48
      if (c < 0 || c > 9) break
      n = n * 10 + c
    }
    if (i === 0) return null
    rest = rest.slice(i)
    return n
  }
  // A field: white space, then up to `max` digits, in `[min, max]`.
  const field = (width: number, min: number, max: number): number | null => {
    rest = trimStart(rest)
    const n = digits(width)
    return n !== null && n >= min && n <= max ? n : null
  }
  const literal = (text: string): boolean => {
    rest = trimStart(rest)
    if (!rest.startsWith(text)) return false
    rest = rest.slice(text.length)
    return true
  }

  // The year: four digits, or a sign and any number of them.
  rest = trimStart(rest)
  let year: number | null
  if (rest.startsWith('+') || rest.startsWith('-')) {
    const sign = rest.startsWith('-') ? -1 : 1
    rest = rest.slice(1)
    const n = digits(Infinity)
    year = n === null ? null : sign * n
  } else {
    year = digits(4)
  }
  if (year === null || !literal('-')) return null
  const month = field(2, 1, 12)
  if (month === null || !literal('-')) return null
  const day = field(2, 1, 31)
  if (day === null) return null
  if (!['T', 't', ' '].includes(rest.charAt(0))) return null
  rest = rest.slice(1)
  const hour = field(2, 0, 23)
  if (hour === null || !literal(':')) return null
  const minute = field(2, 0, 59)
  if (minute === null || !literal(':')) return null
  // 60 is a leap second.
  const second = field(2, 0, 60)
  if (second === null) return null
  let nanos = 0
  if (rest.startsWith('.')) {
    rest = rest.slice(1)
    const before = rest.length
    const n = digits(9)
    if (n === null) return null
    nanos = n * 10 ** (9 - (before - rest.length))
    rest = rest.replace(/^[0-9]+/, '')
  }
  rest = trimStart(rest)

  // The offset, in seconds east of UTC.
  let offset: number
  if (/^[Uu][Tt][Cc]/.test(rest)) {
    offset = 0
    rest = rest.slice(3)
  } else if (rest.startsWith('Z') || rest.startsWith('z')) {
    offset = 0
    rest = rest.slice(1)
  } else {
    const sign = rest.startsWith('+') ? 1 : rest.startsWith('-') || rest.startsWith('−') ? -1 : 0
    if (sign === 0) return null
    rest = rest.slice(1)
    const hours = /^[0-9]{2}/.test(rest) ? Number(rest.slice(0, 2)) : null
    if (hours === null) return null
    rest = rest.slice(2)
    while (rest !== '' && (rest.startsWith(':') || isSpace(rest.charAt(0)))) rest = rest.slice(1)
    const minutes = /^[0-5][0-9]/.test(rest) ? Number(rest.slice(0, 2)) : null
    if (minutes === null) return null
    rest = rest.slice(2)
    offset = sign * (hours * 3600 + minutes * 60)
  }
  if (trimStart(rest) !== '' || Math.abs(offset) >= 86_400 || year < MIN_YEAR || year > MAX_YEAR) return null

  // The day must be one of its month's (past the month's end, the date moves into the next month);
  // the time is then moved to UTC.
  const local = new Date(0)
  local.setUTCFullYear(year, month - 1, day)
  if (local.getUTCMonth() !== month - 1) return null
  const leap = second === 60
  const at = new Date(local.getTime() + ((hour * 60 + minute) * 60 + (leap ? 59 : second) - offset) * 1000)
  const utcYear = at.getUTCFullYear()
  if (utcYear < MIN_YEAR || utcYear > MAX_YEAR) return null

  const two = (n: number) => String(n).padStart(2, '0')
  const yearText =
    utcYear >= 0 && utcYear <= 9999
      ? String(utcYear).padStart(4, '0')
      : `${utcYear < 0 ? '-' : '+'}${String(Math.abs(utcYear)).padStart(4, '0')}`
  const fraction =
    nanos === 0
      ? ''
      : nanos % 1_000_000 === 0
        ? `.${String(nanos / 1_000_000).padStart(3, '0')}`
        : nanos % 1_000 === 0
          ? `.${String(nanos / 1_000).padStart(6, '0')}`
          : `.${String(nanos).padStart(9, '0')}`
  const date = `${yearText}-${two(at.getUTCMonth() + 1)}-${two(at.getUTCDate())}`
  const time = `${two(at.getUTCHours())}:${two(at.getUTCMinutes())}:${two(leap ? 60 : at.getUTCSeconds())}`
  return `${date}T${time}${fraction}Z`
}

/** A time as text of one width, which orders by time: always nine digits of the second. */
export function timeKey(at: string): string {
  const end = at.endsWith('Z') ? at.length - 1 : at.length
  const fraction = at.charAt(19) === '.' ? at.slice(20, end) : ''
  return `${at.slice(0, 19)}.${fraction.padEnd(9, '0')}Z`
}

/** Orders two times by when they are. */
export function compareTimes(a: string, b: string): number {
  // The same width means the same number of digits.
  const [x, y] = a.length === b.length ? [a, b] : [timeKey(a), timeKey(b)]
  return x < y ? -1 : x > y ? 1 : 0
}

/** Orders times that may be missing, as Rust orders `Option`s: none first. */
export function compareMaybeTimes(a: string | null, b: string | null): number {
  if (a === null || b === null) return a === b ? 0 : a === null ? -1 : 1
  return compareTimes(a, b)
}

/** This browser's time now, as a time the records can hold. */
export function timeAt(ms: number): string {
  return new Date(ms).toISOString()
}

/** The date `days` after (or before) `date`. */
export function addDays(date: string, days: number): string {
  const at = Date.UTC(Number(date.slice(0, 4)), Number(date.slice(5, 7)) - 1, Number(date.slice(8, 10)))
  return new Date(at + days * 86_400_000).toISOString().slice(0, 10)
}

/** Today where this browser is. */
export function localDate(now: Date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${String(now.getFullYear()).padStart(4, '0')}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`
}
