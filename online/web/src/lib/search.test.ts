import { describe, expect, it } from 'vitest'
import { firstWhere } from './search'

describe('searching by halving', () => {
  it('finds the first that passes, or the end when none does', () => {
    const values = [1, 3, 3, 7, 9]
    const at = (y: number) => firstWhere(0, values.length, (i) => values[i]! >= y)
    expect(at(0)).toBe(0)
    expect(at(1)).toBe(0)
    expect(at(2)).toBe(1)
    expect(at(3), 'the first of equal ones').toBe(1)
    expect(at(8)).toBe(4)
    expect(at(10), 'none passes').toBe(5)
    expect(firstWhere(3, 3, () => true), 'nothing to search').toBe(3)
  })

  it('searches only from `from` to `to`', () => {
    expect(firstWhere(4, 9, () => true)).toBe(4)
    expect(firstWhere(4, 9, () => false)).toBe(9)
    expect(firstWhere(4, 9, (i) => i >= 6)).toBe(6)
  })

  it('tests a few of many', () => {
    const asked: number[] = []
    const found = firstWhere(0, 1000, (i) => {
      asked.push(i)
      return i >= 637
    })
    expect(found).toBe(637)
    expect(asked.length).toBeLessThanOrEqual(10)
    expect(new Set(asked).size, 'none twice').toBe(asked.length)
  })
})
