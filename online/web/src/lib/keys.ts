// Shortcuts: how the table of actions writes them, how they read on a Mac and elsewhere, and which
// key presses make them.
//
// The browser keeps Cmd-N, Cmd-T, Cmd-W, Cmd-Q, Cmd-1 to 9 and many Cmd-Option keys for itself, and
// Ctrl-Alt is AltGr on many keyboards, which writes characters. So the app's shortcuts are single
// keys, pressed while the keyboard isn't writing in a field, and Cmd-K (Ctrl-K off a Mac), which
// opens search from anywhere.
//
// The notation: a key (`c`, `/`, `1`, `escape`; `up`, `down` and `enter`, which only a page's
// editor uses) after the modifiers held (`shift+c`, `mod+k`, `alt+shift+q`), where `mod` is Cmd on
// a Mac and Ctrl elsewhere; or two presses one after the other (`g h`).

/** One press: a key and the modifiers held with it. */
export interface Chord {
  key: string
  mod: boolean
  alt: boolean
  shift: boolean
}

type Modifier = 'mod' | 'alt' | 'shift'
const MODIFIERS: readonly string[] = ['mod', 'alt', 'shift']
const KEY = /^(?:[a-z0-9/]|escape|up|down|enter)$/

/** The presses a shortcut is made of: one, or two in a row. */
export function parseShortcut(text: string): Chord[] {
  const presses = text.split(' ')
  if (presses.length > 2) throw new Error(`A shortcut is one press or two: ${JSON.stringify(text)}`)
  return presses.map((press) => {
    const parts = press.split('+')
    const key = parts.pop()!
    if (!KEY.test(key)) throw new Error(`No key in ${JSON.stringify(text)}`)
    const chord: Chord = { key, mod: false, alt: false, shift: false }
    for (const m of parts) {
      if (!MODIFIERS.includes(m) || chord[m as Modifier]) throw new Error(`No modifier ${JSON.stringify(m)}`)
      chord[m as Modifier] = true
    }
    return chord
  })
}

/** Cmd, Option and the rest are a Mac's; Ctrl and Alt everyone else's. */
export const IS_MAC = typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/.test(navigator.platform)

/** Keys that aren't a letter, digit or `/`: as people read them, and as ARIA names them. */
const NAMED: Readonly<Record<string, readonly [mac: string, other: string, aria: string]>> = {
  escape: ['Esc', 'Esc', 'Escape'],
  up: ['↑', '↑', 'ArrowUp'],
  down: ['↓', '↓', 'ArrowDown'],
  enter: ['↩', 'Enter', 'Enter'],
}

function keyText(key: string, mac: boolean): string {
  return Object.hasOwn(NAMED, key) ? NAMED[key]![mac ? 0 : 1] : key.toUpperCase()
}

/** Each press as people read it: `⌘K` on a Mac, `Ctrl+K` elsewhere; `G`, `H` for two in a row. */
export function shortcutText(text: string, mac: boolean): string[] {
  return parseShortcut(text).map((c) =>
    mac
      ? `${c.alt ? '⌥' : ''}${c.shift ? '⇧' : ''}${c.mod ? '⌘' : ''}${keyText(c.key, mac)}`
      : [c.mod && 'Ctrl', c.alt && 'Alt', c.shift && 'Shift', keyText(c.key, mac)].filter(Boolean).join('+'),
  )
}

/** `aria-keyshortcuts` for a control that does what these shortcuts do. ARIA has no way to say
 * two presses in a row, so those are left out. */
export function ariaShortcuts(texts: readonly string[], mac: boolean): string | undefined {
  const named = texts
    .map(parseShortcut)
    .filter((chords) => chords.length === 1)
    .map(([c]) => {
      const key = Object.hasOwn(NAMED, c!.key) ? NAMED[c!.key]![2] : c!.key.toUpperCase()
      return [c!.mod && (mac ? 'Meta' : 'Control'), c!.alt && 'Alt', c!.shift && 'Shift', key].filter(Boolean).join('+')
    })
  return named.length === 0 ? undefined : named.join(' ')
}

export type KeyPress = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey'>

const US_PLACE = /^(?:Key([A-Z])|Digit([0-9])|Numpad([0-9]))$/

/** The key pressed, as the notation names it: the letter or digit the keyboard writes, or, on a
 * keyboard that writes another script (Arabic, Hebrew, Russian…) or when Option changed what a key
 * writes on a Mac, the key's place on a US keyboard. Null for keys no shortcut uses. */
export function keyName(e: KeyPress): string | null {
  const k = e.key
  if (/^[A-Za-z0-9/]$/.test(k)) return k.toLowerCase()
  if (k === 'Escape') return 'escape'
  const otherScript = k === 'Dead' || ([...k].length === 1 && k.codePointAt(0)! > 0x7f)
  if (!otherScript) return null
  const place = US_PLACE.exec(e.code)
  if (place !== null) return (place[1] ?? place[2] ?? place[3])!.toLowerCase()
  return e.code === 'Slash' ? '/' : null
}

const isLetter = (key: string) => /^[a-z]$/.test(key)

/** Whether a press is this chord. Exactly its modifiers: Ctrl-C copies, it doesn't make a work
 * item. Shift picks a capital letter; for other keys it's how some keyboards write them (German
 * writes / with Shift), so it doesn't count there. */
export function matches(c: Chord, e: KeyPress, mac: boolean): boolean {
  if (keyName(e) !== c.key) return false
  const mod = mac ? e.metaKey : e.ctrlKey
  const other = mac ? e.ctrlKey : e.metaKey
  if (mod !== c.mod || other || e.altKey !== c.alt) return false
  return !isLetter(c.key) || e.shiftKey === c.shift
}

function sameChord(a: Chord, b: Chord): boolean {
  return a.key === b.key && a.mod === b.mod && a.alt === b.alt && (!isLetter(a.key) || a.shift === b.shift)
}

function startsWith(long: Chord[], short: Chord[]): boolean {
  return short.length <= long.length && short.every((c, i) => sameChord(c, long[i]!))
}

/** Every shortcut of a table, and the first of two presses while it waits for the second. */
export class Shortcuts<Id extends string> {
  private readonly table: { id: Id; text: string; chords: Chord[] }[]
  private readonly mac: boolean
  private readonly wait: number
  private waiting: { entries: { id: Id; chords: Chord[] }[]; at: number } | null = null

  /** Two shortcuts the same, or one the start of another, are refused: a press must say what it
   * does at once. The second press counts within `wait` ms of the first. */
  constructor(table: readonly (readonly [Id, string])[], mac: boolean, wait = 1500) {
    this.mac = mac
    this.wait = wait
    this.table = table.map(([id, text]) => ({ id, text, chords: parseShortcut(text) }))
    for (const [i, a] of this.table.entries()) {
      for (const b of this.table.slice(i + 1)) {
        if (startsWith(a.chords, b.chords) || startsWith(b.chords, a.chords)) {
          throw new Error(`${a.id} (${a.text}) and ${b.id} (${b.text}) can't be told apart`)
        }
      }
    }
  }

  /** What a press does: an action, `pending` after the first of two presses, or nothing. A press
   * that ends no shortcut counts as a first one; a modifier pressed on its own changes nothing. */
  feed(e: KeyPress, now: number): Id | 'pending' | null {
    if (keyName(e) === null) return null
    const waiting = this.waiting
    this.waiting = null
    if (waiting !== null && now - waiting.at <= this.wait) {
      const second = waiting.entries.find((s) => matches(s.chords[1]!, e, this.mac))
      if (second !== undefined) return second.id
    }
    const one = this.table.find((s) => s.chords.length === 1 && matches(s.chords[0]!, e, this.mac))
    if (one !== undefined) return one.id
    const first = this.table.filter((s) => s.chords.length === 2 && matches(s.chords[0]!, e, this.mac))
    if (first.length === 0) return null
    this.waiting = { entries: first, at: now }
    return 'pending'
  }

  /** Forgets a first press. */
  reset() {
    this.waiting = null
  }
}

const NOT_WRITING = new Set(['checkbox', 'radio', 'button', 'submit', 'reset', 'range', 'color', 'file', 'image'])

/** Whether presses go into writing there: a text field, a list to pick from (letters pick its
 * options), or editable text. Shortcuts of single keys wait while they do. */
export function writing(target: unknown): boolean {
  if (typeof target !== 'object' || target === null) return false
  const t = target as { tagName?: unknown; type?: unknown; isContentEditable?: unknown; getAttribute?: unknown }
  if (t.isContentEditable === true || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT') return true
  // A text box that can't be written in now (a page's editor offline), like a read-only field.
  if (typeof t.getAttribute === 'function' && t.getAttribute.call(target, 'role') === 'textbox') return true
  return t.tagName === 'INPUT' && !NOT_WRITING.has(String(t.type))
}
