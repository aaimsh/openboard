// The emoji the icon picker offers, written into src/lib/emoji-list.ts from Unicode's list
// (unicode-emoji-json, MIT), as the Mac app's picker offers them (M6's `icons.rs`): one character
// drawn as an emoji, or a country's flag, from Unicode 12 or before so every computer's emoji font
// has it, category by category. The file is loaded when the picker first opens; `emoji.test.ts`
// checks it is what this script writes now.
//
//   node scripts/emoji.mjs
import { readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

/** The picker's categories, in the Mac app's order, with the Unicode groups each takes. */
export const CATEGORIES = /** @type {const} */ ([
  ['smileys', ['Smileys & Emotion', 'People & Body']],
  ['nature', ['Animals & Nature']],
  ['food', ['Food & Drink']],
  ['activity', ['Activities']],
  ['travel', ['Travel & Places']],
  ['objects', ['Objects']],
  ['symbols', ['Symbols']],
  ['flags', ['Flags']],
])

/** @typedef {{ name: string, group: string, emoji_version: string }} Entry */

/** Whether the picker offers an emoji: one character, or two regional indicators (a flag); from
 * Unicode 12 or before. */
export function offered(/** @type {string} */ emoji, /** @type {Entry} */ entry) {
  const chars = [...emoji]
  const regional = (/** @type {string} */ c) => {
    const code = c.codePointAt(0) ?? 0
    return code >= 0x1f1e6 && code <= 0x1f1ff
  }
  const shape = chars.length === 1 || (chars.length === 2 && chars.every(regional))
  const [major = 0, minor = 0] = entry.emoji_version.split('.').map(Number)
  return shape && (major < 12 || (major === 12 && minor === 0))
}

/** Each category's emoji, in Unicode's order: one per line, the emoji, a space, its name. */
export function categories(/** @type {string[]} */ order, /** @type {Record<string, Entry>} */ byEmoji) {
  return CATEGORIES.map(([, groups]) =>
    order
      .filter((e) => byEmoji[e] !== undefined && offered(e, byEmoji[e]) && groups.some((g) => g === byEmoji[e]?.group))
      .map((e) => `${e} ${byEmoji[e]?.name}`)
      .join('\n'),
  )
}

const DATA = new URL('../node_modules/unicode-emoji-json/', import.meta.url)
export const TARGET = new URL('../src/lib/emoji-list.ts', import.meta.url)

/** What src/lib/emoji-list.ts holds. */
export function source() {
  const read = (/** @type {string} */ file) => readFileSync(new URL(file, DATA), 'utf8')
  const version = JSON.parse(read('package.json')).version
  const license = read('LICENSE').trim()
  const lists = categories(JSON.parse(read('data-ordered-emoji.json')), JSON.parse(read('data-by-emoji.json')))
  for (const list of lists) if (/[`\\$]/.test(list)) throw new Error('A name would break its template string')
  return [
    `/*! unicode-emoji-json ${version}, whose license follows.`,
    '',
    license,
    '*/',
    '// Written by scripts/emoji.mjs: never edit. The emoji the icon picker offers, category by category',
    "// (the Mac app's, in its order): one per line, the emoji, a space, its name.",
    '',
    'export const EMOJI_LISTS: readonly string[] = [',
    ...lists.map((list) => `  \`${list}\`,`),
    ']',
    '',
  ].join('\n')
}

if (process.argv[1] === fileURLToPath(import.meta.url)) writeFileSync(TARGET, source())
