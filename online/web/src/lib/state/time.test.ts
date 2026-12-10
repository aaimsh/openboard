// Times as the server writes them and as this client reads the ones live frames carry: the cases
// the Rust code writes (tests/spec/docs.json, from serde's reading and writing of a `DateTime<Utc>`).
import { describe, expect, it } from 'vitest'
import spec from '../../../tests/spec/docs.json'
import { compareTimes, readTime, timeAt } from './time'

describe('times', () => {
  it('reads a time as serde reads one, and writes it back as serde writes one', () => {
    expect(spec.times.length).toBeGreaterThan(50)
    for (const [text, read] of spec.times as [string, string | null][]) {
      expect(readTime(text), JSON.stringify(text)).toBe(read)
    }
    // Anything but text is no time.
    for (const value of [30, null, undefined, true, ['2026-12-10T10:00:30Z'], { at: 1 }]) {
      expect(readTime(value)).toBeNull()
    }
  })

  it('orders times of any width by when they are', () => {
    expect(compareTimes('2026-12-10T10:00:30Z', '2026-12-10T10:00:30.5Z')).toBe(-1)
    expect(compareTimes('2026-12-10T10:00:30.500Z', '2026-12-10T10:00:30.5Z')).toBe(0)
    expect(compareTimes(timeAt(Date.UTC(2026, 11, 10, 10, 0, 30, 1)), '2026-12-10T10:00:30.000999999Z')).toBe(1)
    // A leap second comes after the second before it, and before the next minute.
    expect(compareTimes('2026-12-31T23:59:60Z', '2026-12-31T23:59:59.999Z')).toBe(1)
    expect(compareTimes('2026-12-31T23:59:60.5Z', '2027-01-01T00:00:00Z')).toBe(-1)
  })
})
