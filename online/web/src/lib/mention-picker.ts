// What `@` offers while someone writes (the prototype's mentionPicker, M4's Picker): the people, work
// items and pages that match what was typed after the `@`, one of them chosen, and what picking
// writes. The composer, a work item's notes and a page's editor use it; `parts/Suggestions.svelte`
// draws it.
import { insertion, suggestions, type Suggestion } from './state/chat'
import { complete, mentionQuery, type Named } from './state/chat-rules'
import type { PersonRecord } from './types/PersonRecord'
import type { Snapshot } from './types/Snapshot'

export interface Picker {
  /** Where the `@` is in the text. */
  readonly at: number
  readonly items: readonly Suggestion[]
  /** The one Enter or Tab would pick. */
  readonly selected: number
}

/** The suggestions for the text before `caret`, if it is typing a mention and anything matches. */
export function pickerFor(
  snap: Snapshot,
  pool: readonly PersonRecord[],
  near: string | null,
  text: string,
  caret: number,
): Picker | null {
  const typed = mentionQuery(text, caret)
  if (typed === null) return null
  const items = suggestions(snap, pool, near, typed[1])
  return items.length === 0 ? null : { at: typed[0], items, selected: 0 }
}

/** Where the list goes by the caret, in the box it is drawn in (a page's editor), in pixels from the
 * box's left and top edges: under the caret's line, whose bottom is at `y`, or above it (`up`), its
 * top at `y`. */
export interface At {
  x: number
  y: number
  up: boolean
}

/** The place for the list by a caret drawn at `caret`, in a box drawn at `box` (both as the page
 * measures them): under the caret's line in the upper part of what is in sight of the box (`sight`,
 * where it scrolls; the box itself if all of it is), else above it, as far left as the caret but
 * inside the box, `margin` from its edges. */
export function placeBy(
  caret: { left: number; top: number; bottom: number },
  box: { left: number; top: number; width: number; height: number },
  width: number,
  margin = 8,
  sight: { top: number; height: number } = box,
): At {
  const room = Math.max(0, box.width - width - margin)
  const x = Math.min(Math.max(caret.left - box.left, margin), Math.max(room, margin))
  const up = caret.bottom - sight.top > sight.height * 0.6
  return { x: Math.round(x), y: Math.round((up ? caret.top : caret.bottom) - box.top + (up ? -4 : 4)), up }
}

/** The next suggestion down (`1`) or up (`-1`), round from the last to the first (in `/`'s menu
 * too). */
export function moved<T extends { readonly items: readonly unknown[]; readonly selected: number }>(
  picker: T,
  by: 1 | -1,
): T {
  const n = picker.items.length
  return { ...picker, selected: (picker.selected + by + n) % n }
}

/** Keys that move the caret without changing the text: the suggestions follow the caret while they
 * show. (Up and down choose a suggestion then.) */
export const CARET_KEYS: ReadonlySet<string> = new Set(['ArrowLeft', 'ArrowRight', 'Home', 'End'])

type Press = Pick<KeyboardEvent, 'key' | 'shiftKey' | 'altKey' | 'ctrlKey' | 'metaKey' | 'isComposing'>

/** What a key does while suggestions show: none while an input method is still composing a word. */
export function pickerKey(e: Press): 'down' | 'up' | 'pick' | 'close' | null {
  if (e.isComposing || e.altKey || e.ctrlKey || e.metaKey) return null
  switch (e.key) {
    case 'ArrowDown':
      return 'down'
    case 'ArrowUp':
      return 'up'
    case 'Enter':
    case 'Tab':
      return e.shiftKey ? null : 'pick'
    case 'Escape':
      return 'close'
    default:
      return null
  }
}

/** What picking a suggestion writes in a page's editor: a person or a page as a mention, by the
 * name it has now; a work item by its id (`@WEB-12`), as text. */
export type Picked = { kind: 'user' | 'doc' | 'image' | 'file'; id: string; label: string } | { text: string }

/** What picking suggestion `index` writes in a page's editor, as the composer would write it; null
 * if what it names is gone. */
export function picked(snap: Snapshot, picker: Picker, index: number): Picked | null {
  const item = picker.items[index]
  const written = item === undefined ? null : insertion(snap, item)
  if (item === undefined || written === null) return null
  const [shown, name] = written
  if (name === null || item.kind === 'task') return { text: shown }
  // Shown as `@Name`, without the brackets a name can't hold.
  return { kind: item.kind === 'person' ? 'user' : 'doc', id: item.id, label: shown.slice(1) }
}

/** Picking suggestion `index`: the text with it written over the `@` and what was typed after it,
 * where the caret goes, and the names picked so far with this one last (it wins over another of the
 * same name). Null if what it names is gone. */
export function pick(
  snap: Snapshot,
  picker: Picker,
  index: number,
  text: string,
  caret: number,
  named: readonly Named[],
): { text: string; caret: number; named: Named[] } | null {
  const item = picker.items[index]
  const written = item === undefined ? null : insertion(snap, item)
  if (written === null) return null
  const [insert, name] = written
  const [after, at] = complete(text, picker.at, caret, insert)
  const kept = named.filter((n) => name === null || n.shown !== name.shown || n.stored !== name.stored)
  return { text: after, caret: at, named: name === null ? kept : [...kept, name] }
}
