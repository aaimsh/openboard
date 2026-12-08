// Times and dates as the server sends them. A time is UTC with as many digits of the second as it
// needs (`2026-12-05T09:00:00Z`, `…00.5Z`, up to nine), so two of them can't be compared as text
// ("…00.5Z" sorts before "…00Z"); this browser's own times (`toISOString`) always have three. A
// date is `YYYY-MM-DD`, which compares as text.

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
