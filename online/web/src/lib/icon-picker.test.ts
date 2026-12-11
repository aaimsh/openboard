import { describe, expect, it } from 'vitest'
import { SYMBOL_DRAWINGS } from './drawings'
import { EMOJI, EMOJI_CATEGORIES, firstOf, PICKER, searchEmoji, startTab, symbolDrawing } from './icon-picker'
import { drawingOf } from './look'
import { isSymbolName, normalizedIcon } from './state/rules'

describe('the icon picker', () => {
  it("offers the Mac app's 111 symbols, each drawn, each an icon the server takes", () => {
    expect(PICKER).toHaveLength(111)
    expect(new Set(PICKER).size).toBe(111)
    for (const name of PICKER) {
      expect(drawingOf(name, SYMBOL_DRAWINGS), name).toBeTruthy()
      expect(symbolDrawing(name), name).toBe(drawingOf(name, SYMBOL_DRAWINGS))
      expect(isSymbolName(name) && normalizedIcon(name) === name, name).toBe(true)
    }
    expect(PICKER.slice(0, 3)).toEqual(['star.fill', 'bookmark.fill', 'heart.fill'])
    expect(PICKER.at(-1)).toBe('face.smiling.inverse')
  })

  it("has the Mac app's emoji categories in order, and finds emoji by every word of their names", () => {
    expect(EMOJI_CATEGORIES.map((c) => c.name)).toEqual([
      'Smileys & People',
      'Animals & Nature',
      'Food & Drink',
      'Activity',
      'Travel & Places',
      'Objects',
      'Symbols',
      'Flags',
    ])
    for (const c of EMOJI_CATEGORIES) expect(c.drawing, c.id).toMatch(/^M/)
    expect(EMOJI.length).toBeGreaterThan(1000)
    expect(
      EMOJI.every((e, i) => i === 0 || EMOJI[i - 1]!.category <= e.category),
      'category by category',
    ).toBe(true)
    expect(EMOJI[0]).toEqual({ emoji: '😀', name: 'grinning face', category: 0 })
    // A category's button goes to its first emoji.
    EMOJI_CATEGORIES.forEach((c, i) => {
      expect(EMOJI[firstOf(i)]?.category, c.id).toBe(i)
      expect(EMOJI[firstOf(i) - 1]?.category ?? -1, c.id).toBeLessThan(i)
    })
    expect(EMOJI[firstOf(7)]!.name).toBe('chequered flag')
    // One character, or a flag; nothing newer than Unicode 12 (🥲 is 13).
    expect(EMOJI.some((e) => e.emoji === '🇯🇵')).toBe(true)
    expect(EMOJI.some((e) => e.emoji === '🥲' || e.emoji === '👨‍👩‍👧')).toBe(false)
    expect(searchEmoji('rocket').map((e) => e.emoji)).toEqual(['🚀'])
    expect(searchEmoji('Japan FLAG').map((e) => e.emoji)).toContain('🇯🇵')
    expect(searchEmoji('cherry').map((e) => e.emoji)).toContain('🌸')
    expect(searchEmoji('  ')).toHaveLength(EMOJI.length)
    expect(searchEmoji('no such emoji')).toEqual([])
  })

  it('opens on Emoji for an emoji, else on Icon', () => {
    expect(startTab('🚀')).toBe('emoji')
    expect(startTab(' 🚀 ')).toBe('emoji')
    expect(startTab('hammer.fill')).toBe('icon')
    expect(startTab('')).toBe('icon')
  })
})
