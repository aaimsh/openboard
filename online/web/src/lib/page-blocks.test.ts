import { setBlockType, wrapIn } from 'prosemirror-commands'
import type { Node } from 'prosemirror-model'
import { liftListItem, sinkListItem, wrapInList } from 'prosemirror-schema-list'
import { EditorState, TextSelection, type Command, type Transaction } from 'prosemirror-state'
import { canJoin, canSplit } from 'prosemirror-transform'
import type { DecorationSet } from 'prosemirror-view'
import { describe, expect, test } from 'vitest'
import { renderMarkdown, type Reader } from './markdown'
import { blocks, blocksAfter, blocksOf, blocksRead, directionOf, placeholder, refsIn, work } from './page-blocks'
import { readPage, schema } from './page-doc'

const N = schema.nodes

const reader: Reader = {
  origin: 'https://board.example.com',
  taskLink: () => null,
  person: () => null,
  task: () => null,
  page: () => null,
}

const MAYA = '0b0e9a52-6f1c-4d9c-9a51-1f8f2c1d1a01'

/** A reader who sees every work item, each titled `title`. */
function knowing(title = 'Title'): Reader {
  return {
    ...reader,
    taskLink: (ref) => `?item=${ref}`,
    task: (key, number) => ({
      ref: `${key}-${number}`,
      title: `${title} ${key}-${number}`,
      kind: 'task',
      done: false,
      href: `?item=${key}-${number}`,
    }),
  }
}

/** The tags the formatted page gives a direction, in order, with theirs (`-` for none). */
function readDirections(markdown: string): string[] {
  const html = renderMarkdown(markdown, reader)
  const out: string[] = []
  for (const tag of html.matchAll(/<(p|h[1-6]|blockquote|ul|ol|li|table|th|td)(\s[^>]*)?>/g)) {
    out.push(`${tag[1]}:${/\sdir="([a-z]+)"/.exec(tag[2] ?? '')?.[1] ?? '-'}`)
  }
  return out
}

const TAGS: Record<string, string> = {
  paragraph: 'p',
  blockquote: 'blockquote',
  bullet_list: 'ul',
  ordered_list: 'ol',
  list_item: 'li',
  table: 'table',
  table_header: 'th',
  table_cell: 'td',
}

/** The same, as the editor draws the document read from `markdown` (the formatted page draws a
 * tight list's paragraphs, and a table cell's, as their text alone). */
function editorDirections(markdown: string): string[] {
  const doc = readPage(markdown)
  const out: string[] = []
  doc.descendants((node, pos, parent) => {
    const tag = node.type === N.heading ? `h${String(node.attrs.level)}` : TAGS[node.type.name]
    const hidden =
      node.type === N.paragraph &&
      ((parent?.type === N.list_item && tightAround(doc, pos)) ||
        parent?.type === N.table_cell ||
        parent?.type === N.table_header)
    if (tag !== undefined && !hidden) out.push(`${tag}:${directionOf(node) ?? '-'}`)
    return !node.isTextblock
  })
  return out
}

function tightAround(doc: Node, pos: number): boolean {
  const $pos = doc.resolve(pos)
  return $pos.node($pos.depth - 1).attrs.tight === true
}

/** The decorations of a set, comparable. */
function listed(set: DecorationSet): string[] {
  const what = (spec: Record<string, unknown>) =>
    spec.box !== undefined ? `box=${String(spec.box)}` : `ref=${String(spec.ref)} ${String(spec.look ?? spec.key)}`
  return set
    .find()
    .map((d) => `${d.from}-${d.to} ${what(d.spec as Record<string, unknown>)}`)
    .sort()
}

describe('each block’s direction', () => {
  const pages = [
    'كتابة',
    'Writing',
    '١٢',
    '## ملخص',
    '> اقتباس\n>\n> quote',
    '- البند\n- item',
    '- [x] كتابة\n- [ ] Writing',
    '1. ١٢\n2. English',
    '| A | ب |\n| - | - |\n| ج | d |',
    '@WEB-12 مرحبا',
    'WEB-12 مرحبا',
    'a@WEB-12 مرحبا',
    '**@WEB-12** مرحبا',
    '`code` مرحبا',
    '`@WEB-12` مرحبا',
    '[link](https://example.com) مرحبا',
    '[@WEB-12](https://example.com) مرحبا',
    `@[Maya](user:${MAYA}) مرحبا`,
    `@[مايا](user:${MAYA}) hello`,
    '```\nكود\n```\n\nEnglish',
    '> ```\n> كود\n> ```\n> English',
    '- ١\n\n  نص',
    '- English\n  - عربي',
    '- ١\n  - عربي\n- English',
    'English\nعربي',
    '١\\\nعربي',
    '# ١٢ @WEB-1\n\nنص',
    '---\n\n- [ ] \n- [x] نعم',
    '> - ١\n>   - ٢\n>\n> > نص',
  ]

  test('is that of its first letter, as the formatted page reads it', () => {
    for (const page of pages) expect(editorDirections(page), page).toEqual(readDirections(page))
  })

  test('a checklist item’s box is drawn before its text, as written', () => {
    const boxes = (doc: Node) =>
      blocksOf(doc)
        .find()
        .filter((d) => d.spec.box !== undefined)
        .map((d) => [doc.resolve(d.from).parent.textContent, d.spec.box])
    expect(boxes(readPage('- [x] done\n- [ ] open\n- plain\n- [ ]\n\n  ```\n  code\n  ```'))).toEqual([
      ['done', true],
      ['open', false],
      ['', false],
    ])
    // An item made a checklist item whose text doesn't come first is written without its box.
    const code = N.code_block.create(null, schema.text('code'))
    const item = N.list_item.create({ checked: true }, [code, N.paragraph.create(null, schema.text('after'))])
    expect(boxes(N.doc.create(null, N.bullet_list.create(null, item)))).toEqual([])
  })
})

describe('the work items a block names', () => {
  /** The work items the formatted page shows, in order: `@WEB-12` for a chip, `WEB-12` for a link. */
  function readRefs(markdown: string): string[] {
    const html = renderMarkdown(markdown, knowing())
    return [...html.matchAll(/<a (class="mention obj" )?href="\?item=([^"]+)"/g)].map(
      (m) => `${m[1] ? '@' : ''}${m[2]}`,
    )
  }

  /** The same, as the editor finds them in the document read from `markdown`. */
  function editorRefs(markdown: string): string[] {
    const out: string[] = []
    readPage(markdown).descendants((node) => {
      if (node.isTextblock && node.type.spec.code !== true) {
        for (const ref of refsIn(node)) out.push(`${ref.mention ? '@' : ''}${ref.ref}`)
      }
      return !node.isTextblock
    })
    return out
  }

  test('are those the formatted page shows: mentions as chips, ids as links', () => {
    const pages = [
      '@WEB-12 مرحبا',
      'a@WEB-12 and b@WEB-13',
      '**@WEB-12** x',
      '**@**WEB-3',
      '`@`WEB-3 and `a`WEB-4',
      '`@WEB-12` and `WEB-13`',
      '[@WEB-12](https://example.com) [WEB-13](https://example.com)',
      'See WEB-12 and @WEB-13.',
      'WEB-12x xWEB-13 WEB-14_ é@WEB-15 &amp;WEB-16 @WEB-1@WEB-2',
      '@WEB-1234567890 WEB-123456789',
      `@[Maya](user:${MAYA})WEB-1 @[Maya](user:${MAYA}) WEB-2`,
      'Line\\\nWEB-1\nWEB-2',
      '# WEB-5 heading\n\n- [ ] WEB-6 task\n\n> @WEB-7',
      '| WEB-7 | @WEB-8 |\n| - | - |\n| x | AB12C-9 |',
      '```\nWEB-9\n```\n\n_WEB-10_ ~~@WEB-11~~',
    ]
    for (const page of pages) expect(editorRefs(page), page).toEqual(readRefs(page))
  })

  test('are drawn as the formatted page draws them, again where what the reader sees changes', () => {
    const doc = readPage('Ask @WEB-3 about WEB-4.\n\nAnd @WEB-5.')
    const before = blocksOf(doc, knowing('One'))
    const refs = (set: DecorationSet) => set.find(undefined, undefined, (spec) => spec.ref !== undefined)
    expect(refs(before).map((d) => [d.from, d.to, String(d.spec.look ?? d.spec.key).split(' ')[0]])).toEqual([
      [5, 5, 'ref-kind'],
      [5, 11, '?item=WEB-3\nTask'],
      [11, 11, 'ref-title'],
      [18, 23, 'link'],
      [30, 30, 'ref-kind'],
      [30, 36, '?item=WEB-5\nTask'],
      [36, 36, 'ref-title'],
    ])
    // The same reader: nothing drawn again.
    expect(blocksRead(before, doc, knowing('One'))).toBe(before)
    // Renamed: drawn again, as if drawn first.
    const after = blocksRead(before, doc, knowing('Two'))
    expect(listed(after)).not.toEqual(listed(before))
    expect(listed(after)).toEqual(listed(blocksOf(doc, knowing('Two'))))
    // No longer seen: hidden, as the formatted page says.
    const blind = blocksRead(before, doc, reader)
    expect(listed(blind)).toEqual(listed(blocksOf(doc, reader)))
    expect(refs(blind).map((d) => d.spec.look ?? d.spec.key)).toEqual([
      'hidden',
      'ref-hidden',
      'hidden',
      'hidden',
      'ref-hidden',
    ])
  })
})

// --- Random pages and edits: worked out again only where they changed, the same as all again. ---

let seed = 7
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0
  let r = Math.imul(seed ^ (seed >>> 15), 1 | seed)
  r = (r + Math.imul(r ^ (r >>> 7), 61 | r)) ^ r
  return ((r ^ (r >>> 14)) >>> 0) / 4294967296
}
const any = <T>(items: readonly T[]): T => items[Math.floor(random() * items.length)]!
const count = (most: number) => Math.floor(random() * (most + 1))

const WORDS = ['plan', 'خطة', '١٢', '12', '@WEB-3', 'WEB-4', '`ك`', '**عن**', 'x', '', ' ', '@']
const words = () => Array.from({ length: 1 + count(3) }, () => any(WORDS)).join(' ')

function randomPage(): string {
  const piece = (depth: number): string => {
    switch (count(depth > 1 ? 3 : 8)) {
      case 0:
        return `${'#'.repeat(1 + count(2))} ${words()}`
      case 1:
        return '```\n' + words() + '\n```'
      case 2:
        return words()
      case 4:
        return `> ${piece(depth + 1).replaceAll('\n', '\n> ')}`
      case 5:
      case 6: {
        const marker = any(['- ', '1. ', '- [ ] ', '- [x] '])
        return Array.from(
          { length: 1 + count(3) },
          () => `${marker}${piece(depth + 1).replaceAll('\n', '\n   ')}`,
        ).join(any(['\n', '\n\n']))
      }
      case 7:
        return `| ${words()} | ${words()} |\n| - | - |\n| ${words()} | ${words()} |`
      case 8:
        return '---'
      default:
        return words()
    }
  }
  return Array.from({ length: 1 + count(5) }, () => piece(0)).join('\n\n')
}

/** A random change a person could make. */
function randomChange(state: EditorState): Transaction | null {
  const size = state.doc.content.size
  const at = (pos: number) => TextSelection.near(state.doc.resolve(Math.min(Math.max(pos, 0), size)))
  const here = at(count(size))
  const there = at(count(size))
  const command = (c: Command, sel = here): Transaction | null => {
    let made: Transaction | null = null
    const from = state.apply(state.tr.setSelection(sel))
    c(from, (tr) => (made = tr))
    if (made === null) return null
    // The selection's move and the command, as one change.
    const tr = state.tr.setSelection(sel)
    for (const step of (made as Transaction).steps) tr.step(step)
    return tr
  }
  switch (count(12)) {
    case 0:
    case 1:
    case 2:
      return state.tr.setSelection(here).insertText(any(['a', 'ع', '1', ' ', 'Word ', 'كلمة ']))
    case 3: {
      const [from, to] = [Math.min(here.from, there.from), Math.max(here.from, there.from)]
      return state.tr.delete(from, to)
    }
    case 4:
      return command(setBlockType(any([N.paragraph, N.heading, N.code_block]), { level: 2 }))
    case 5:
      return command(wrapInList(any([N.bullet_list, N.ordered_list])))
    case 6:
      return command(any([liftListItem(N.list_item), sinkListItem(N.list_item), wrapIn(N.blockquote)]))
    case 7: {
      const pos = here.from
      return canSplit(state.doc, pos) ? state.tr.split(pos) : null
    }
    case 8: {
      const $pos = state.doc.resolve(here.from)
      for (let d = $pos.depth; d > 0; d--) {
        const before = $pos.before(d)
        if (canJoin(state.doc, before)) return state.tr.join(before)
      }
      return null
    }
    case 9: {
      let item = -1
      state.doc.descendants((node, pos) => {
        if (node.type === N.list_item && (item < 0 || random() < 0.3)) item = pos
      })
      if (item < 0) return null
      const node = state.doc.nodeAt(item)!
      return state.tr.setNodeMarkup(item, null, { ...node.attrs, checked: any([null, true, false]) })
    }
    case 10: {
      const page = readPage(randomPage())
      return state.tr.replaceWith(here.from, here.from, page.content)
    }
    case 11: {
      // Code or a link over a mention makes it count; taking it off, the other way.
      const [from, to] = [Math.min(here.from, there.from), Math.max(here.from, there.from)]
      const mark = any([schema.marks.code.create(), schema.marks.link.create({ href: 'https://example.com' })])
      return random() < 0.5 ? state.tr.addMark(from, to, mark) : state.tr.removeMark(from, to, mark.type)
    }
    default:
      return state.tr.replaceWith(0, size, readPage(randomPage()).content)
  }
}

describe('a change', () => {
  test('works out again the blocks it touched, the same as working out all', () => {
    for (let n = 0; n < 400; n++) {
      let state = EditorState.create({ doc: readPage(randomPage()) })
      const sees = knowing()
      let set = blocksOf(state.doc, sees)
      for (let step = 0; step < 12; step++) {
        let tr: Transaction | null = null
        try {
          tr = randomChange(state)
        } catch {
          tr = null
        }
        if (tr === null) continue
        set = blocksAfter(set, tr, sees)
        state = state.apply(tr)
        expect(listed(set), `page ${n}, step ${step}`).toEqual(listed(blocksOf(state.doc, sees)))
      }
    }
  }, 60_000)

  test('on a long page, touches only its block and those around it', () => {
    const lines = Array.from({ length: 3000 }, (_, i) => (i % 2 === 0 ? `Line ${i}` : `سطر ${i}`))
    const list = Array.from({ length: 2000 }, (_, i) => `- item ${i}`).join('\n')
    for (const page of [lines.join('\n\n'), list]) {
      const state = EditorState.create({ doc: readPage(page), plugins: [blocks()] })
      const middle = TextSelection.near(state.doc.resolve(Math.floor(state.doc.content.size / 2)))
      work.blocks = 0
      const typed = state.apply(state.tr.setSelection(middle).insertText('ع'))
      expect(work.blocks, page.slice(0, 10)).toBeLessThanOrEqual(3)
      work.blocks = 0
      typed.apply(typed.tr.split(typed.selection.from))
      expect(work.blocks).toBeLessThanOrEqual(5)
      // Moving the caret works nothing out.
      work.blocks = 0
      typed.apply(typed.tr.setSelection(TextSelection.near(typed.doc.resolve(1))))
      expect(work.blocks).toBe(0)
    }
  })
})

describe('what the blocks draw', () => {
  test('is all in their text: one decoration on each block of a long page would have each key look through all', () => {
    for (let n = 0; n < 100; n++) {
      const doc = readPage(randomPage())
      for (const d of blocksOf(doc, knowing()).find()) {
        expect(doc.resolve(d.from).parent.isTextblock, `${d.from}-${d.to}`).toBe(true)
        expect(doc.resolve(d.to).parent.isTextblock, `${d.from}-${d.to}`).toBe(true)
      }
    }
  })
})

describe('an empty page', () => {
  test('says what to write in its first line and to screen readers, until something is', () => {
    const hint = placeholder('Write here')
    const empty = EditorState.create({ doc: readPage(''), plugins: [hint] })
    const drawn = hint.props.decorations!.call(hint, empty) as DecorationSet
    expect(drawn.find().map((d) => [d.from, d.to])).toEqual([[0, 2]])
    expect(hint.props.attributes).toBeInstanceOf(Function)
    const attributes = hint.props.attributes as (state: EditorState) => Record<string, string>
    expect(attributes(empty)).toEqual({ 'aria-placeholder': 'Write here' })
    const written = empty.apply(empty.tr.insertText('a', 1))
    expect(hint.props.decorations!.call(hint, written)).toBeNull()
    expect(attributes(written)).toEqual({})
    // A page with an empty line after a block isn't empty.
    expect(attributes(EditorState.create({ doc: readPage('---') }))).toEqual({})
  })
})
