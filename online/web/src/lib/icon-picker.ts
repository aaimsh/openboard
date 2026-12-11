// The icon picker's rules, the Mac app's picker as M6 ported it (`icons.rs`, `icon_picker.rs`):
// Emoji, searched by name and grouped in eight categories, or Icon, a grid of the Mac app's
// symbols, and a trash button that clears the icon. Loaded with the picker, with its drawings and
// the emoji list.
import { SYMBOL_DRAWINGS, UI_DRAWINGS } from './drawings'
import { EMOJI_LISTS } from './emoji-list'
import { drawingOf } from './look'
import { isEmoji } from './state/rules'

/** The Mac app's picker icons, in its order (`ProjectIcons.all`). */
export const PICKER: readonly string[] = [
  'star.fill',
  'bookmark.fill',
  'heart.fill',
  'flag.fill',
  'bolt.fill',
  'triangle.fill',
  'asterisk',
  'bell.fill',
  'lightbulb.fill',
  'square.on.circle.fill',
  'square.grid.2x2.fill',
  'circle.grid.3x3.fill',
  'square.stack.3d.up.fill',
  'cylinder.split.1x2.fill',
  'tray.fill',
  'square.on.square.fill',
  'folder.fill',
  'tray.full.fill',
  'calendar',
  'envelope.fill',
  'checkmark.square.fill',
  'doc.fill',
  'book.fill',
  'ellipsis.bubble.fill',
  'person.2.fill',
  'apple.terminal.fill',
  'wrench.and.screwdriver.fill',
  'square.fill',
  'oval.fill',
  'circle.fill',
  'moon.fill',
  'sun.max.fill',
  'globe.americas.fill',
  'leaf.fill',
  'cloud.fill',
  'pawprint.fill',
  'basket.fill',
  'gift.fill',
  'bed.double.fill',
  'fork.knife',
  'dumbbell.fill',
  'airplane',
  'music.note',
  'paintpalette.fill',
  'video.fill',
  'bandage.fill',
  'chevron.left.forwardslash.chevron.right',
  'baseball.fill',
  'house.fill',
  'briefcase.fill',
  'cart.fill',
  'camera.fill',
  'gamecontroller.fill',
  'graduationcap.fill',
  'sparkles',
  'chart.bar.fill',
  'paintbrush.fill',
  'building.2.fill',
  'car.fill',
  'figure.run',
  'brain.head.profile',
  'flame.fill',
  'tag.fill',
  'key.fill',
  'lock.fill',
  'mappin',
  'cup.and.saucer.fill',
  'scissors',
  'wand.and.stars',
  'puzzlepiece.fill',
  'trophy.fill',
  'target',
  'hammer.fill',
  'globe',
  'laptopcomputer',
  'iphone',
  'headphones',
  'film.fill',
  'photo.fill',
  'newspaper.fill',
  'cross.case.fill',
  'stethoscope',
  'pills.fill',
  'dollarsign.circle.fill',
  'creditcard.fill',
  'banknote.fill',
  'chart.pie.fill',
  'link',
  'server.rack',
  'cpu.fill',
  'antenna.radiowaves.left.and.right',
  'network',
  'shield.fill',
  'eye.fill',
  'hand.raised.fill',
  'atom',
  'flask.fill',
  'tree.fill',
  'mountain.2.fill',
  'snowflake',
  'drop.fill',
  'bicycle',
  'sailboat.fill',
  'tram.fill',
  'shippingbox.fill',
  'list.bullet.clipboard.fill',
  'pencil',
  'note.text',
  'bubble.left.and.bubble.right.fill',
  'phone.fill',
  'face.smiling.inverse',
]

/** A symbol's drawing in the picker (every picker icon has one). */
export function symbolDrawing(symbol: string): string {
  return drawingOf(symbol, SYMBOL_DRAWINGS) ?? ''
}

/** A group of emoji, as the Mac app's: its name and the drawing on its button. */
export interface EmojiCategory {
  id: string
  name: string
  drawing: string
}

export const EMOJI_CATEGORIES: readonly EmojiCategory[] = [
  { id: 'smileys', name: 'Smileys & People', drawing: symbolDrawing('face.smiling.inverse') },
  { id: 'nature', name: 'Animals & Nature', drawing: symbolDrawing('sun.max') },
  { id: 'food', name: 'Food & Drink', drawing: symbolDrawing('cup.and.saucer') },
  { id: 'activity', name: 'Activity', drawing: UI_DRAWINGS.medal },
  { id: 'travel', name: 'Travel & Places', drawing: symbolDrawing('car') },
  { id: 'objects', name: 'Objects', drawing: symbolDrawing('gift') },
  { id: 'symbols', name: 'Symbols', drawing: symbolDrawing('heart') },
  { id: 'flags', name: 'Flags', drawing: symbolDrawing('flag') },
]

/** One emoji of the picker: the emoji, its name in lower case, its category's place in
 * `EMOJI_CATEGORIES`. */
export interface EmojiEntry {
  emoji: string
  name: string
  category: number
}

/** Every emoji the picker offers, category by category. */
export const EMOJI: readonly EmojiEntry[] = EMOJI_LISTS.flatMap((list, category) =>
  list === ''
    ? []
    : list.split('\n').map((line) => {
        const space = line.indexOf(' ')
        return { emoji: line.slice(0, space), name: line.slice(space + 1).toLowerCase(), category }
      }),
)

/** The emoji whose name has every word typed, in the picker's order; nothing typed, all of them. */
export function searchEmoji(query: string): readonly EmojiEntry[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean)
  return words.length === 0 ? EMOJI : EMOJI.filter((e) => words.every((w) => e.name.includes(w)))
}

/** The emoji a category starts with, where the grid jumps to its button. */
export function firstOf(category: number): number {
  return EMOJI.findIndex((e) => e.category === category)
}

export type PickerTab = 'emoji' | 'icon'

/** Where the picker opens: Emoji for an emoji, else Icon. */
export function startTab(icon: string): PickerTab {
  return isEmoji(icon.trim()) ? 'emoji' : 'icon'
}

/** Picks in a row, as in the Mac app's grid. */
export const COLUMNS = 8
