import { baseKeymap } from 'prosemirror-commands'
import { history } from 'prosemirror-history'
import type { Node } from 'prosemirror-model'
import { EditorState, TextSelection, type Plugin, type Transaction } from 'prosemirror-state'
import { describe, expect, test } from 'vitest'
import { freshPage, readPage, schema } from './page-doc'
import { pageKeys, shortcuts } from './page-rules'

const N = schema.nodes
const M = schema.marks

/** Where the caret is, in what a test writes and what it is shown. */
const CARET = '‸'

/** A page of `markdown` being edited, the caret where `‸` is, or text chosen between two. */
function editing(markdown: string): { state: EditorState; rules: Plugin } {
  const rules = shortcuts()
  const doc = readPage(markdown)
  const marks: number[] = []
  doc.descendants((node, pos) => {
    if (!node.isText) return
    for (let i = node.text!.indexOf(CARET); i >= 0; i = node.text!.indexOf(CARET, i + 1)) marks.push(pos + i)
  })
  let state = EditorState.create({ doc, plugins: [rules, history()] })
  if (marks.length > 0) {
    const tr = state.tr
    for (const at of [...marks].reverse()) tr.delete(at, at + 1)
    const [anchor, head] = [marks[0]!, marks.length > 1 ? marks[1]! - 1 : marks[0]!]
    state = state.apply(tr.setSelection(TextSelection.create(tr.doc, anchor, head)).setMeta('addToHistory', false))
  }
  return { state, rules }
}

/** A page of one paragraph of `text` as typed (not read as Markdown), the caret at its end. */
function line(text: string): { state: EditorState; rules: Plugin } {
  const rules = shortcuts()
  const doc = schema.node('doc', null, [schema.node('paragraph', null, [schema.text(text)])])
  const state = EditorState.create({
    doc,
    plugins: [rules, history()],
    selection: TextSelection.create(doc, 1 + text.length),
  })
  return { state, rules }
}

/** The page's Markdown with the caret (or the chosen text's ends) as `‸`, marked as what is typed
 * there would be. */
function shown(state: EditorState): string {
  const { from, to, empty } = state.selection
  const tr = state.tr
  if (empty) tr.insertText(CARET)
  else tr.insertText(CARET, to, to).insertText(CARET, from, from)
  return freshPage(tr.doc)
}

/** Types `text` a letter at a time: what a rule makes of it, else the letter. */
function typed(page: { state: EditorState; rules: Plugin }, text: string): EditorState {
  for (const letter of text) {
    const view = {
      state: page.state,
      composing: false,
      dispatch(tr: Transaction) {
        this.state = this.state.apply(tr)
      },
    }
    const { from, to } = page.state.selection
    const input = page.rules.props.handleTextInput!
    const done = input.call(page.rules, view as never, from, to, letter, () =>
      page.state.tr.insertText(letter, from, to),
    )
    page.state = done ? view.state : page.state.apply(page.state.tr.insertText(letter))
  }
  return page.state
}

const KEYS = pageKeys(false)

/** Presses `key`: the page's own command, else a text box's, else the browser's (`null`). */
function pressed(page: { state: EditorState }, key: string): EditorState | null {
  let next: EditorState | null = null
  const dispatch = (tr: Transaction) => (next = page.state.apply(tr))
  const command = KEYS[key]
  const done = (command?.(page.state, dispatch) ?? false) || (baseKeymap[key]?.(page.state, dispatch) ?? false)
  if (!done) return null
  if (next !== null) page.state = next
  return page.state
}

/** `markdown` with `text` typed at the caret, shown. */
const typing = (markdown: string, text: string) => shown(typed(editing(markdown), text))

/** `markdown` after `key`, shown; null when the browser has the key. */
function pressing(markdown: string, ...keys: string[]): string | null {
  const page = editing(markdown)
  for (const key of keys) if (pressed(page, key) === null) return null
  return shown(page.state)
}

const blocks = (doc: Node) => doc.content.content.map((b) => b.type.name)

describe('Markdown typed at a block’s start', () => {
  test('makes headings, quotes, lists, numbered lists, checklists, code and rules', () => {
    expect(typing(CARET, '# ')).toBe(`# ${CARET}`)
    expect(typing(CARET, '### Title')).toBe(`### Title${CARET}`)
    expect(typing(CARET, '###### ')).toBe(`###### ${CARET}`)
    expect(typing(CARET, '> ')).toBe(`> ${CARET}`)
    expect(typing(CARET, '- ')).toBe(`- ${CARET}`)
    expect(typing(CARET, '* ')).toBe(`* ${CARET}`)
    expect(typing(CARET, '+ ')).toBe(`+ ${CARET}`)
    expect(typing(CARET, '1. ')).toBe(`1. ${CARET}`)
    expect(typing(CARET, '7) ')).toBe(`7) ${CARET}`)
    expect(typing(CARET, '[ ] ')).toBe(`- [ ] ${CARET}`)
    expect(typing(CARET, '[] ')).toBe(`- [ ] ${CARET}`)
    expect(typing(CARET, '[x] ')).toBe(`- [x] ${CARET}`)
    expect(typing(CARET, '[X] done')).toBe(`- [x] done${CARET}`)
    expect(typing(CARET, '``` ')).toBe('```\n' + CARET + '\n```')
    expect(typing(CARET, '```ts ')).toBe('```ts\n' + CARET + '\n```')
    const rule = typed(editing(CARET), '---')
    expect(blocks(rule.doc)).toEqual(['horizontal_rule', 'paragraph'])
    expect(rule.selection.$head.parent).toBe(rule.doc.child(1))
  })

  test('a block with text after the caret takes it along', () => {
    expect(typing(`${CARET}Title`, '## ')).toBe(`## ${CARET}Title`)
    expect(typing(`${CARET}item`, '- ')).toBe(`- ${CARET}item`)
    expect(typing(`${CARET}said`, '> ')).toBe(`> ${CARET}said`)
  })

  test('a list just before goes on, when its bullet or next number is the one typed', () => {
    expect(typing(`- a\n\n${CARET}`, '- ')).toBe(`- a\n- ${CARET}`)
    expect(typing(`* a\n\n${CARET}`, '- ')).toBe(`* a\n\n- ${CARET}`)
    expect(typing(`1. a\n\n${CARET}`, '2. ')).toBe(`1. a\n2. ${CARET}`)
    // Read back, two numbered lists side by side with the same `.` would be one.
    expect(typing(`1. a\n\n${CARET}`, '5. ')).toBe(`1. a\n\n5) ${CARET}`)
    expect(typing(`1. a\n\n${CARET}`, '2) ')).toBe(`1. a\n\n2) ${CARET}`)
    expect(typing(`- [ ] a\n\n${CARET}`, '[ ] ')).toBe(`- [ ] a\n- [ ] ${CARET}`)
    // A quote stays a quote of its own.
    expect(typing(`> a\n\n${CARET}`, '> ')).toBe(`> a\n\n> ${CARET}`)
  })

  test('a box goes at a list item’s start, once', () => {
    expect(typing(`- ${CARET}`, '[ ] ')).toBe(`- [ ] ${CARET}`)
    expect(typing(`- a\n- ${CARET}b`, '[x] ')).toBe(`- a\n- [x] ${CARET}b`)
    expect(typing(`1. ${CARET}`, '[ ] ')).toBe(`1. [ ] ${CARET}`)
    const twice = typed(editing(`- [ ] ${CARET}`), '[ ] ')
    expect(twice.doc.firstChild!.firstChild!.attrs.checked).toBe(false)
    expect(twice.doc.firstChild!.firstChild!.textContent).toBe('[ ] ')
  })

  test('nothing is made where it can’t be, or isn’t at the start, or in code', () => {
    expect(typed(editing(`a${CARET}`), '# ').doc.firstChild!.textContent).toBe('a# ')
    expect(typed(editing(`a${CARET}`), '---').doc.firstChild!.textContent).toBe('a---')
    expect(typed(editing(`${CARET}b`), '---').doc.firstChild!.textContent).toBe('---b')
    expect(typed(editing(CARET), '####### ').doc.firstChild!.type).toBe(N.paragraph)
    expect(typed(editing(CARET), '#x ').doc.firstChild!.type).toBe(N.paragraph)
    const code = typed(editing('```\n' + CARET + '\n```'), '# - > [ ] ')
    expect(code.doc.firstChild!.type).toBe(N.code_block)
    expect(code.doc.firstChild!.textContent).toBe('# - > [ ] ')
    const inCode = typed(editing(`\`a ${CARET}b\``), '# ')
    expect(inCode.doc.firstChild!.type).toBe(N.paragraph)
    // A table's cell holds a line of text.
    const cell = typed(editing(`| A |\n| --- |\n| ${CARET} |`), '# - [ ] ---')
    expect(blocks(cell.doc)).toEqual(['table'])
    expect(cell.doc.textContent).toBe('A# - [ ] ---')
  })
})

describe('Markdown typed around words', () => {
  test('makes bold, italic, struck-through text and code, and what is typed next is plain', () => {
    expect(typing(`Say ${CARET}`, '**bold** now')).toBe(`Say **bold** now${CARET}`)
    expect(typing(`Say ${CARET}`, '*it* now')).toBe(`Say *it* now${CARET}`)
    expect(typing(`Say ${CARET}`, '~~gone~~ now')).toBe(`Say ~~gone~~ now${CARET}`)
    expect(typing(`Say ${CARET}`, '`x = 1` now')).toBe(`Say \`x = 1\` now${CARET}`)
    expect(typing(`Say ${CARET}`, '**b**')).toBe(`Say **b**${CARET}`)
    const state = typed(editing(CARET), 'a*b*c')
    expect(state.doc.firstChild!.child(1).marks.map((m) => m.type)).toEqual([M.em])
    expect(state.doc.firstChild!.child(2).marks).toEqual([])
  })

  test('not where Markdown wouldn’t: spaces inside the markers, or in code', () => {
    const none = (text: string) => typed(editing(CARET), text).doc.firstChild!.childCount
    expect(none('2 * 3 * 4')).toBe(1)
    expect(none('** a**')).toBe(1)
    expect(none('**a **')).toBe(1)
    expect(none('~~ a~~')).toBe(1)
    expect(none('****')).toBe(1)
    expect(none('``')).toBe(1)
    const code = typed(editing(`\`a ${CARET}\``), '**x**')
    expect(code.doc.firstChild!.childCount).toBe(1)
    expect(code.doc.firstChild!.textContent).toBe('a **x**')
  })
})

describe('Backspace', () => {
  test('right after Markdown made something, takes it back to what was typed', () => {
    const list = editing(CARET)
    typed(list, '- ')
    pressed(list, 'Backspace')
    expect(list.state.doc.firstChild!.type).toBe(N.paragraph)
    expect(list.state.doc.firstChild!.textContent).toBe('- ')
    const bold = editing(CARET)
    typed(bold, '**a**')
    pressed(bold, 'Backspace')
    expect(bold.state.doc.firstChild!.textContent).toBe('**a**')
    expect(bold.state.doc.firstChild!.childCount).toBe(1)
  })

  test('at a block’s start makes it text again', () => {
    expect(pressing(`# ${CARET}Title`, 'Backspace')).toBe(`${CARET}Title`)
    expect(pressing('```js\n' + CARET + 'let a\n```', 'Backspace')).toBe(`${CARET}let a`)
    expect(pressing(`- a\n- ${CARET}b\n- c`, 'Backspace')).toBe(`- a\n\n${CARET}b\n\n- c`)
    expect(pressing(`- [x] ${CARET}done`, 'Backspace')).toBe(`${CARET}done`)
    expect(pressing(`> ${CARET}said\n>\n> more`, 'Backspace')).toBe(`${CARET}said\n\n> more`)
    // An item in an item's list stays under that item, as its text.
    expect(pressing(`- a\n  - ${CARET}b`, 'Backspace')).toBe(`- a\n\n  ${CARET}b`)
    // A heading in a list's item: first text, then out of the list.
    expect(pressing(`- # ${CARET}T`, 'Backspace')).toBe(`- ${CARET}T`)
    expect(pressing(`- # ${CARET}T`, 'Backspace', 'Backspace')).toBe(`${CARET}T`)
  })

  test('code’s lines become the text’s lines', () => {
    const page = editing('```\n' + CARET + 'a\nb\n```')
    pressed(page, 'Backspace')
    const block = page.state.doc.firstChild!
    expect(block.type).toBe(N.paragraph)
    expect(block.content.content.map((n) => n.type.name)).toEqual(['text', 'hard_break', 'text'])
  })

  test('elsewhere, letters are the browser’s to delete', () => {
    expect(pressing(`# Ti${CARET}tle`, 'Backspace')).toBeNull()
    expect(pressing(`a${CARET}`, 'Backspace')).toBeNull()
  })
})

describe('Return', () => {
  test('goes on with a list, a checklist’s new item unticked, the other keeping its box', () => {
    expect(pressing(`- a${CARET}`, 'Enter')).toBe(`- a\n- ${CARET}`)
    expect(pressing(`3. a${CARET}`, 'Enter')).toBe(`3. a\n4. ${CARET}`)
    expect(pressing(`- [x] a${CARET}`, 'Enter')).toBe(`- [x] a\n- [ ] ${CARET}`)
    expect(pressing(`- [x] a${CARET}b`, 'Enter')).toBe(`- [x] a\n- [ ] ${CARET}b`)
    // From an item's start: a new item before it, and the caret's keeps its box.
    expect(pressing(`- [x] ${CARET}a`, 'Enter')).toBe(`- [ ]\n- [x] ${CARET}a`)
    expect(pressing(`- [ ] ${CARET}a`, 'Enter')).toBe(`- [ ]\n- [ ] ${CARET}a`)
  })

  test('in an empty item, leaves the list, or goes out to the list around it', () => {
    expect(pressing(`- [ ] a\n- [ ] ${CARET}`, 'Enter')).toBe(`- [ ] a\n\n${CARET}`)
    expect(pressing(`- a\n- ${CARET}`, 'Enter')).toBe(`- a\n\n${CARET}`)
    expect(pressing(`- [x] a\n  - [x] b\n  - [x] ${CARET}`, 'Enter')).toBe(`- [x] a\n  - [x] b\n- [ ] ${CARET}`)
  })

  test('after ``` and a language, alone on a line, makes code', () => {
    const fenced = (text: string) => {
      const page = line(text)
      return pressed(page, 'Enter') === null ? null : shown(page.state)
    }
    expect(fenced('```js')).toBe('```js\n' + CARET + '\n```')
    expect(fenced('```')).toBe('```\n' + CARET + '\n```')
    expect(line('```js').state.doc.firstChild!.type).toBe(N.paragraph)
    // Not after other text, nor with a space in the language: a new line of text.
    for (const text of ['a ```js', '```js x', '``js']) {
      const page = line(text)
      pressed(page, 'Enter')
      expect(blocks(page.state.doc), text).toEqual(['paragraph', 'paragraph'])
    }
  })

  test('in code, starts a line of code; after a heading, text', () => {
    expect(pressing('```\na' + CARET + '\n```', 'Enter')).toBe('```\na\n' + CARET + '\n```')
    expect(pressing(`# T${CARET}`, 'Enter')).toBe(`# T\n\n${CARET}`)
  })

  test('with Shift, breaks the line, leaves code, and after a heading starts text', () => {
    const broken = editing(`a${CARET}b`)
    pressed(broken, 'Shift-Enter')
    expect(broken.state.doc.firstChild!.content.content.map((n) => n.type.name)).toEqual(['text', 'hard_break', 'text'])
    expect(pressing('```\na' + CARET + '\n```', 'Shift-Enter')).toBe('```\na\n```\n\n' + CARET)
    expect(pressing(`# T${CARET}`, 'Shift-Enter')).toBe(`# T\n\n${CARET}`)
    expect(pressing(`- a${CARET}`, 'Shift-Enter')).not.toBe(`- a\n- ${CARET}`)
  })
})

describe('Tab and Shift-Tab', () => {
  test('move a list’s item in under the one before it, and back out', () => {
    expect(pressing(`- a\n- ${CARET}b`, 'Tab')).toBe(`- a\n  - ${CARET}b`)
    expect(pressing(`- a\n  - ${CARET}b`, 'Shift-Tab')).toBe(`- a\n- ${CARET}b`)
    expect(pressing(`- [ ] a\n- [x] ${CARET}b`, 'Tab')).toBe(`- [ ] a\n  - [x] ${CARET}b`)
  })

  test('keep the first item and a list’s own items where they are, in the editor', () => {
    expect(pressing(`- ${CARET}a`, 'Tab')).toBe(`- ${CARET}a`)
    expect(pressing(`- ${CARET}a`, 'Shift-Tab')).toBe(`- ${CARET}a`)
  })

  test('outside lists, are the browser’s, so the keyboard can leave the editor', () => {
    expect(pressing(`a${CARET}`, 'Tab')).toBeNull()
    expect(pressing(`a${CARET}`, 'Shift-Tab')).toBeNull()
  })
})

describe('the keys of a text box', () => {
  test('bold and italic the chosen text, and leave underline out', () => {
    expect(pressing(`a ${CARET}bc${CARET} d`, 'Mod-b')).toBe(`a ${CARET}**bc${CARET}** d`)
    expect(pressing(`a ${CARET}bc${CARET} d`, 'Mod-i')).toBe(`a ${CARET}*bc${CARET}* d`)
    expect(pressing(`a ${CARET}bc${CARET} d`, 'Mod-u')).toBe(`a ${CARET}bc${CARET} d`)
    // Bold where some was: all of it, then none (as Notion's).
    expect(pressing(`a ${CARET}**b**c${CARET} d`, 'Mod-b')).toBe(`a ${CARET}**bc${CARET}** d`)
    expect(pressing(`a ${CARET}**b**c${CARET} d`, 'Mod-b', 'Mod-b')).toBe(`a ${CARET}bc${CARET} d`)
  })

  test('Undo takes back what was typed, Redo brings it back', () => {
    const page = editing(`a${CARET}`)
    typed(page, 'bc')
    pressed(page, 'Mod-z')
    expect(shown(page.state)).toBe(`a${CARET}`)
    pressed(page, 'Mod-y')
    expect(shown(page.state)).toBe(`abc${CARET}`)
    pressed(page, 'Mod-z')
    pressed(page, 'Shift-Mod-z')
    expect(shown(page.state)).toBe(`abc${CARET}`)
    expect(pageKeys(true)['Mod-y']).toBeUndefined()
  })
})

describe('Notion’s keys', () => {
  test('strike the chosen text through, or make it code', () => {
    expect(pressing(`a ${CARET}bc${CARET} d`, 'Shift-Mod-s')).toBe(`a ${CARET}~~bc${CARET}~~ d`)
    expect(pressing(`a ${CARET}bc${CARET} d`, 'Mod-e')).toBe(`a ${CARET}\`bc${CARET}\` d`)
    expect(pressing('```\nx' + CARET + '\n```', 'Mod-e'), 'not in code').toBeNull()
  })

  test('tick a checklist’s box with Cmd-Return', () => {
    expect(pressing(`- [ ] a${CARET}`, 'Mod-Enter')).toBe(`- [x] a${CARET}`)
    expect(pressing(`- [x] a${CARET}`, 'Mod-Enter')).toBe(`- [ ] a${CARET}`)
    expect(pressing(`- a${CARET}`, 'Mod-Enter'), 'no box').toBeNull()
  })

  test('move the block the caret is in up and down, and stay at the start and end', () => {
    expect(pressing(`A\n\nB${CARET}`, 'Shift-Mod-ArrowUp')).toBe(`B${CARET}\n\nA`)
    expect(pressing(`- a\n- b${CARET}\n- c`, 'Shift-Mod-ArrowDown')).toBe(`- a\n- c\n- b${CARET}`)
    expect(pressing(`A${CARET}\n\nB`, 'Shift-Mod-ArrowUp'), 'the first').toBe(`A${CARET}\n\nB`)
    expect(pressing(`- a\n- b${CARET}`, 'Shift-Mod-ArrowDown'), 'a list’s last').toBe(`- a\n- b${CARET}`)
  })

  test('go from cell to cell in a table: Tab and Shift-Tab along, Return and Shift-Return down and up', () => {
    const table = `| A | B${CARET} |\n| --- | --- |\n| c | d |`
    expect(pressing(table, 'Tab')).toBe(`| A | B |\n| --- | --- |\n| c${CARET} | d |`)
    expect(pressing(table, 'Shift-Tab')).toBe(`| A${CARET} | B |\n| --- | --- |\n| c | d |`)
    expect(pressing(table, 'Enter')).toBe(`| A | B |\n| --- | --- |\n| c | d${CARET} |`)
    expect(pressing(table, 'Enter', 'Shift-Enter'), 'no line break in a cell').toBe(table)
    expect(pressing(table, 'Mod-Enter'), 'a row under it').toBe(`| A | B |\n| --- | --- |\n|  | ${CARET} |\n| c | d |`)
    // In a table in a list's item, the table's keys (not the item's, which Tab would move in).
    expect(pressing(`- One\n\n- Ink\n\n  | A${CARET} |\n  | --- |`, 'Tab')).toBe(
      `- One\n\n- Ink\n\n  | A |\n  | --- |\n  | ${CARET} |`,
    )
    expect(pressing(`- [ ] Ink\n\n  | A${CARET} |\n  | --- |`, 'Mod-Enter'), 'not the box').toBe(
      `- [ ] Ink\n\n  | A |\n  | --- |\n  | ${CARET} |`,
    )
  })

  test('duplicate the block the caret is in with Cmd-D, the caret at the copy’s start', () => {
    expect(pressing(`A\n\nB${CARET} *em*\n\nC`, 'Mod-d')).toBe(`A\n\nB *em*\n\n${CARET}B *em*\n\nC`)
    expect(pressing(`- [x] a${CARET}\n- [ ] b`, 'Mod-d')).toBe(`- [x] a\n- [x] ${CARET}a\n- [ ] b`)
  })
})
