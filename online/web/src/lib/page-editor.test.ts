import type { Node } from 'prosemirror-model'
import { EditorState, NodeSelection, TextSelection } from 'prosemirror-state'
import { CellSelection, TableMap, tableEditing } from 'prosemirror-tables'
import { describe, expect, test } from 'vitest'
import { canonical, freshPage, readPage, schema, writePage } from './page-doc'
import {
  acted,
  blockInfo,
  caretInto,
  copiedText,
  filesInserted,
  markdownPasted,
  mentionWritten,
  moves,
  oneLine,
  pastedSlice,
  replacing,
  tablePasted,
  typingAt,
} from './page-editor'

const N = schema.nodes
const M = schema.marks

const MAYA = '0b0e9a52-6f1c-4d9c-9a51-1f8f2c1d1a01'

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

/** The page's Markdown with the caret (or the chosen text's ends) as `‸`, outside any mark. */
function shown(state: EditorState): string {
  const { from, to, empty } = state.selection
  const tr = state.tr
  const caret = () => schema.text(CARET)
  if (empty) tr.insert(from, caret())
  else tr.insert(to, caret()).insert(from, caret())
  return freshPage(tr.doc)
}

/** What copying the chosen text puts on the clipboard as text. */
const copied = (markdown: string) => copiedText(editing(markdown).selection.content())

describe('copying', () => {
  test('a part of a block’s text is its text, in Markdown', () => {
    expect(copied('Some ‸**bold** and _it‸alic_ text')).toBe('**bold** and *it*')
    expect(copied('# A ‸heading‸ here'), 'without the heading’s marks').toBe('heading')
    expect(copied('- an ‸item‸'), 'nor the list’s').toBe('item')
    expect(copied('a literal ‸# sign‸'), 'read back as it shows').toBe('\\# sign')
    expect(copied(`Ask ‸@[Maya Chen](user:${MAYA})‸ now`)).toBe(`@[Maya Chen](user:${MAYA})`)
  })

  test('code’s text is as it is', () => {
    expect(copied('```\nconst ‸a = b * c‸;\n```')).toBe('a = b * c')
  })

  test('blocks are written as the page writes them', () => {
    expect(copied('First ‸one.\n\nSecond‸ one.')).toBe('one.\n\nSecond')
    expect(copied('- o‸ne\n- tw‸o\n- three')).toBe('- ne\n- tw')
    expect(copied('> ‸A quote\n\nAfter‸')).toBe('> A quote\n\nAfter')
    expect(copied('1. ‸one\n2. two‸')).toBe('1. one\n2. two')
    // A block chosen whole: a rule.
    const rule = readPage('Above\n\n---\n\nBelow')
    expect(copiedText(NodeSelection.create(rule, 7).content())).toBe('---')
  })

  test('cells chosen in a table are a table of them, its first row its header’s', () => {
    const doc = readPage('| A | B |\n| --- | ---: |\n| c | d |\n| e | f |')
    const map = TableMap.get(doc.firstChild!)
    const cells = (from: number, to: number) =>
      copiedText(CellSelection.create(doc, 1 + map.map[from]!, 1 + map.map[to]!).content())
    expect(cells(2, 5)).toBe('| c | d |\n| --- | ---: |\n| e | f |')
    expect(cells(1, 5), 'a column').toBe('| B |\n| ---: |\n| d |\n| f |')
    expect(cells(3, 3), 'one cell').toBe('| d |\n| ---: |')
    expect(cells(0, 5), 'all of them').toBe('| A | B |\n| --- | ---: |\n| c | d |\n| e | f |')
  })

  test('reads back as what was chosen, whatever was', () => {
    const pages = [
      '# Plan\n\nSome **bold** text, `code` and [a link](https://example.com).\n\n- one\n- [x] two\n  - three',
      '> Quote\n> > nested\n\n1. a\n2. b\n\n```js\nlet x = 1\n```\n\n---\n\nEnd *here*.',
      `مرحبا @[Maya Chen](user:${MAYA}) **عن** الخطة\n\n| A | B |\n| - | - |\n| ج | d |`,
    ]
    let checked = 0
    for (const page of pages) {
      const doc = readPage(page)
      for (let from = 0; from <= doc.content.size; from += 2) {
        for (let to = from; to <= doc.content.size; to += 5) {
          const selection = TextSelection.between(doc.resolve(from), doc.resolve(to))
          const slice = selection.content()
          if (slice.size === 0) continue
          const text = copiedText(slice)
          const { $from, $to } = selection
          const block = $from.parent === $to.parent && $from.parent.isTextblock ? $from.parent : null
          const label = `${page.slice(0, 12)} ${from}-${to}`
          if (block?.type === N.code_block) {
            expect(text, label).toBe(block.textBetween($from.parentOffset, $to.parentOffset))
          } else {
            const chosen =
              block === null
                ? N.doc.create(null, slice.content)
                : N.doc.create(null, N.paragraph.create(null, block.cut($from.parentOffset, $to.parentOffset).content))
            expect(json(canonical(readPage(text))), label).toEqual(json(canonical(chosen)))
          }
          checked++
        }
      }
    }
    expect(checked).toBeGreaterThan(400)
  })
})

function json(doc: Node): unknown {
  return doc.toJSON()
}

describe('pasting', () => {
  const pasted = (into: string, text: string) => {
    const state = editing(into)
    return shown(state.apply(state.tr.replaceSelection(pastedSlice(text))))
  }

  test('Markdown is read as Markdown', () => {
    expect(pasted('Start ‸ end', '**bold** and `code`')).toBe('Start **bold** and `code`‸ end')
    expect(pasted('‸', '- one\n- two')).toBe('- one\n- two‸')
    expect(pasted('‸', '# Title\n\nText')).toBe('# Title\n\nText‸')
    expect(pasted('Ask ‸', `@[Maya Chen](user:${MAYA}) now`)).toBe(`Ask @[Maya Chen](user:${MAYA}) now‸`)
  })

  test('what is pasted is written afresh', () => {
    const state = editing('Before\n\n‸')
    const after = state.apply(state.tr.replaceSelection(pastedSlice('Title\n=====\n\n*   one')))
    expect(writePage(after.doc)).toBe('Before\n\n# Title\n\n* one')
  })

  test('in a table’s cell, what is pasted goes in as a line, as a cell holds; cells copied go over its cells', () => {
    const inCell = (into: string, text: string) => {
      const state = editing(into)
      const table = tablePasted(state, pastedSlice(text))
      if (table === null || table.cells) return table
      return shown(state.apply(state.tr.replaceSelection(table.slice)))
    }
    const table = (cell: string) => `| ${cell} | B |\n| --- | --- |\n| c | d |`
    expect(inCell(table('A‸'), 'one\n\ntwo')).toBe(table('Aone two‸'))
    expect(inCell(table('A‸'), '- **one**\n- two'), 'marks kept').toBe(table('A**one** two‸'))
    expect(inCell(table('‸'), '```\nls -l\ncd ..\n```'), 'code’s lines').toBe(table('ls -l cd ..‸'))
    expect(inCell(table('A‸'), 'line  \nbreak'), 'a line break').toBe(table('Aline break‸'))
    expect(inCell(table('A‸'), `> Ask\n\n@[Maya Chen](user:${MAYA})`), 'a mention').toBe(
      table(`AAsk @[Maya Chen](user:${MAYA})‸`),
    )
    expect(inCell(table('A‸'), '# Title')).toBe(table('ATitle‸'))
    expect(inCell(table('A‸'), '| x | y |\n| - | - |\n| 1 | 2 |')).toMatchObject({ cells: true })
    expect(inCell(`Before‸\n\n${table('A')}`, 'one\n\ntwo'), 'not in a cell').toBeNull()
    expect(inCell(`${table('A‸')}\n\nAfter‸`, 'x'), 'past its cell').toBeNull()
    // Cells chosen: each of them takes the line.
    const state = editing(table('A'))
    const map = TableMap.get(state.doc.firstChild!)
    const chosen = state.apply(state.tr.setSelection(CellSelection.create(state.doc, 1 + map.map[0]!, 1 + map.map[3]!)))
    const pasted = tablePasted(chosen, pastedSlice('one\n\ntwo'))!
    expect(pasted.cells).toBe(true)
    expect(pasted.slice.content.textBetween(0, pasted.slice.content.size)).toBe('one two')
    expect(oneLine(pastedSlice('one\n\n\n\n---\n\ntwo')).content.textBetween(0, 7), 'nothing for a rule').toBe(
      'one two',
    )
    const code = oneLine(pastedSlice('```\nls -l\ncd ..\n```')).content
    expect(code.textBetween(0, code.size), 'code’s lines on one line').toBe('ls -l cd ..')
  })

  test('HTML with no formatting of its own whose text reads as more than text is taken as Markdown', () => {
    const code =
      '<meta charset="utf-8"><div style="color: #ccc; white-space: pre;"><div><span style="color: #569cd6;">#</span>' +
      '<span> Title</span></div><div><span>- item</span></div></div>'
    expect(markdownPasted(code, '# Title\n- item')).toBe(true)
    expect(markdownPasted(code, 'Just words.'), 'plain text').toBe(false)
    expect(markdownPasted('<p>Text with <strong>bold</strong></p>', '# Not this')).toBe(false)
    expect(markdownPasted('<ul><li>One</li></ul>', '- One')).toBe(false)
    expect(markdownPasted('<div data-pm-slice="1 1 []"><p>From an editor</p></div>', '**x**')).toBe(false)
    expect(markdownPasted('<div data-pm-slice="0 0 []">**x**</div>', '**x**'), 'from an editor').toBe(false)
    expect(markdownPasted('<meta charset="utf-8"><b>**x**</b>', '**x**'), 'bold').toBe(false)
    expect(markdownPasted('', '# Title'), 'no HTML: the editor reads the text itself').toBe(false)
  })
})

describe('text replaced other than by typing', () => {
  test('keeps the caret in what stayed the same', () => {
    const state = editing('One.\n\nTwo‸ words.')
    const tr = replacing(state, 'One more.\n\nTwo words.')!
    expect(shown(state.apply(tr))).toBe('One more.\n\nTwo‸ words.')
    const before = editing('One.\n\nTwo‸ words.')
    expect(shown(before.apply(replacing(before, 'One.\n\nTwo words, more.')!))).toBe('One.\n\nTwo‸ words, more.')
    // In what changed: where that starts.
    const inside = editing('Some wo‸rds.')
    expect(shown(inside.apply(replacing(inside, 'Some other text.')!))).toBe('Some ‸other text.')
  })

  test('is not the person’s change, nor something Undo takes back, and is written as the text it was', () => {
    const state = editing('Old‸')
    const text = '*  item\n\n\n\nPara  \n'
    const tr = replacing(state, text)!
    expect(tr.getMeta('addToHistory')).toBe(false)
    expect(tr.getMeta('page-replaced')).toBe(true)
    expect(writePage(state.apply(tr).doc)).toBe(text)
    expect(replacing(state.apply(tr), text), 'the same text: nothing to do').toBeNull()
  })

  test('maps positions by what the texts start and end with alike', () => {
    const a = readPage('abc')
    expect(moves(a, readPage('abXc')).map(3, -1)).toBe(3)
    expect(moves(a, readPage('abXc')).map(4, -1)).toBe(5)
    expect(moves(a, readPage('abc')).map(4, -1)).toBe(4)
    // Overlapping: a letter typed again where the same letter was.
    const aa = readPage('aa')
    const map = moves(aa, readPage('aaa'))
    expect([map.map(1), map.map(3, -1), map.map(3, 1)]).toEqual([1, 3, 4])
  })
})

describe('what @ is offered', () => {
  test('the text of the caret’s block up to it, a mention and a line break one place each', () => {
    const text = (text: string, start: number) => ({ text, start, cell: false })
    expect(typingAt(editing('Ask @ma‸'))).toEqual(text('Ask @ma', 1))
    expect(typingAt(editing(`@[Maya Chen](user:${MAYA}) and @o‸`))).toEqual(text('￼ and @o', 1))
    expect(typingAt(editing('Line one\\\nAsk @o‸'))).toEqual(text('Line one\nAsk @o', 1))
    expect(typingAt(editing('- item @x‸'))).toEqual(text('item @x', 3))
    expect(typingAt(editing('First\n\nSecond @‸ line'))).toEqual(text('Second @', 8))
    expect(typingAt(editing('| A |\n|---|\n| b @x‸ |')), 'in a table’s cell').toEqual({
      text: 'b @x',
      start: 11,
      cell: true,
    })
  })

  test('nothing in code, nor while text is chosen', () => {
    expect(typingAt(editing('```\n@ma‸\n```'))).toBeNull()
    expect(typingAt(editing('`co@m‸a`'))).toBeNull()
    expect(typingAt(editing('Ask ‸@ma‸'))).toBeNull()
  })

  test('picked, writes a person or a page as a mention, a work item by its id, and a space', () => {
    const person = { kind: 'user', id: MAYA, label: 'Maya Chen' } as const
    const state = editing('Ask @ma‸ now')
    expect(shown(state.apply(mentionWritten(state, 5, person)!))).toBe(`Ask @[Maya Chen](user:${MAYA}) ‸ now`)
    expect(shown(state.apply(mentionWritten(state, 5, { text: '@WEB-12' })!))).toBe('Ask @WEB-12 ‸ now')
    const page = { kind: 'doc', id: MAYA, label: 'Plan [v2]' } as const
    expect(shown(state.apply(mentionWritten(state, 5, page)!))).toBe(`Ask @[Plan v2](doc:${MAYA}) ‸ now`)
  })

  test('with the marks the @ had, a mention without a link’s or code’s', () => {
    const bold = editing('**Ask @ma‸**')
    const after = bold.apply(mentionWritten(bold, 5, { kind: 'user', id: MAYA, label: 'Maya Chen' })!)
    const mention = after.doc.firstChild!.child(1)
    expect(mention.type).toBe(N.mention)
    expect(mention.marks.map((m) => m.type)).toEqual([M.strong])
    expect(after.doc.firstChild!.child(2).marks.map((m) => m.type)).toEqual([M.strong])
    const linked = editing('[see @ma‸ here](https://example.com)')
    const written = linked.apply(mentionWritten(linked, 5, { kind: 'user', id: MAYA, label: 'Maya Chen' })!)
    expect(written.doc.firstChild!.child(1).marks).toEqual([])
  })

  test('only over what was typed after the @ in the caret’s block', () => {
    const state = editing('First\n\nAsk @ma‸')
    expect(mentionWritten(state, 3, { text: '@WEB-1' }), 'from another block').toBeNull()
    expect(mentionWritten(state, 20, { text: '@WEB-1' }), 'after the caret').toBeNull()
    const chosen = editing('Ask ‸@ma‸')
    expect(mentionWritten(chosen, 5, { text: '@WEB-1' }), 'text chosen').toBeNull()
  })
})

describe('a block’s menu', () => {
  test('says what kind the block is, whether it has lines to turn, and where it is', () => {
    const state = editing('# Plan\n\n- [ ] ink\n- [x] paper\n\n---\n\n> Note\n\n| A |\n|---|\n| b |')
    const info = (pos: number) => blockInfo(state, pos)
    expect(info(0)).toEqual({ kind: 'h1', turnable: true, first: true, last: false, table: null })
    expect(info(6), 'a list is its items: none starts there').toBeNull()
    expect(info(7)).toEqual({ kind: 'checklist', turnable: true, first: true, last: false, table: null })
    expect(info(8), 'its text').toBeNull()
    expect(info(14)).toEqual({ kind: 'checklist', turnable: true, first: false, last: true, table: null })
    expect(info(24)).toEqual({ kind: null, turnable: false, first: false, last: false, table: null })
    expect(info(25)).toEqual({ kind: 'quote', turnable: true, first: false, last: false, table: null })
    // A table's: the cell it is for (the caret's, else its first) and how many rows and columns it has.
    const table = { row: 0, column: 0, rows: 2, columns: 1 }
    expect(info(33)).toEqual({ kind: null, turnable: false, first: false, last: true, table })
    const inCell = editing('# Plan\n\n| A | B |\n|---|---|\n| b | c‸ |')
    expect(blockInfo(inCell, 6)?.table).toEqual({ row: 1, column: 1, rows: 2, columns: 2 })
  })

  test('does what it was asked to the block, from the caret put in it', () => {
    const page = 'A‸\n\n- one\n- two\n\nB'
    const doing = (what: Parameters<typeof acted>[2], pos: number) => {
      let state = editing(page)
      const into = caretInto(state, pos)
      if (into !== null) state = state.apply(into)
      const tr = acted(state, pos, what)
      return tr === null ? null : shown(state.apply(tr))
    }
    expect(doing('duplicate', 4)).toBe('A\n\n- one\n- ‸one\n- two\n\nB')
    expect(doing('down', 4)).toBe('A\n\n- two\n- one‸\n\nB')
    expect(doing('up', 4), 'the first of its list').toBeNull()
    expect(doing('delete', 11)).toBe('A\n\n- one\n\n‸B')
    expect(doing('h2', 4)).toBe('A\n\n## one‸\n\n- two\n\nB')
    expect(doing('text', 0), 'what it is already').toBeNull()
    expect(doing('quote', 19)).toBe('A\n\n- one\n- two\n\n> B‸')
    // A table's menu, opened with the caret elsewhere, is for its first cell, and does it there (as
    // the editor has it: a whole table chosen is all its cells chosen, the last one's menu).
    const plain = editing('A‸\n\n| B | C |\n| --- | --- |\n| d | e |')
    let table = EditorState.create({ doc: plain.doc, selection: plain.selection, plugins: [tableEditing()] })
    table = table.apply(caretInto(table, 3)!)
    expect(shown(table.apply(acted(table, 3, 'row-below')!))).toBe('A\n\n| B | C |\n| --- | --- |\n| ‸ |  |\n| d | e |')
  })

  test('puts the caret in the block when it is elsewhere: its first line’s end, or the block chosen', () => {
    const state = editing('A‸\n\n> one\n> two\n\n---')
    expect(caretInto(state, 0), 'already there').toBeNull()
    expect(shown(state.apply(caretInto(state, 3)!))).toBe('A\n\n> one\n> two‸\n\n---')
    const rule = state.apply(caretInto(state, 3 + state.doc.child(1).nodeSize)!)
    expect(rule.selection).toBeInstanceOf(NodeSelection)
    expect((rule.selection as NodeSelection).node.type).toBe(N.horizontal_rule)
    const table = editing('A‸\n\n| B | C |\n| --- | --- |\n| d | e |')
    expect(shown(table.apply(caretInto(table, 3)!)), 'a table’s first cell').toBe(
      'A\n\n| B‸ | C |\n| --- | --- |\n| d | e |',
    )
  })
})

describe('files put in the text', () => {
  const ID = '6f1c2d3e-0000-4000-8000-000000000001'
  const put = (markdown: string, kind: 'image' | 'file') =>
    shown(editing(markdown).apply(filesInserted(editing(markdown), [{ kind, id: ID, label: 'a.png' }])!))
  test('a file where the caret is; an image on a line of its own, unless its block is empty', () => {
    expect(put('See ‸ here', 'file')).toBe(`See @[a.png](file:${ID}) ‸ here`)
    expect(put('See ‸ here', 'image')).toBe(`See  here\n\n@[a.png](image:${ID}) ‸`)
    expect(put('A\n\n‸', 'image')).toBe(`A\n\n@[a.png](image:${ID}) ‸`)
    expect(put('```\ncode‸\n```', 'file')).toBe(`\`\`\`\ncode\n\`\`\`\n\n@[a.png](file:${ID}) ‸`)
    expect(filesInserted(editing('A‸'), [])).toBeNull()
  })
})
