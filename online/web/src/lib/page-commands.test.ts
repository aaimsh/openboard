import { EditorState, NodeSelection, TextSelection, type Command, type Transaction } from 'prosemirror-state'
import { CellSelection, TableMap, tableEditing } from 'prosemirror-tables'
import { describe, expect, test } from 'vitest'
import {
  added,
  blockAround,
  blockAt,
  cellDown,
  cellOf,
  chosenBlock,
  chosenMarks,
  deletedBlock,
  dropBeside,
  dropped,
  duplicated,
  everywhere,
  kindOf,
  linesOf,
  linked,
  markKey,
  menuCell,
  movedBlock,
  nextCell,
  rowBelow,
  slashed,
  tableActed,
  tableShapes,
  tick,
  ticked,
  toggled,
  turnedInto,
  type Block,
  type TableAction,
} from './page-commands'
import { freshPage, readPage, schema, writePage } from './page-doc'
import { slashQuery, type KindId } from './page-menus'

const N = schema.nodes
const M = schema.marks
const RAFA = '3f2a0000-0000-4000-8000-00000000000a'

/** Where the caret is, in what a test writes and what it is shown. */
const CARET = '‸'

/** A page of `markdown` being edited, the caret where `‸` is, or text chosen between two. */
function editing(markdown: string): EditorState {
  const doc = readPage(markdown)
  const marks: number[] = []
  doc.descendants((node, pos) => {
    if (!node.isText) return
    for (let i = node.text!.indexOf(CARET); i >= 0; i = node.text!.indexOf(CARET, i + 1)) marks.push(pos + i)
  })
  const state = EditorState.create({ doc })
  if (marks.length === 0) return state
  const tr = state.tr
  for (const at of [...marks].reverse()) tr.delete(at, at + 1)
  const [anchor, head] = [marks[0]!, marks.length > 1 ? marks[1]! - 1 : marks[0]!]
  return state.apply(tr.setSelection(TextSelection.create(tr.doc, anchor, head)))
}

/** The page's Markdown with the caret (or the chosen text's ends) as `‸`. */
function shown(state: EditorState): string {
  const { from, to, empty } = state.selection
  const tr = state.tr
  if (state.selection instanceof TextSelection) {
    if (empty) tr.insertText(CARET)
    else tr.insertText(CARET, to, to).insertText(CARET, from, from)
  }
  return freshPage(tr.doc)
}

function after(state: EditorState, tr: Transaction | null): string | null {
  return tr === null ? null : shown(state.apply(tr))
}

/** `/` and what follows it typed before the caret in `markdown`, and `kind` picked. */
function slash(markdown: string, kind: KindId): string | null {
  const state = editing(markdown)
  const $head = state.selection.$head
  const typed = slashQuery($head.parent.textBetween(0, $head.parentOffset, undefined, '￼'))!
  return after(state, slashed(state, $head.start() + typed.at, kind))
}

/** Where the `n`th block of `kind` starts (a list item, a paragraph...). */
function nth(state: EditorState, type: string, n = 0): number {
  const found: number[] = []
  state.doc.descendants((node, pos) => {
    if (node.type.name === type) found.push(pos)
    return true
  })
  return found[n]!
}

describe('picking a kind on /', () => {
  test('makes the line text, a heading or code, out of the lists and quotes around it', () => {
    expect(slash('/‸', 'h1')).toBe('# ‸')
    expect(slash('Plan /head‸', 'h2')).toBe('## Plan ‸')
    expect(slash('Plan /h3‸ for ink', 'h3')).toBe('### Plan ‸ for ink')
    expect(slash('# Title /t‸', 'text')).toBe('Title ‸')
    expect(slash('Ink /co‸', 'code')).toBe('```\nInk ‸\n```')
    expect(slash('- one\n- two /h‸\n- three', 'h3')).toBe('- one\n\n### two ‸\n\n- three')
    expect(slash('- one\n- two /t‸', 'text')).toBe('- one\n\ntwo ‸')
    expect(slash('- one\n  - two /t‸', 'text'), 'out of both lists').toBe('- one\n\ntwo ‸')
    expect(slash('> one\n>\n> two /t‸', 'text')).toBe('> one\n\ntwo ‸')
    expect(slash('> Quoted /h1‸', 'h1')).toBe('# Quoted ‸')
    expect(slash('> - [ ] Boxed /t‸', 'text'), 'out of a list in a quote').toBe('Boxed ‸')
  })

  test('keeps a line’s text whole: a heading’s line breaks as spaces, code’s mentions as their text', () => {
    expect(slash('one  \ntwo /h‸', 'h1')).toBe('# one two ‸')
    expect(slash(`Ask @[Rafa](user:${RAFA}) /c‸`, 'code')).toBe('```\nAsk @Rafa ‸\n```')
  })

  test('makes a quote of the line, out of its lists, unless it is in one', () => {
    expect(slash('Ink /q‸', 'quote')).toBe('> Ink ‸')
    expect(slash('> Ink /q‸', 'quote')).toBe('> Ink ‸')
    expect(slash('- one\n- two /q‸', 'quote')).toBe('- one\n\n> two ‸')
  })

  test('makes a list of the line, going on a list of that kind beside it', () => {
    expect(slash('Ink /b‸', 'bullets')).toBe('- Ink ‸')
    expect(slash('Ink /n‸', 'numbers')).toBe('1. Ink ‸')
    expect(slash('Ink /check‸', 'checklist')).toBe('- [ ] Ink ‸')
    expect(slash('## Ink /b‸', 'bullets'), 'a list’s line is text').toBe('- Ink ‸')
    expect(slash('- one\n\nInk /b‸', 'bullets')).toBe('- one\n- Ink ‸')
    expect(slash('1. one\n\nInk /n‸\n\n1. three', 'numbers')).toBe('1. one\n2. Ink ‸\n3. three')
    expect(slash('> Ink /b‸', 'bullets'), 'in its quote').toBe('> - Ink ‸')
  })

  test('makes a list’s item that kind, parting the list around it when the list’s kind changes', () => {
    expect(slash('- one\n- two /n‸\n- three', 'numbers')).toBe('- one\n\n1. two ‸\n\n- three')
    expect(slash('- one\n- two /check‸', 'checklist')).toBe('- one\n- [ ] two ‸')
    expect(slash('- [x] one\n- [ ] two /b‸', 'bullets')).toBe('- [x] one\n- two ‸')
    expect(slash('1. one\n2. two /check‸', 'checklist')).toBe('1. one\n\n- [ ] two ‸')
    expect(slash('1. one /b‸\n2. two', 'bullets')).toBe('- one ‸\n\n1. two')
    expect(slash('- one\n- two /b‸', 'bullets'), 'as it was').toBe('- one\n- two ‸')
    expect(slash('- one\n  - two /n‸\n  - three', 'numbers'), 'in its own list').toBe('- one\n  1. two ‸\n  - three')
  })

  test('puts a divider in the line’s place when it is empty, else after its block; a line after it', () => {
    expect(slash('One\n\n/d‸', 'rule')).toBe('One\n\n---\n\n‸')
    expect(slash('- one\n- /d‸', 'rule')).toBe('- one\n\n---\n\n‸')
    expect(slash('Ink /d‸\n\nNext', 'rule')).toBe('Ink\n\n---\n\n‸\n\nNext')
    expect(slash('- one /d‸\n- two', 'rule')).toBe('- one\n- two\n\n---\n\n‸')
  })

  test('puts a table in the line’s place when it is empty, else after its block; the caret in its first cell', () => {
    const table = '| ‸ |  |  |\n| --- | --- | --- |\n|  |  |  |\n|  |  |  |'
    expect(slash('/t‸', 'table')).toBe(table)
    expect(slash('One\n\n/tab‸\n\nTwo', 'table')).toBe(`One\n\n${table}\n\nTwo`)
    expect(slash('Plan /tab‸\n\nTwo', 'table'), 'the line kept').toBe(`Plan\n\n${table}\n\nTwo`)
    expect(slash('- one\n- /tab‸\n- three', 'table'), 'out of its list').toBe(`- one\n\n${table}\n\n- three`)
    expect(slash('- one /tab‸\n- two', 'table'), 'after the list').toBe(`- one\n- two\n\n${table}`)
    expect(slash('> Ink /tab‸', 'table'), 'after the quote').toBe(`> Ink\n\n${table}`)
    // A line after it when it ends the page, to write on after it (not written while empty).
    const last = editing('One\n\n/t‸')
    const made = last.apply(slashed(last, last.selection.$head.start(), 'table')!).doc
    expect(made.childCount).toBe(3)
    expect(made.lastChild!.type).toBe(N.paragraph)
    const middle = editing('/t‸\n\nTwo')
    expect(middle.apply(slashed(middle, 1, 'table')!).doc.childCount, 'none before a block').toBe(2)
  })

  test('writes @ for a mention, for what @ offers', () => {
    expect(slash('Ask /m‸', 'mention')).toBe('Ask @‸')
  })

  test('does nothing in a table’s cell, or with the caret before the /', () => {
    expect(slash('| a | b |\n| --- | --- |\n| /h‸ | c |', 'h1')).toBeNull()
    const state = editing('Ink /h‸')
    expect(slashed(state, state.selection.head + 1, 'h1')).toBeNull()
    expect(slashed(state, state.selection.$head.start() - 1, 'h1'), 'before its line').toBeNull()
  })
})

describe('a block’s menu', () => {
  test('knows each block: a list’s items, and the page’s other blocks', () => {
    const state = editing('Intro\n\n> a\n>\n> b‸\n\n- one\n  - two\n\n---')
    expect(chosenBlock(state)!.node.type.name).toBe('blockquote')
    expect(blockAround(state.doc.resolve(nth(state, 'list_item', 1) + 2))!.node.textContent).toBe('two')
    expect(blockAround(state.doc.resolve(nth(state, 'list_item', 0) + 2))!.node.textContent).toBe('onetwo')
    expect(blockAt(state.doc, nth(state, 'list_item', 1))!.node.textContent).toBe('two')
    expect(blockAt(state.doc, nth(state, 'paragraph', 1)), 'a quote’s line is part of the quote').toBeNull()
    expect(blockAt(state.doc, nth(state, 'bullet_list')), 'a list is its items').toBeNull()
    const rule = nth(state, 'horizontal_rule')
    const chosen = state.apply(state.tr.setSelection(NodeSelection.create(state.doc, rule)))
    expect(chosenBlock(chosen)).toEqual({ pos: rule, node: state.doc.nodeAt(rule) })
  })

  test('names a block’s kind', () => {
    const state = editing('Text\n\n## Two\n\n#### Four\n\n```\nx\n```\n\n> q\n\n- a\n\n1. b\n\n- [ ] c\n\n---')
    const kinds = state.doc.content.content.map((node, i) => {
      let pos = 0
      for (let j = 0; j < i; j++) pos += state.doc.child(j).nodeSize
      const block = node.type.name.endsWith('_list') ? { pos: pos + 1, node: node.firstChild! } : { pos, node }
      return kindOf(state.doc, block)
    })
    expect(kinds).toEqual(['text', 'h2', null, 'code', 'quote', 'bullets', 'numbers', 'checklist', null])
  })

  test('turns a list item’s first line, or all of a quote’s, into another kind', () => {
    const state = editing('- one\n  - two\n\n> a\n>\n> b\n\n---')
    const item = blockAt(state.doc, nth(state, 'list_item'))!
    expect(state.doc.textBetween(linesOf(item)!.from, linesOf(item)!.to)).toBe('one')
    const quote = blockAt(state.doc, nth(state, 'blockquote'))!
    expect(state.doc.textBetween(linesOf(quote)!.from, linesOf(quote)!.to, '|')).toBe('a|b')
    expect(linesOf(blockAt(state.doc, nth(state, 'horizontal_rule'))!)).toBeNull()
  })

  test('turns a block into another kind, the caret staying where it was', () => {
    const turned = (markdown: string, type: string, n: number, kind: KindId) => {
      const state = editing(markdown)
      return after(state, turnedInto(state, nth(state, type, n), kind))
    }
    expect(turned('One\n\nTwo‸', 'paragraph', 0, 'h1')).toBe('# One\n\nTwo‸')
    expect(turned('> a\n>\n> b‸', 'blockquote', 0, 'text')).toBe('a\n\nb‸')
    expect(turned('- a\n- b\n- c‸', 'list_item', 1, 'numbers')).toBe('- a\n\n1. b\n\n- c‸')
    expect(turned('- a\n\n1. b\n\n- c‸', 'list_item', 1, 'bullets'), 'back as one list').toBe('- a\n- b\n- c‸')
    expect(turned('A‸\n\n---', 'horizontal_rule', 0, 'h1'), 'a divider').toBeNull()
    expect(turned('A‸', 'paragraph', 0, 'text'), 'that kind already').toBeNull()
    expect(turned('# A‸', 'heading', 0, 'h1')).toBeNull()
    expect(turned('A‸', 'paragraph', 0, 'rule'), 'only / puts a divider in').toBeNull()
  })

  test('adds a line after a block (or before it) with / typed, for the block menu', () => {
    const add = (markdown: string, type: string, n: number, before = false) => {
      const state = editing(markdown)
      return after(state, added(state, nth(state, type, n), before))
    }
    expect(add('A‸\n\nB', 'paragraph', 0)).toBe('A\n\n/‸\n\nB')
    expect(add('A‸\n\nB', 'paragraph', 1, true)).toBe('A\n\n/‸\n\nB')
    expect(add('# A‸', 'heading', 0, true)).toBe('/‸\n\n# A')
    expect(add('- a‸\n- b', 'list_item', 0)).toBe('- a\n- /‸\n- b')
    expect(add('- [x] a‸', 'list_item', 0), 'a checklist’s, unticked').toBe('- [x] a\n- [ ] /‸')
    expect(add('1. a‸', 'list_item', 0)).toBe('1. a\n2. /‸')
    expect(add('A\n\n&nbsp;\n\nB‸', 'paragraph', 1), 'an empty line takes it').toBe('A\n\n/‸\n\nB')
    const state = editing('A‸')
    expect(added(state, 1), 'not a block’s start').toBeNull()
  })

  test('duplicates a block after it, its text as it was written', () => {
    const state = editing('Some *em*‸\n\nB')
    const tr = duplicated(state, 0)!
    expect(shown(state.apply(tr))).toBe('Some *em*\n\n‸Some *em*\n\nB')
    expect(writePage(state.apply(tr).doc)).toBe('Some *em*\n\nSome *em*\n\nB')
    const list = editing('* a\n* b')
    expect(writePage(list.apply(duplicated(list, nth(list, 'list_item'))!).doc)).toBe('* a\n* a\n* b')
    expect(duplicated(state, 2), 'not a block’s start').toBeNull()
  })

  test('moves a block up or down among its list’s items or the page’s blocks, the caret with it', () => {
    const state = editing('A\n\nB‸\n\nC')
    const b = nth(state, 'paragraph', 1)
    expect(after(state, movedBlock(state, b, -1))).toBe('B‸\n\nA\n\nC')
    expect(after(state, movedBlock(state, b, 1))).toBe('A\n\nC\n\nB‸')
    expect(movedBlock(state, nth(state, 'paragraph', 0), -1), 'the first').toBeNull()
    expect(movedBlock(state, nth(state, 'paragraph', 2), 1), 'the last').toBeNull()
    expect(after(state, movedBlock(state, nth(state, 'paragraph', 0), 1)), 'the caret elsewhere').toBe('B\n\n‸A\n\nC')
    const list = editing('- a\n- [x] b‸\n- c')
    expect(after(list, movedBlock(list, nth(list, 'list_item', 1), -1))).toBe('- [x] b‸\n- a\n- c')
    // Blocks keep their text as written.
    const written = editing('* x\n\nSome *em*')
    const moved = written.apply(movedBlock(written, nth(written, 'paragraph', 1), -1)!)
    expect(writePage(moved.doc)).toBe('Some *em*\n\n* x\n')
  })

  test('deletes a block, and what holds only it; the caret to the block after it', () => {
    const state = editing('A\n\nB‸\n\nC')
    expect(after(state, deletedBlock(state, nth(state, 'paragraph', 1)))).toBe('A\n\n‸C')
    const only = editing('A‸')
    expect(after(only, deletedBlock(only, 0))).toBe('‸')
    const list = editing('Intro\n\n- a‸')
    expect(after(list, deletedBlock(list, nth(list, 'list_item')))).toBe('Intro‸')
    const nested = editing('- a\n  - b‸')
    expect(after(nested, deletedBlock(nested, nth(nested, 'list_item', 1)))).toBe('- a‸')
    const elsewhere = editing('A‸\n\nB')
    expect(after(elsewhere, deletedBlock(elsewhere, nth(elsewhere, 'paragraph', 1)))).toBe('A‸')
    expect(deletedBlock(state, 1), 'not a block’s start').toBeNull()
  })
})

describe('a block dragged by its grip', () => {
  /** A block of the page by its place (from 0), or the `n`th node of a type (a list's item). */
  type Which = number | [string, number]
  const at = (state: EditorState, which: Which) => {
    if (typeof which !== 'number') return nth(state, which[0], which[1])
    let pos = 0
    for (let i = 0; i < which; i++) pos += state.doc.child(i).nodeSize
    return pos
  }
  /** The block `dragged` is, let go over `over` (inside it), after its middle or not. */
  const drag = (markdown: string, dragged: Which, over: Which, late: boolean) => {
    const state = editing(markdown)
    const block = blockAt(state.doc, at(state, dragged))!
    const beside = dropBeside(state.doc, block, blockAround(state.doc.resolve(at(state, over) + 1))!)
    return beside === null ? null : after(state, dropped(state, block, beside, late))
  }

  test('goes among the page’s blocks, beside the one it is let go over, the caret at its start', () => {
    expect(drag('A‸\n\nB\n\nC', 0, 2, true)).toBe('B\n\nC\n\n‸A')
    expect(drag('A‸\n\nB\n\nC', 2, 0, false)).toBe('‸C\n\nA\n\nB')
    expect(drag('A\n\n- x\n- y\n\nB‸', 2, ['list_item', 1], false), 'over a list’s item: beside the list').toBe(
      'A\n\n‸B\n\n- x\n- y',
    )
    expect(drag('> q\n\nA‸', 1, ['paragraph', 0], false), 'over a quote’s line: beside the quote').toBe('‸A\n\n> q')
    expect(drag('A\n\n---\n\nB‸', 1, 2, true), 'a divider, chosen').toBe('A\n\nB\n\n---')
  })

  test('a list’s item goes among a list’s items, or in a list of its own among the page’s blocks', () => {
    expect(drag('- a\n- b\n- c', ['list_item', 0], ['list_item', 2], true)).toBe('- b\n- c\n- ‸a')
    expect(drag('- a\n- b\n\n1. one\n2. two', ['list_item', 1], ['list_item', 2], true), 'into another list').toBe(
      '- a\n\n1. one\n2. ‸b\n3. two',
    )
    expect(drag('Intro\n\n- a\n- b\n\nEnd', ['list_item', 1], 2, true)).toBe('Intro\n\n- a\n\nEnd\n\n- ‸b')
    expect(drag('- [x] done\n\nText', ['list_item', 0], 1, true), 'its box with it').toBe('Text\n\n- [x] ‸done')
    expect(drag('3. c\n4. d\n\nP', ['list_item', 1], 1, true), 'numbered from 1').toBe('3. c\n\nP\n\n1. ‸d')
    expect(drag('- a\n  - b\n- c', ['list_item', 2], ['list_item', 1], true), 'into a list in an item').toBe(
      '- a\n  - b\n  - ‸c',
    )
  })

  test('takes what held only it away, and joins a list of its kind beside where it goes', () => {
    expect(drag('A\n\n- x\n\nB', ['list_item', 0], 2, true)).toBe('A\n\nB\n\n- ‸x')
    expect(drag('- a\n\nMid\n\n- b', ['list_item', 1], 1, false)).toBe('- a\n- ‸b\n\nMid')
    expect(drag('Mid\n\n- b\n\n1. one', ['list_item', 0], 0, false), 'not one of another kind').toBe(
      '- ‸b\n\nMid\n\n1. one',
    )
    expect(drag('> - q\n\nA', ['list_item', 0], 1, true), 'its quote too').toBe('A\n\n- ‸q')
  })

  test('stays where it is let go over itself, what it holds, or its own place', () => {
    expect(drag('- a\n  - b', ['list_item', 0], ['list_item', 1], true), 'what it holds').toBeNull()
    expect(drag('A\n\nB', 0, 0, true), 'itself').toBeNull()
    const state = editing('A\n\nB\n\nC')
    const [a, b, c] = [0, 1, 2].map((n) => blockAt(state.doc, at(state, n))!) as [Block, Block, Block]
    expect(dropped(state, b, a, true), 'after the block before it').toBeNull()
    expect(dropped(state, b, c, false), 'before the block after it').toBeNull()
    expect(writePage(state.apply(dropped(state, b, c, true)!).doc), 'each as written').toBe('A\n\nC\n\nB\n')
  })
})

describe('a table’s rows and columns', () => {
  /** What `what` makes of the first table in `markdown`, by the cell the caret is in. */
  function acted(markdown: string, what: TableAction): string | null {
    const state = editing(markdown)
    return after(state, tableActed(state, nth(state, 'table'), what))
  }

  /** Each row's cells: header or not, and lined up how. */
  function cells(state: EditorState): string[][] {
    const rows: string[][] = []
    state.doc.descendants((node) => {
      if (node.type === N.table_row) rows.push([])
      else if (node.type === N.table_header || node.type === N.table_cell) {
        rows.at(-1)!.push(`${node.type === N.table_header ? 'th' : 'td'} ${String(node.attrs.align)}`)
      }
      return !node.isTextblock
    })
    return rows
  }

  const table = '| A | B |\n| --- | ---: |\n| c‸ | d |'

  test('knows the cell the caret is in, and the cell a table’s menu is for', () => {
    const state = editing(`Ink\n\n${table}`)
    expect(cellOf(state)).toEqual({ table: 5, row: 1, column: 0 })
    expect(menuCell(state, 5)).toEqual({ table: 5, row: 1, column: 0 })
    expect(cellOf(editing('Ink‸'))).toBeNull()
    expect(menuCell(editing(`Ink‸\n\n${table.replace('‸', '')}`), 5), 'its first, from elsewhere').toEqual({
      table: 5,
      row: 0,
      column: 0,
    })
  })

  test('adds a row or a column beside the caret’s cell, the caret in the new one', () => {
    expect(acted(table, 'row-above')).toBe('| A | B |\n| --- | ---: |\n| ‸ |  |\n| c | d |')
    expect(acted(table, 'row-below')).toBe('| A | B |\n| --- | ---: |\n| c | d |\n| ‸ |  |')
    expect(acted(table, 'column-before')).toBe('|  | A | B |\n| --- | --- | ---: |\n| ‸ | c | d |')
    expect(acted(table, 'column-after')).toBe('| A |  | B |\n| --- | --- | ---: |\n| c | ‸ | d |')
    expect(acted(`Ink‸\n\n${table.replace('‸', '')}`, 'row-below'), 'by its first cell').toBe(
      'Ink\n\n| A | B |\n| --- | ---: |\n| ‸ |  |\n| c | d |',
    )
  })

  test('deletes the caret’s row or column, the caret to the cell in its place; not a table’s only one', () => {
    expect(acted('| A | B |\n| --- | ---: |\n| c‸ | d |\n| e | f |', 'delete-row')).toBe(
      '| A | B |\n| --- | ---: |\n| e‸ | f |',
    )
    expect(acted(table, 'delete-row'), 'the last row: the one over it').toBe('| A‸ | B |\n| --- | ---: |')
    expect(acted(table, 'delete-column')).toBe('| B |\n| ---: |\n| d‸ |')
    expect(acted('| A |\n| --- |\n| b‸ |', 'delete-column'), 'the last column: the table stays').toBeNull()
    expect(acted('| A‸ | B |\n| --- | --- |', 'delete-row'), 'the only row').toBeNull()
    expect(tableActed(editing('Ink‸'), 0, 'row-below'), 'no table').toBeNull()
  })

  test('keeps the first row the header’s, and each column lined up as the first of its cells that is', () => {
    const state = editing('| A‸ | B |\n| :---: | --- |\n| c | d |')
    const over = state.apply(tableActed(state, 0, 'row-above')!)
    expect(shown(over)).toBe('| ‸ |  |\n| :---: | --- |\n| A | B |\n| c | d |')
    expect(cells(over)).toEqual([
      ['th center', 'th null'],
      ['td center', 'td null'],
      ['td center', 'td null'],
    ])
    const gone = state.apply(tableActed(state, 0, 'delete-row')!)
    expect(shown(gone)).toBe('| c‸ | d |\n| :---: | --- |')
    expect(cells(gone)).toEqual([['th center', 'th null']])
    const wider = state.apply(tableActed(state, 0, 'column-before')!)
    expect(cells(wider)[1], 'a new column as it is').toEqual(['td null', 'td center', 'td null'])
  })

  test('goes from cell to cell with Tab and Shift-Tab, to the end of a cell’s text; Tab adds a row after the last', () => {
    const keys = (markdown: string, ...commands: Command[]) => {
      let state = editing(markdown)
      for (const command of commands) expect(command(state, (tr) => (state = state.apply(tr)))).toBe(true)
      return shown(state)
    }
    const two = '| A‸ | B |\n| --- | --- |\n| c | d |'
    expect(keys(two, nextCell(1))).toBe('| A | B‸ |\n| --- | --- |\n| c | d |')
    expect(keys(two, nextCell(1), nextCell(1)), 'to the next row').toBe('| A | B |\n| --- | --- |\n| c‸ | d |')
    expect(keys(two, nextCell(1), nextCell(1), nextCell(1), nextCell(1)), 'a row after the last').toBe(
      '| A | B |\n| --- | --- |\n| c | d |\n| ‸ |  |',
    )
    expect(keys('| A | B |\n| --- | --- |\n| c‸ | d |', nextCell(-1))).toBe('| A | B‸ |\n| --- | --- |\n| c | d |')
    expect(keys(two, nextCell(-1)), 'none before the first').toBe(two)
    expect(nextCell(1)(editing('Ink‸')), 'not in a table').toBe(false)
  })

  test('goes down a column with Return, a row added under the last, and up with Shift-Return', () => {
    const keys = (markdown: string, ...commands: Command[]) => {
      let state = editing(markdown)
      for (const command of commands) expect(command(state, (tr) => (state = state.apply(tr)))).toBe(true)
      return shown(state)
    }
    const two = '| A | B‸ |\n| --- | --- |\n| c | d |'
    expect(keys(two, cellDown(1))).toBe('| A | B |\n| --- | --- |\n| c | d‸ |')
    expect(keys(two, cellDown(1), cellDown(1)), 'a row under the last').toBe(
      '| A | B |\n| --- | --- |\n| c | d |\n|  | ‸ |',
    )
    expect(keys('| A | B |\n| --- | --- |\n| c | d‸ |', cellDown(-1))).toBe(two)
    expect(keys(two, cellDown(-1)), 'none over the header’s: it stays').toBe(two)
    expect(keys(two, rowBelow), 'Cmd-Return: a row under it').toBe('| A | B |\n| --- | --- |\n|  | ‸ |\n| c | d |')
    expect(cellDown(1)(editing('Ink‸')), 'not in a table').toBe(false)
    expect(rowBelow(editing('Ink‸'))).toBe(false)
  })

  test('keeps a table changed by anything else as Markdown has it, a pasted one too', () => {
    const state = EditorState.create({ doc: readPage('Ink\n\n| A | B |\n| --- | --- |'), plugins: [tableShapes()] })
    const cell = (text: string, align: string | null = null) =>
      N.table_cell.create({ align }, N.paragraph.create(null, schema.text(text)))
    const pasted = N.table.create(null, [
      N.table_row.create(null, [cell('a'), cell('b')]),
      N.table_row.create(null, [cell('c', 'right'), cell('d')]),
    ])
    const kept = state.doc.child(1)
    const next = state.apply(state.tr.insert(state.doc.content.size, pasted))
    expect(cells(next)).toEqual([
      ['th null', 'th null'],
      ['th right', 'th null'],
      ['td right', 'td null'],
    ])
    expect(next.doc.child(1), 'a table not changed, as it was').toBe(kept)
    expect(freshPage(next.doc)).toBe('Ink\n\n| A | B |\n| --- | --- |\n\n| a | b |\n| ---: | --- |\n| c | d |')
  })

  test('keeps a table in a list’s item as Markdown has it too', () => {
    const state = EditorState.create({
      doc: readPage('- Ink\n\n  | A | B |\n  | --- | ---: |\n  | c | d |'),
      plugins: [tableShapes()],
    })
    // Its header's first cell made a plain one, as any change might.
    const header = nth(state, 'table_header')
    const next = state.apply(state.tr.setNodeMarkup(header, N.table_cell))
    expect(cells(next)).toEqual([
      ['th null', 'th right'],
      ['td null', 'td right'],
    ])
  })

  test('is for the last of the cells chosen, where the mouse let go', () => {
    const state = editing('| A | B |\n| --- | --- |\n| c | d |')
    const map = TableMap.get(state.doc.firstChild!)
    const chosen = state.apply(state.tr.setSelection(CellSelection.create(state.doc, 1 + map.map[0]!, 1 + map.map[3]!)))
    expect(cellOf(chosen)).toEqual({ table: 0, row: 1, column: 1 })
    expect(after(chosen, tableActed(chosen, 0, 'row-below'))).toBe('| A | B |\n| --- | --- |\n| c | d |\n|  | ‸ |')
  })

  test('leaves a table whose rows differ in length to prosemirror-tables to even out, and keeps it then', () => {
    const plugins = [tableShapes(), tableEditing()]
    const state = EditorState.create({ doc: readPage('| a | b |\n| --- | ---: |\n| c | d |'), plugins })
    const table = state.doc.firstChild!
    // A cell more in the second row (as pasting a table into a cell the editor's own way would).
    const end = 1 + table.child(0).nodeSize + table.child(1).nodeSize - 1
    const more = N.table_header.create(null, N.paragraph.create(null, schema.text('e')))
    const next = state.apply(state.tr.insert(end, more))
    // prosemirror-tables puts the cell the first row lacks before its cells.
    expect(freshPage(next.doc)).toBe('|  | a | b |\n| --- | ---: | ---: |\n| c | d | e |')
    expect(cells(next)).toEqual([
      ['th null', 'th right', 'th right'],
      ['td null', 'td right', 'td right'],
    ])
  })
})

describe('a checklist’s box', () => {
  test('is ticked and unticked, by a click or Cmd-Return', () => {
    const state = editing('- [ ] a‸\n- [x] b\n- c')
    expect(after(state, ticked(state, nth(state, 'list_item', 0)))).toBe('- [x] a‸\n- [x] b\n- c')
    expect(after(state, ticked(state, nth(state, 'list_item', 1)))).toBe('- [ ] a‸\n- [ ] b\n- c')
    expect(ticked(state, nth(state, 'list_item', 2)), 'no box').toBeNull()
    let next: EditorState | null = null
    expect(tick(state, (tr) => (next = state.apply(tr)))).toBe(true)
    expect(shown(next!)).toBe('- [x] a‸\n- [x] b\n- c')
    expect(tick(editing('- c‸'))).toBe(false)
    expect(tick(editing('c‸'))).toBe(false)
  })
})

describe('the chosen text’s marks', () => {
  test('marks it all, or unmarks it where it all is', () => {
    const state = editing('Some ‸ink‸ here')
    const bold = state.apply(toggled(state, 'strong')!)
    expect(shown(bold)).toBe('Some ‸**ink‸** here')
    expect(shown(bold.apply(toggled(bold, 'strong')!))).toBe('Some ‸ink‸ here')
    const part = editing('Some **i‸nk** here ‸now')
    expect(everywhere(part, M.strong)).toBe(false)
    expect(shown(part.apply(toggled(part, 'strong')!))).toBe('Some **i‸nk here** ‸now')
    expect(everywhere(editing('Some **i‸nk**‸ here'), M.strong), 'all bold').toBe(true)
    expect(shown(state.apply(toggled(state, 'strike')!))).toBe('Some ‸~~ink‸~~ here')
    expect(shown(state.apply(toggled(state, 'em')!))).toBe('Some ‸*ink‸* here')
    expect(shown(state.apply(toggled(state, 'code')!))).toBe('Some ‸`ink‸` here')
    expect(toggled(editing('Some ink‸'), 'strong'), 'nothing chosen').toBeNull()
  })

  test('leaves spaces at its edges and mentions out of code, which would make a mention text', () => {
    const spaced = editing('Some‸ ink ‸here')
    expect(everywhere(spaced.apply(toggled(spaced, 'strong')!), M.strong)).toBe(true)
    const mention = editing(`‸Ask @[Rafa](user:${RAFA})‸`)
    const coded = mention.apply(toggled(mention, 'code')!)
    expect(freshPage(coded.doc)).toBe(`\`Ask\` @[Rafa](user:${RAFA})`)
    expect(everywhere(coded, M.code), 'the mention can’t have it').toBe(true)
    const bold = mention.apply(toggled(mention, 'strong')!)
    expect(freshPage(bold.doc)).toBe(`**Ask @[Rafa](user:${RAFA})**`)
  })

  test('says what the bar shows: the marks on all of it, its one link', () => {
    expect(chosenMarks(editing('Some ink‸'))).toBeNull()
    expect(chosenMarks(editing('```\n‸code‸\n```')), 'code has none').toBeNull()
    expect(chosenMarks(editing('**Some ‸*ink*‸**'))).toEqual({
      strong: true,
      em: true,
      strike: false,
      code: false,
      link: null,
    })
    expect(chosenMarks(editing('[‸Some ink‸](https://ink.example)'))!.link).toBe('https://ink.example')
    expect(chosenMarks(editing('[‸Some](https://ink.example) ink‸'))!.link, 'not all of it').toBeNull()
    expect(chosenMarks(editing('[‸Some](https://a.example) [ink](https://b.example)‸'))!.link).toBeNull()
  })

  test('links it to an address the page shows, mentions aside, or unlinks it', () => {
    const state = editing(`Some ‸ink and @[Rafa](user:${RAFA})‸`)
    const linkedState = state.apply(linked(state, 'https://ink.example')!)
    expect(freshPage(linkedState.doc)).toBe(`Some [ink and](https://ink.example) @[Rafa](user:${RAFA})`)
    expect(chosenMarks(linkedState)!.link).toBe('https://ink.example')
    expect(freshPage(linkedState.apply(linked(linkedState, null)!).doc)).toBe(`Some ink and @[Rafa](user:${RAFA})`)
    expect(linked(state, 'ftp://ink.example'), 'not shown as a link').toBeNull()
    expect(linked(state, `user:${RAFA}`), 'a mention’s').toBeNull()
    expect(linked(editing('Some ink‸'), 'https://ink.example'), 'nothing chosen').toBeNull()
  })

  test('marks what is typed next with a caret, by its key', () => {
    const state = editing('Some ink‸')
    let next: EditorState | null = null
    expect(markKey('strong')(state, (tr) => (next = state.apply(tr)))).toBe(true)
    expect(next!.storedMarks?.map((m) => m.type.name)).toEqual(['strong'])
    const typed = next!.apply(next!.tr.insertText('s'))
    expect(freshPage(typed.doc)).toBe('Some ink**s**')
    expect(markKey('code')(editing('```\nx‸\n```')), 'not in code').toBe(false)
  })
})
