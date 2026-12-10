// What `@` offers while someone writes (the prototype's mentionPicker, M4's Picker): the people and
// work items that match what was typed after the `@`, one of them chosen, and what picking writes.
// The composer and a work item's notes use it (pages will too); `parts/Suggestions.svelte` draws it.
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

/** The next suggestion down (`1`) or up (`-1`), round from the last to the first. */
export function moved(picker: Picker, by: 1 | -1): Picker {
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
