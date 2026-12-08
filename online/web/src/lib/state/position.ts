// Order keys (ob_shared::position). A move or create gets a key between its neighbours, so it
// touches one row. Keys are base-62 digits (`0-9A-Za-z`), which sort bytewise, and never end in
// `0`, so there is always room between two of them. The server makes the real keys from the
// anchors a change sends; these show the change at once, in the same place.
import { Invalid } from './invalid'

const DIGITS = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz'
const KEY = /^[0-9A-Za-z]+$/

function digit(c: string | undefined): number | undefined {
  if (c === undefined) return undefined
  const d = DIGITS.indexOf(c)
  return d < 0 ? undefined : d
}

export function isValidKey(key: string): boolean {
  return KEY.test(key) && !key.endsWith('0')
}

/** A key after `lower` and before `upper`; `null` is the start or end of the list. */
export function keyBetween(lower: string | null, upper: string | null): string {
  for (const key of [lower, upper]) {
    if (key !== null && !isValidKey(key)) throw new Invalid(`'${key}' is not an order key.`)
  }
  const a = lower ?? ''
  if (upper !== null && a >= upper) throw new Invalid('The item before must come before the item after.')
  return midpoint(a, upper)
}

function midpoint(a: string, b: string | null): string {
  if (b !== null) {
    // Shared prefix, reading a missing digit of `a` as 0.
    let n = 0
    while (n < b.length && (a[n] ?? '0') === b[n]) n++
    if (n > 0) return b.slice(0, n) + midpoint(a.slice(n), b.slice(n))
  }
  const da = digit(a[0]) ?? 0
  const db = (b === null ? undefined : digit(b[0])) ?? DIGITS.length
  if (db - da > 1) return DIGITS[Math.floor((da + db) / 2)]!
  if (b !== null && b.length > 1) return b[0]!
  return DIGITS[da]! + midpoint(a.slice(1), null)
}

/** Where an item goes in an ordered list (`list` leaves the item out): right after `after`, or
 * right before `before`, or at the top or bottom. "After X" wins over "before Y" and is taken
 * against the list as it is now, so a stale view still gets a key no other item has. */
export function place(
  list: readonly (readonly [string, string])[],
  after: string | null,
  before: string | null,
  top: boolean,
): string {
  const find = (id: string) => {
    const i = list.findIndex(([x]) => x === id)
    if (i < 0) throw new Invalid('That neighbour is no longer in the list.')
    return i
  }
  let lower: string | null
  let upper: string | null
  if (after !== null) {
    const i = find(after)
    lower = list[i]![1]
    upper = list[i + 1]?.[1] ?? null
  } else if (before !== null) {
    const j = find(before)
    lower = list[j - 1]?.[1] ?? null
    upper = list[j]![1]
  } else if (top) {
    lower = null
    upper = list[0]?.[1] ?? null
  } else {
    lower = list[list.length - 1]?.[1] ?? null
    upper = null
  }
  return keyBetween(lower, upper)
}

/** `n` keys in order, evenly spread and short, for a list written at once. */
export function spread(n: number): string[] {
  let width = 1
  while (62 ** width <= n) width++
  const step = Math.floor(62 ** width / (n + 1))
  const keys: string[] = []
  for (let i = 1; i <= n; i++) {
    let value = i * step
    const key: string[] = Array(width).fill('0')
    for (let slot = width - 1; slot >= 0; slot--) {
      key[slot] = DIGITS[value % 62]!
      value = Math.floor(value / 62)
    }
    while (key[key.length - 1] === '0') key.pop()
    keys.push(key.join(''))
  }
  return keys
}
