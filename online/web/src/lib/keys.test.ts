import { describe, expect, it } from 'vitest'
import {
  ariaShortcuts,
  keyName,
  matches,
  parseShortcut,
  Shortcuts,
  shortcutText,
  writing,
  type KeyPress,
} from './keys'

function press(key: string, code: string, held: Partial<KeyPress> = {}): KeyPress {
  return { key, code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...held }
}

const chord = (key: string, held: { mod?: boolean; alt?: boolean; shift?: boolean } = {}) => ({
  key,
  mod: false,
  alt: false,
  shift: false,
  ...held,
})

describe('shortcuts', () => {
  it("reads the table's notation, and refuses what it doesn't know", () => {
    expect(parseShortcut('c')).toEqual([chord('c')])
    expect(parseShortcut('shift+c')).toEqual([chord('c', { shift: true })])
    expect(parseShortcut('mod+k')).toEqual([chord('k', { mod: true })])
    expect(parseShortcut('alt+shift+q')).toEqual([chord('q', { alt: true, shift: true })])
    expect(parseShortcut('g h')).toEqual([chord('g'), chord('h')])
    expect(parseShortcut('/')).toEqual([chord('/')])
    expect(parseShortcut('1')).toEqual([chord('1')])
    expect(parseShortcut('escape')).toEqual([chord('escape')])
    expect(parseShortcut('shift+mod+up')).toEqual([chord('up', { shift: true, mod: true })])
    expect(parseShortcut('mod+enter')).toEqual([chord('enter', { mod: true })])
    for (const wrong of ['', 'C', 'ctrl+k', 'cmd+k', 'shift+', 'g h j', 'mod+mod+k', 'f1', 'g  h', ' c', '+c', 'left']) {
      expect(() => parseShortcut(wrong), wrong).toThrow()
    }
  })

  it('writes them as a Mac does, and as Windows and Linux do', () => {
    expect(shortcutText('mod+k', true)).toEqual(['⌘K'])
    expect(shortcutText('mod+k', false)).toEqual(['Ctrl+K'])
    expect(shortcutText('shift+c', true)).toEqual(['⇧C'])
    expect(shortcutText('shift+c', false)).toEqual(['Shift+C'])
    expect(shortcutText('alt+shift+q', true)).toEqual(['⌥⇧Q'])
    expect(shortcutText('alt+shift+q', false)).toEqual(['Alt+Shift+Q'])
    expect(shortcutText('mod+shift+k', true), "a Mac's order: Option, Shift, Command").toEqual(['⇧⌘K'])
    expect(shortcutText('mod+alt+k', true)).toEqual(['⌥⌘K'])
    expect(shortcutText('mod+alt+shift+k', false)).toEqual(['Ctrl+Alt+Shift+K'])
    expect(shortcutText('g h', true)).toEqual(['G', 'H'])
    expect(shortcutText('/', false)).toEqual(['/'])
    expect(shortcutText('2', false)).toEqual(['2'])
    expect(shortcutText('escape', true)).toEqual(['Esc'])
    expect(shortcutText('shift+mod+up', true)).toEqual(['⇧⌘↑'])
    expect(shortcutText('shift+mod+down', false)).toEqual(['Ctrl+Shift+↓'])
    expect(shortcutText('mod+enter', true)).toEqual(['⌘↩'])
    expect(shortcutText('mod+enter', false)).toEqual(['Ctrl+Enter'])
  })

  it("names them for screen readers, all but two presses in a row, which ARIA can't say", () => {
    expect(ariaShortcuts(['mod+k', '/'], true)).toBe('Meta+K /')
    expect(ariaShortcuts(['mod+k', '/'], false)).toBe('Control+K /')
    expect(ariaShortcuts(['alt+shift+q'], false)).toBe('Alt+Shift+Q')
    expect(ariaShortcuts(['shift+c'], true)).toBe('Shift+C')
    expect(ariaShortcuts(['c'], false)).toBe('C')
    expect(ariaShortcuts(['escape'], false)).toBe('Escape')
    expect(ariaShortcuts(['shift+mod+up', 'shift+mod+down'], true)).toBe('Meta+Shift+ArrowUp Meta+Shift+ArrowDown')
    expect(ariaShortcuts(['mod+enter'], false)).toBe('Control+Enter')
    expect(ariaShortcuts(['g h'], false)).toBeUndefined()
  })

  it("takes the key the keyboard writes, or its US place when it writes another script or Option's characters", () => {
    expect(keyName(press('c', 'KeyC'))).toBe('c')
    expect(keyName(press('C', 'KeyC', { shiftKey: true }))).toBe('c')
    expect(keyName(press('a', 'KeyQ')), 'French AZERTY: the A key').toBe('a')
    expect(keyName(press('ؤ', 'KeyC')), 'Arabic').toBe('c')
    expect(keyName(press('ф', 'KeyA')), 'Russian').toBe('a')
    expect(keyName(press('١', 'Digit1')), 'Arabic-Indic digits').toBe('1')
    expect(keyName(press('ظ', 'Slash')), "Arabic's key where US has /").toBe('/')
    expect(keyName(press('Œ', 'KeyQ', { altKey: true, shiftKey: true })), 'Option and Shift on a Mac').toBe('q')
    expect(keyName(press('Dead', 'KeyE', { altKey: true })), 'Option-E waits for an accent').toBe('e')
    expect(keyName(press('/', 'Digit7', { shiftKey: true })), 'German: Shift-7').toBe('/')
    expect(keyName(press('-', 'Slash')), "German: the key where US has / writes '-'").toBeNull()
    expect(keyName(press('!', 'Digit1', { shiftKey: true }))).toBeNull()
    expect(keyName(press('7', 'Numpad7'))).toBe('7')
    expect(keyName(press('٧', 'Numpad7')), 'a keypad writing Arabic-Indic digits').toBe('7')
    expect(keyName(press('Escape', 'Escape'))).toBe('escape')
    for (const other of ['Shift', 'Meta', 'Enter', 'ArrowDown', 'Tab', ' ']) {
      expect(keyName(press(other, other)), other).toBeNull()
    }
  })

  it('needs exactly the modifiers named: Shift picks a capital, and Cmd on a Mac is Ctrl elsewhere', () => {
    const c = chord('c')
    expect(matches(c, press('c', 'KeyC'), false)).toBe(true)
    expect(matches(c, press('C', 'KeyC', { shiftKey: true }), false)).toBe(false)
    expect(matches(c, press('c', 'KeyC', { ctrlKey: true }), false), 'Ctrl-C copies').toBe(false)
    expect(matches(c, press('c', 'KeyC', { metaKey: true }), true), 'Cmd-C copies').toBe(false)
    expect(matches(c, press('c', 'KeyC', { ctrlKey: true }), true), "a Mac's Ctrl-C").toBe(false)
    expect(matches(c, press('c', 'KeyC', { metaKey: true }), false), 'the Windows key and C').toBe(false)
    expect(matches(c, press('ç', 'KeyC', { altKey: true }), true)).toBe(false)
    expect(matches(chord('c', { shift: true }), press('C', 'KeyC', { shiftKey: true }), false)).toBe(true)
    expect(matches(chord('c', { shift: true }), press('c', 'KeyC'), false)).toBe(false)

    const k = chord('k', { mod: true })
    expect(matches(k, press('k', 'KeyK', { metaKey: true }), true)).toBe(true)
    expect(matches(k, press('k', 'KeyK', { ctrlKey: true }), true), "a Mac's Ctrl-K cuts to the line's end").toBe(false)
    expect(matches(k, press('k', 'KeyK', { ctrlKey: true }), false)).toBe(true)
    expect(matches(k, press('k', 'KeyK', { metaKey: true }), false)).toBe(false)
    expect(matches(k, press('k', 'KeyK', { metaKey: true, ctrlKey: true }), true)).toBe(false)
    expect(matches(k, press('K', 'KeyK', { ctrlKey: true, shiftKey: true }), false)).toBe(false)

    const slash = chord('/')
    expect(matches(slash, press('/', 'Slash'), false)).toBe(true)
    expect(matches(slash, press('/', 'Digit7', { shiftKey: true }), false), 'German types / with Shift').toBe(true)
    expect(matches(slash, press('?', 'Slash', { shiftKey: true }), false)).toBe(false)
    expect(matches(chord('1'), press('١', 'Digit1'), false)).toBe(true)

    const q = chord('q', { alt: true, shift: true })
    expect(matches(q, press('Œ', 'KeyQ', { altKey: true, shiftKey: true }), true)).toBe(true)
    expect(matches(q, press('Q', 'KeyQ', { altKey: true, shiftKey: true }), false)).toBe(true)
    expect(matches(q, press('Q', 'KeyQ', { shiftKey: true }), false)).toBe(false)
    expect(matches(q, press('Q', 'KeyQ', { altKey: true, shiftKey: true, ctrlKey: true }), false)).toBe(false)
  })

  it('wait while the keyboard writes: in a text field, a list to pick from, or editable text', () => {
    for (const type of ['text', 'search', 'email', 'password', 'date', 'number', 'url']) {
      expect(writing({ tagName: 'INPUT', type }), type).toBe(true)
    }
    expect(writing({ tagName: 'TEXTAREA', type: 'textarea' })).toBe(true)
    expect(writing({ tagName: 'SELECT', type: 'select-one' }), 'letters pick its options').toBe(true)
    expect(writing({ tagName: 'DIV', isContentEditable: true })).toBe(true)
    const box = (role: string | null) => ({
      tagName: 'DIV',
      isContentEditable: false,
      getAttribute: (name: string) => (name === 'role' ? role : null),
    })
    expect(writing(box('textbox')), "a text box that can't be written in now, like a read-only field").toBe(true)
    expect(writing(box('button'))).toBe(false)
    expect(writing(box(null))).toBe(false)
    for (const type of ['checkbox', 'radio', 'button', 'submit', 'range', 'color', 'file']) {
      expect(writing({ tagName: 'INPUT', type }), type).toBe(false)
    }
    expect(writing({ tagName: 'BUTTON', type: 'button' })).toBe(false)
    expect(writing({ tagName: 'A', isContentEditable: false })).toBe(false)
    expect(writing({ tagName: 'BODY', isContentEditable: false })).toBe(false)
    expect(writing(null)).toBe(false)
  })

  describe('a table of them', () => {
    const table: [string, string][] = [
      ['home', 'g h'],
      ['assigned', 'g a'],
      ['new', 'c'],
      ['search', 'mod+k'],
      ['search', '/'],
    ]

    it('runs one press, or two in a row within a second and a half', () => {
      const keys = new Shortcuts(table, false)
      expect(keys.feed(press('c', 'KeyC'), 0)).toBe('new')
      expect(keys.feed(press('k', 'KeyK', { ctrlKey: true }), 10)).toBe('search')
      expect(keys.feed(press('/', 'Slash'), 20)).toBe('search')
      expect(keys.feed(press('g', 'KeyG'), 100)).toBe('pending')
      expect(keys.feed(press('h', 'KeyH'), 1600)).toBe('home')
      expect(keys.feed(press('h', 'KeyH'), 1700), 'H alone is nothing').toBeNull()
      expect(keys.feed(press('g', 'KeyG'), 2000)).toBe('pending')
      expect(keys.feed(press('a', 'KeyA'), 3501), 'too late').toBeNull()
    })

    it('takes a press that ends nothing as a first press, and waits through a modifier pressed alone', () => {
      const keys = new Shortcuts(table, false)
      expect(keys.feed(press('g', 'KeyG'), 0)).toBe('pending')
      expect(keys.feed(press('c', 'KeyC'), 10)).toBe('new')
      expect(keys.feed(press('g', 'KeyG'), 20)).toBe('pending')
      expect(keys.feed(press('g', 'KeyG'), 30)).toBe('pending')
      expect(keys.feed(press('h', 'KeyH'), 40)).toBe('home')
      expect(keys.feed(press('g', 'KeyG'), 50)).toBe('pending')
      expect(keys.feed(press('Shift', 'ShiftLeft', { shiftKey: true }), 60)).toBeNull()
      expect(keys.feed(press('a', 'KeyA'), 70)).toBe('assigned')
      expect(keys.feed(press('g', 'KeyG'), 80)).toBe('pending')
      keys.reset()
      expect(keys.feed(press('a', 'KeyA'), 90), 'forgotten').toBeNull()
    })

    it('refuses a shortcut that two actions share, or one that starts another', () => {
      expect(() => new Shortcuts([...table, ['other', 'c']], false)).toThrow()
      expect(() => new Shortcuts([...table, ['other', 'g a']], false)).toThrow()
      expect(() => new Shortcuts([...table, ['other', 'g']], false)).toThrow()
      expect(() => new Shortcuts([...table, ['other', 'c x']], false)).toThrow()
      expect(() => new Shortcuts([...table, ['other', 'shift+c']], false)).not.toThrow()
      expect(() => new Shortcuts([...table, ['other', 'shift+/']], false), 'German writes / with Shift').toThrow()
    })
  })
})
