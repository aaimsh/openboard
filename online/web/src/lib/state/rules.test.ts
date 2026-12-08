import { describe, expect, it } from 'vitest'
import spec from '../../../tests/spec/keys.json'
import {
  MAX_SYMBOL_NAME,
  isSymbolName,
  normalizedIcon,
  normalizedKey,
  normalizedThemeColors,
  parseRef,
  requiredText,
  suggestedKey,
  uniqueKey,
  validDate,
} from './rules'

describe('project keys', () => {
  it('are suggested from names', () => {
    expect(suggestedKey('Personal Website')).toBe('PW')
    expect(suggestedKey('website')).toBe('WEB')
    expect(suggestedKey('A b c d e f g')).toBe('ABCDE')
    expect(suggestedKey('Ремонт')).toBe('PRJ')
    expect(suggestedKey('2026 plans')).toBe('PRJ')
  })

  it('are 1 to 5 letters or digits, starting with a letter', () => {
    expect(normalizedKey(' web2 ')).toBe('WEB2')
    for (const bad of ['', 'TOOLONG', '2WEB', 'WE-B']) expect(normalizedKey(bad), bad).toBeNull()
  })

  it('get the smallest free number added when taken', () => {
    const taken = ['WEB', 'WEB2', 'ABCDE']
    const isTaken = (k: string) => taken.includes(k)
    expect(uniqueKey('APP', isTaken)).toBe('APP')
    expect(uniqueKey('WEB', isTaken)).toBe('WEB3')
    expect(uniqueKey('ABCDE', isTaken)).toBe('ABCD2')
  })

  it('make work item ids', () => {
    expect(parseRef('web-12')).toEqual(['WEB', 12])
    expect(parseRef('WEB-0')).toBeNull()
    expect(parseRef('WEB12')).toBeNull()
  })

  it('answer as the server does', () => {
    for (const [name, key] of spec.suggested as [string, string][]) expect(suggestedKey(name), name).toBe(key)
    for (const [given, key] of spec.normalized as [string, string | null][]) {
      expect(normalizedKey(given), given).toBe(key)
    }
    const taken = spec.taken as string[]
    for (const [wanted, key] of spec.unique as [string, string][]) {
      expect(uniqueKey(wanted, (k) => taken.includes(k)), wanted).toBe(key)
    }
    for (const [text, ref] of spec.refs as [string, [string, number] | null][]) {
      // JavaScript numbers hold work item numbers up to 2^53 exactly; past that no id is real.
      if (ref !== null && !Number.isSafeInteger(ref[1])) continue
      expect(parseRef(text), text).toEqual(ref)
    }
  })
})

describe('text', () => {
  it('accepts real dates and refuses malformed or impossible ones', () => {
    for (const date of ['2026-01-31', '2024-02-29', '2000-02-29', '2026-12-01']) {
      expect(validDate(date), date).toBe(true)
    }
    for (const date of [
      '',
      '2026-1-01',
      '2026/01/01',
      '2026-13-01',
      '2026-00-10',
      '2025-02-29',
      '1900-02-29',
      '2026-04-31',
      'abcd-ef-gh',
      '２０２６-01-01',
    ]) {
      expect(validDate(date), date).toBe(false)
    }
  })

  it('trims required text', () => {
    expect(requiredText('  Launch  ')).toBe('Launch')
    expect(requiredText('   ')).toBeNull()
    expect(requiredText('\u0085Launch\u3000')).toBe('Launch')
    expect(requiredText('\ufeffLaunch'), 'U+FEFF is no space to Rust').toBe('\ufeffLaunch')
  })

  it('keeps theme colors as #RRGGBB, at most three', () => {
    expect(normalizedThemeColors([' #a1b2c3 '])).toEqual(['#A1B2C3'])
    expect(normalizedThemeColors(['red'])).toBeNull()
    expect(normalizedThemeColors(Array(4).fill('#000000'))).toBeNull()
  })
})

describe('project icons', () => {
  it('are nothing, an emoji or a symbol name', () => {
    for (const [given, stored] of [
      ['', ''],
      ['   ', ''],
      [' hammer.fill ', 'hammer.fill'],
      ['folder', 'folder'],
      ['doc.text', 'doc.text'],
      ['square.grid.2x2.fill', 'square.grid.2x2.fill'],
      ['building.2.fill', 'building.2.fill'],
      ['chevron.left.forwardslash.chevron.right', 'chevron.left.forwardslash.chevron.right'],
      ['🚀', '🚀'],
      ['🇸🇦', '🇸🇦'],
      ['👍🏽', '👍🏽'],
      ['❤️', '❤️'],
      ['☕', '☕'],
      ['👩‍💻', '👩‍💻'],
    ]) {
      expect(normalizedIcon(given!), given).toBe(stored)
    }
    const long = 'a'.repeat(MAX_SYMBOL_NAME + 1)
    const bad = ['Hammer', 'hammer..fill', '.fill', 'hammer.', 'ham mer', 'ham-mer', long]
    bad.push('🚀🚀', 'x🚀', '<b>', 'ك')
    for (const icon of bad) {
      expect(normalizedIcon(icon), icon).toBeNull()
    }
    expect(isSymbolName('a'.repeat(MAX_SYMBOL_NAME))).toBe(true)
  })
})
