import { describe, expect, it } from 'vitest'
import spec from '../../../tests/spec/position.json'
import { isValidKey, keyBetween, place, spread } from './position'

/** A small deterministic generator, so the property runs are the same every time (the Rust
 * test's, with 64-bit arithmetic). */
function xorShift(seed: bigint) {
  let state = seed
  const mask = (1n << 64n) - 1n
  return (n: number) => {
    state ^= (state << 13n) & mask
    state ^= state >> 7n
    state ^= (state << 17n) & mask
    return Number(state % BigInt(n))
  }
}

function assertSortedUnique(keys: string[]) {
  for (let i = 1; i < keys.length; i++) expect(keys[i - 1]! < keys[i]!, `${keys[i - 1]} !< ${keys[i]}`).toBe(true)
  expect(keys.every(isValidKey)).toBe(true)
}

describe('order keys', () => {
  it('stay ordered under random inserts', () => {
    for (let seed = 1n; seed <= 20n; seed++) {
      const below = xorShift((seed * 0x9e3779b97f4a7c15n) & ((1n << 64n) - 1n))
      const keys: string[] = []
      for (let i = 0; i < 500; i++) {
        const at = below(keys.length + 1)
        keys.splice(at, 0, keyBetween(keys[at - 1] ?? null, keys[at] ?? null))
      }
      assertSortedUnique(keys)
    }
  })

  it('grow slowly at the ends', () => {
    const keys = [keyBetween(null, null)]
    for (let i = 0; i < 1000; i++) keys.unshift(keyBetween(null, keys[0]!))
    for (let i = 0; i < 1000; i++) keys.push(keyBetween(keys[keys.length - 1]!, null))
    assertSortedUnique(keys)
    expect(Math.max(...keys.map((k) => k.length))).toBeLessThanOrEqual(256)
  })

  it('refuse bad neighbours', () => {
    expect(() => keyBetween('b', 'a')).toThrow()
    expect(() => keyBetween('a', 'a')).toThrow()
    expect(() => keyBetween('a0', null)).toThrow()
    expect(() => keyBetween('a-', null)).toThrow()
    expect(keyBetween('a', 'b') > 'a').toBe(true)
  })

  it('place follows anchors against the current list', () => {
    const ids = ['1', '2', '3']
    const keys = spread(3)
    const list = ids.map((id, i) => [id, keys[i]!] as const)
    const between = (k: string, lo: string | null, hi: string | null) =>
      (lo === null || lo < k) && (hi === null || k < hi)
    expect(between(place(list, '1', null, true), keys[0]!, keys[1]!)).toBe(true)
    // A stale "after 1, before 3" still lands right after 1.
    expect(between(place(list, '1', '3', true), keys[0]!, keys[1]!)).toBe(true)
    expect(between(place(list, null, '1', true), null, keys[0]!)).toBe(true)
    expect(between(place(list, null, null, true), null, keys[0]!)).toBe(true)
    expect(between(place(list, null, null, false), keys[2]!, null)).toBe(true)
    expect(() => place(list, '9', null, true)).toThrow()
    expect(() => place([], null, null, true)).not.toThrow()
  })

  it('spread keys are short and ordered, with room around them', () => {
    for (const n of [0, 1, 2, 61, 62, 63, 500, 5000]) {
      const keys = spread(n)
      expect(keys.length).toBe(n)
      assertSortedUnique(keys)
      expect(keys.every((k) => k.length <= 3)).toBe(true)
    }
    const keys = spread(3)
    expect(() => keyBetween(null, keys[0]!)).not.toThrow()
    expect(() => keyBetween(keys[2]!, null)).not.toThrow()
  })

  it('are the keys the server makes', () => {
    const wrong = (spec.between as [string | null, string | null, string][])
      .filter(([lower, upper, key]) => keyBetween(lower, upper) !== key)
      .map(([lower, upper, key]) => ({ lower, upper, expected: key, got: keyBetween(lower, upper) }))
    expect(wrong).toEqual([])
    expect(spec.between.length).toBeGreaterThan(700)
    for (const [lower, upper] of spec.refused as [string | null, string | null][]) {
      expect(() => keyBetween(lower, upper), `${lower} ${upper}`).toThrow()
    }
    for (const [n, keys] of spec.spread as [number, string[]][]) expect(spread(n)).toEqual(keys)
  })
})
