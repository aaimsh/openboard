import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { categories, CATEGORIES, offered, source, TARGET } from './emoji.mjs'

const entry = (group: string, emoji_version: string) => ({ name: 'x', group, emoji_version })

describe('the emoji the icon picker offers', () => {
  it('are one character drawn as an emoji, or a flag, from Unicode 12 or before', () => {
    expect(offered('🚀', entry('Travel & Places', '0.6'))).toBe(true)
    expect(offered('🤍', entry('Smileys & Emotion', '12.0'))).toBe(true)
    expect(offered('🥲', entry('Smileys & Emotion', '13.0')), 'newer than 12').toBe(false)
    expect(offered('🇯🇵', entry('Flags', '0.6')), 'two regional indicators').toBe(true)
    expect(offered('☺️', entry('Smileys & Emotion', '0.6')), 'a character and a variation selector').toBe(false)
    expect(offered('👨‍👩‍👧', entry('People & Body', '2.0')), 'a sequence').toBe(false)
    expect(offered('🏴‍☠️', entry('Flags', '11.0'))).toBe(false)
  })

  it('come category by category, in the Mac app’s order, each in Unicode’s order', () => {
    const order = ['🚀', '😀', '👋', '🇯🇵', '🐶', '🥲']
    const data = {
      '🚀': { name: 'rocket', group: 'Travel & Places', emoji_version: '0.6' },
      '😀': { name: 'grinning face', group: 'Smileys & Emotion', emoji_version: '1.0' },
      '👋': { name: 'waving hand', group: 'People & Body', emoji_version: '0.6' },
      '🇯🇵': { name: 'flag Japan', group: 'Flags', emoji_version: '0.6' },
      '🐶': { name: 'dog face', group: 'Animals & Nature', emoji_version: '0.6' },
      '🥲': { name: 'smiling face with tear', group: 'Smileys & Emotion', emoji_version: '13.0' },
    }
    expect(CATEGORIES.map(([id]) => id)).toEqual([
      'smileys',
      'nature',
      'food',
      'activity',
      'travel',
      'objects',
      'symbols',
      'flags',
    ])
    expect(categories(order, data)).toEqual([
      '😀 grinning face\n👋 waving hand',
      '🐶 dog face',
      '',
      '',
      '🚀 rocket',
      '',
      '',
      '🇯🇵 flag Japan',
    ])
  })

  it('are written into src/lib/emoji-list.ts as the script writes them now, with their license', () => {
    // After an update of unicode-emoji-json, run `node scripts/emoji.mjs`.
    const written = readFileSync(TARGET, 'utf8')
    expect(written).toBe(source())
    expect(written.startsWith('/*! unicode-emoji-json ')).toBe(true)
    expect(written).toContain('The MIT License')
  })
})
