import { Mark, type Node } from 'prosemirror-model'
import { Transform } from 'prosemirror-transform'
import { describe, expect, it } from 'vitest'
import { markdownIt, renderMarkdown, type Reader } from './markdown'
import { canonical, freshPage, linkable, readPage, schema, writePage } from './page-doc'

const MAYA = '3f2a0000-0000-4000-8000-00000000000a'
const PLAN = '3f2a0000-0000-4000-8000-00000000000d'

/** A reader who can see everyone and every page and work item. */
const reader: Reader = {
  origin: 'https://board.test',
  taskLink: (ref) => `?item=${ref}`,
  person: (id) => ({ name: id === MAYA ? 'Maya Chen' : 'Someone', me: false }),
  task: (key, number) => ({ ref: `${key}-${number}`, title: 'A task', kind: 'task', done: false, href: '' }),
  page: (id) => ({ title: 'A page', href: `/w/acme/d/${id}` }),
}

const html = (text: string) => renderMarkdown(text, reader)

const N = schema.nodes
const M = schema.marks
const em = M.em.create()
const strong = M.strong.create()
const strike = M.strike.create()
const code = M.code.create()
const link = (href: string, title: string | null = null, auto = false) => M.link.create({ href, title, auto })

type Inline = Node | string

const marked = (marks: readonly Mark[]) => marks.reduce<readonly Mark[]>((set, m) => m.addToSet(set), Mark.none)
const t = (text: string, ...marks: Mark[]) => schema.text(text, marked(marks))
const inline = (content: readonly Inline[]) => content.map((c) => (typeof c === 'string' ? schema.text(c) : c))
const doc = (...blocks: Node[]) => N.doc.createChecked(null, blocks)
const p = (...content: Inline[]) => N.paragraph.createChecked(null, inline(content))
const h = (level: number, ...content: Inline[]) => N.heading.createChecked({ level }, inline(content))
const quote = (...blocks: Node[]) => N.blockquote.createChecked(null, blocks)
const pre = (text: string, params = '') =>
  N.code_block.createChecked({ params }, text === '' ? null : schema.text(text))
const hr = () => N.horizontal_rule.create()
const br = () => N.hard_break.create()
const li = (checked: boolean | null, ...blocks: Node[]) => N.list_item.createChecked({ checked }, blocks)
const ul = (bullet: string, tight: boolean, ...items: Node[]) => N.bullet_list.createChecked({ bullet, tight }, items)
const ol = (order: number, delimiter: string, tight: boolean, ...items: Node[]) =>
  N.ordered_list.createChecked({ order, delimiter, tight }, items)
const mention = (kind: string, id: string, label: string, ...marks: Mark[]) =>
  N.mention.create({ kind, id, label }, null, marked(marks))
const table = (...rows: Node[]) => N.table.createChecked(null, rows)
const tr = (...cells: Node[]) => N.table_row.createChecked(null, cells)
const cell = (header: boolean, align: string | null, ...content: Inline[]) =>
  (header ? N.table_header : N.table_cell).createChecked({ align }, p(...content))
const th = (align: string | null, ...content: Inline[]) => cell(true, align, ...content)
const td = (align: string | null, ...content: Inline[]) => cell(false, align, ...content)

/** `text` typed at `pos`, as the editor puts it in. */
const typed = (d: Node, pos: number, text: string) => new Transform(d).insert(pos, schema.text(text)).doc

/** A document's JSON, for a readable difference when two differ. */
const json = (node: Node) => node.toJSON() as unknown

/** Checks that `d` written afresh reads back as `canonical(d)`, which is a document of the schema's
 * and its own canonical form; returns the text. */
function roundTrip(d: Node): string {
  const text = freshPage(d)
  const same = canonical(d)
  same.check()
  expect(json(readPage(text)), JSON.stringify(text)).toEqual(json(same))
  expect(json(canonical(same)), 'canonical twice').toEqual(json(same))
  expect(freshPage(same), 'the canonical form writes the same').toBe(text)
  return text
}

/** A page with every block and mark the app shows, as people write them. */
const SAMPLE = [
  '# Launch plan',
  '',
  `The launch is **on track**. See WEB-12, ask @[Maya Chen](user:${MAYA}) and read @[Spec](doc:${PLAN}).`,
  'A second line, with `code`, _italic_, ~~struck~~ and [a link](https://example.com/a "Its title").',
  '',
  'Setext heading',
  '--------------',
  '',
  '- [ ] Draft the notes',
  '- [x] Review them',
  '  - a nested item',
  '    1. a deep one',
  '- a plain item',
  '',
  '* a star list',
  '',
  '1. first',
  '2. second',
  '',
  '3) a list with parens',
  '',
  '> A quote with **bold**',
  '>',
  '> - and a list',
  '',
  '```js',
  'const a = 1',
  '',
  'ship(a)',
  '```',
  '',
  '~~~',
  'tilde code with ``` inside',
  '~~~',
  '',
  '    indented code',
  '',
  '| Step | Owner | Due |',
  '| :--- | :---: | ---: |',
  '| 1 | Maya | 12-01 |',
  '| 2 | عمر | |',
  '',
  '---',
  '',
  'خطة الإطلاق: هذه الفقرة بالعربية مع **خط عريض** و`رمز` و @[نوف](user:' + PLAN + ').',
  '',
  'https://example.com/notes/1 and <https://example.com/x> and <a@b.test>',
  '',
  'Hard  ',
  'break and soft',
  'break.',
  '',
  '***',
  '',
].join('\n')

/** The speed test's page (`tests/e2e/speed.spec.ts`), about `bytes` long. */
function longPage(bytes: number): string {
  const things = ['boards', 'pages', 'channels', 'invites', 'tokens', 'themes']
  const verbs = ['Plan', 'Ship', 'Check', 'Write']
  const arabic = ['الخطة', 'المراجعة', 'الإصدار']
  const sections: string[] = []
  let total = 0
  for (let n = 1; ; n++) {
    const thing = things[n % things.length]!
    const section = [
      `## ${n}. ${verbs[n % verbs.length]!} ${thing}`,
      `Why ${thing} matter: people meet them every day, so **small** changes add up. See WEB-${n} and ` +
        `https://example.com/notes/${n} for the _long_ story, and \`ob sync --since ${n}\` for the data.`,
      n % 3 === 0
        ? `${arabic[n % arabic.length]!}: هذه الفقرة رقم ${n} تشرح ما تغيّر ولماذا، ومن يراجعه قبل الإصدار.`
        : `What changed in step ${n}: the old way is gone, and the new one is written down below.`,
      `- Ask who uses ${thing}\n- Write down what they need\n- Check it with WEB-${n + 1}`,
      `- [x] Draft ${n}\n- [ ] Review ${n}`,
      n % 4 === 0 ? `| Step | Owner |\n|---|---|\n| ${n} | Maya |\n| ${n + 1} | Omar |` : `> Keep it short.`,
      n % 5 === 0 ? '```\nconst step = ' + n + '\nship(step)\n```' : '',
    ]
      .filter((part) => part !== '')
      .join('\n\n')
    if (total + section.length + 2 > bytes) break
    sections.push(section)
    total += section.length + 2
  }
  return sections.join('\n\n')
}

const LONG = longPage(256 * 1024)

/** Where each of the page's blocks starts and ends in its text, as markdown-it reads it. */
function blockSpans(text: string): [number, number][] {
  const starts = [0]
  for (const end of text.matchAll(/\r\n?|\n/g)) starts.push(end.index + end[0].length)
  const at = (line: number) => (line < starts.length ? starts[line]! : text.length)
  return markdownIt()
    .parse(text, {})
    .filter((token) => token.level === 0 && token.nesting >= 0 && token.map !== null)
    .map((token) => [at(token.map![0]), at(token.map![1])])
}

describe('a page as a document', () => {
  it('reads every block and mark the app shows', () => {
    const read = readPage(
      [
        '# Title',
        '',
        `a **b** *c* ~~d~~ \`e\` [f](https://x.test/f "F") @[Maya](user:${MAYA}) https://x.test`,
        'next',
        '',
        '- [x] done',
        '  > quoted',
        '',
        '3) three',
        '',
        '| A | B |',
        '| :-: | --: |',
        '| 1 |',
        '',
        '```js',
        'code',
        '```',
        '',
        '---',
      ].join('\n'),
    )
    expect(json(read)).toEqual(
      json(
        doc(
          h(1, 'Title'),
          p(
            'a ',
            t('b', strong),
            ' ',
            t('c', em),
            ' ',
            t('d', strike),
            ' ',
            t('e', code),
            ' ',
            t('f', link('https://x.test/f', 'F')),
            ' ',
            mention('user', MAYA, 'Maya'),
            ' ',
            t('https://x.test', link('https://x.test', null, true)),
            br(),
            'next',
          ),
          ul('-', true, li(true, p('done'), quote(p('quoted')))),
          ol(3, ')', true, li(null, p('three'))),
          table(tr(th('center', 'A'), th('right', 'B')), tr(td('center', '1'), td('right'))),
          pre('code', 'js'),
          hr(),
        ),
      ),
    )
  })

  it('reads a box only where markdown-it shows one, and empty lines as `&nbsp;` writes them', () => {
    expect(json(readPage('- \\[ ] not a box\n- [ ]  two spaces\n- [x]'))).toEqual(
      json(doc(ul('-', true, li(null, p('[ ] not a box')), li(false, p('two spaces')), li(true, p())))),
    )
    expect(json(readPage('a\n&nbsp;\nb\n\n&nbsp;'))).toEqual(json(doc(p('a', br(), br(), 'b'), p())))
    expect(json(readPage('')), 'an empty page is an empty paragraph').toEqual(json(doc(p())))
    expect(json(readPage('two\nlines\n===')), 'a heading’s line break is a space').toEqual(json(doc(h(1, 'two lines'))))
  })

  it('writes a page that wasn’t changed as it was, to the letter', () => {
    const pages = [
      SAMPLE,
      SAMPLE.replace(/\n/g, '\r\n'),
      SAMPLE.replace(/\n/g, '\r'),
      `\n\n  \n${SAMPLE}\n\n\t\n`,
      SAMPLE.trimEnd(),
      'no line break at the end',
      '',
      '\n',
      ' \n\t\n  ',
      'a\0b\n\n\0',
      '```\nnever closed\n\nstill code',
      '> '.repeat(120) + 'deep',
      '- '.repeat(60) + 'deep\n\nafter',
      LONG,
    ]
    for (const page of pages) expect(writePage(readPage(page)), JSON.stringify(page.slice(0, 80))).toBe(page)
  })

  it('reads as people write it: no block changes when written afresh, and it shows the same', () => {
    for (const page of [SAMPLE, LONG]) {
      const read = readPage(page)
      expect(json(canonical(read))).toEqual(json(read))
      const text = roundTrip(read)
      expect(html(text)).toBe(html(page))
    }
  })

  it('writes a changed block afresh, and the others as they were', () => {
    const page = 'Intro\n\n\n- a\n- b\n\n> quote\n'
    const read = readPage(page)
    const at = (block: number) => {
      let pos = 0
      for (let i = 0; i < block; i++) pos += read.child(i).nodeSize
      return pos + 1
    }
    // Typing in the list.
    const inList = typed(read, at(1) + 2, 'X')
    expect(inList.child(0)).toBe(read.child(0))
    expect(writePage(inList)).toBe('Intro\n\n\n- Xa\n- b\n\n> quote\n')
    // The first block: the blank lines after it stay too.
    expect(writePage(typed(read, at(0) + 5, '!'))).toBe('Intro!\n\n\n- a\n- b\n\n> quote\n')
    // A block taken out: its neighbours keep their text, and the blank lines after the first.
    expect(writePage(new Transform(read).delete(at(1) - 1, at(2) - 1).doc)).toBe('Intro\n\n\n> quote\n')
    // A block put in.
    expect(writePage(new Transform(read).insert(at(2) - 1, p('new')).doc)).toBe(
      'Intro\n\n\n- a\n- b\n\nnew\n\n> quote\n',
    )
    // The last block changed: the page still ends with its line break.
    expect(writePage(typed(read, at(2) + 6, 'd'))).toBe('Intro\n\n\n- a\n- b\n\n> quoted\n')
  })

  it('ends the page as it did, after a block that wasn’t last moves to the end', () => {
    // Its last line with its end, as read: markdown-it drops a last line of spaces without one (in
    // code left open in a quote, a line of `>` and spaces too), so it keeps it even where the page
    // had none.
    const read = readPage('* x\n\nSome *em*')
    expect(writePage(doc(read.child(1), read.child(0)))).toBe('Some *em*\n\n* x\n')
    const open = readPage('>- item\n>\n>  ~~~~~\n>  code\n>\n> \n  ```')
    expect(writePage(doc(open.child(1), open.child(0)))).toBe('```\n```\n\n>- item\n>\n>  ~~~~~\n>  code\n>\n> \n')
    const back = canonical(readPage(writePage(doc(open.child(1), open.child(0)))))
    const quote = canonical(doc(open.child(0))).child(0)
    expect(back.child(1).toJSON(), 'its code as read').toEqual(quote.toJSON())
    const ended = readPage('* x\n\n\nSome *em*\n')
    expect(writePage(doc(ended.child(1), ended.child(0)))).toBe('Some *em*\n\n* x\n')
    // Where it was, what was after it taken out: its text as read, to the letter.
    expect(writePage(doc(ended.child(0)))).toBe('* x\n\n\n')
    const crlf = readPage('* x\r\n\r\nSome *em*\r\n')
    expect(writePage(doc(crlf.child(1), crlf.child(0)))).toBe('Some *em*\r\n\r\n* x\r\n')
  })

  it('writes a block changed and changed back (Undo) as it was', () => {
    const page = 'One   \n\n* two'
    const read = readPage(page)
    const back = new Transform(typed(read, 2, 'X')).delete(2, 3).doc
    expect(back.child(0)).not.toBe(read.child(0))
    expect(writePage(back)).toBe(page)
  })

  it('keeps lists side by side apart, and fenced code open to the end only while it is last', () => {
    const read = readPage('- a\n\nmiddle\n\n- b\n')
    const joined = doc(read.child(0), read.child(2))
    expect(writePage(joined)).toBe('- a\n\n* b\n')
    expect(json(readPage(writePage(joined)))).toEqual(json(canonical(joined)))
    const open = readPage('text\n\n```\ncode')
    expect(writePage(open)).toBe('text\n\n```\ncode')
    expect(writePage(open.copy(open.content.append(N.doc.create(null, p('after')).content)))).toBe(
      'text\n\n```\ncode\n```\n\nafter',
    )
    const spaces = readPage('  ```\n  code\n  ')
    expect(writePage(doc(spaces.child(0), p('after'))), 'its last line only spaces').toBe('```\ncode\n```\n\nafter')
  })

  it('starts a block after a changed one where it can’t be read as part of the block before', () => {
    // Fenced code left open in a list's item takes in blank lines: the next block starts on the next line.
    const open = readPage('- item\n\n  ```\n  code\n\nmiddle\n\nlast\n')
    const without = doc(open.child(0), open.child(2))
    expect(writePage(without)).toBe('- item\n\n  ```\n  code\n\nlast\n')
    expect(json(readPage(writePage(without)))).toEqual(json(canonical(without)))
    // A line ended by "\r\n" is one line: a blank line still comes after it.
    const crlf = readPage('para\r\n```\r\ncode\r\n```\r\n')
    const added = doc(crlf.child(0), p('new'), crlf.child(1))
    expect(writePage(added)).toBe('para\r\n\r\nnew\r\n\r\n```\r\ncode\r\n```\r\n')
    // A line ended by "\r" alone, then the blank line (a "\n") that was before a block taken out.
    const cr = readPage('A\r# B\n\nC\n')
    const joined = doc(cr.child(0), cr.child(2))
    expect(writePage(joined)).toBe('A\r\rC\n')
    expect(json(readPage(writePage(joined)))).toEqual(json(canonical(joined)))
    // A table can start with a bullet (`* A | B`): after a list of that bullet, it would be an item.
    const table = readPage('* a\n\nmiddle\n\n* A | B\n  ---|---\n')
    const listThenTable = doc(table.child(0), table.child(2))
    expect(writePage(listThenTable)).toBe('* a\n\n| \\* A | B |\n| --- | --- |\n')
    expect(json(readPage(writePage(listThenTable)))).toEqual(json(canonical(listThenTable)))
    // A list of that bullet after a table that starts with one is a list of its own (as read; last
    // now, without the blank line markdown-it counts in its last item).
    expect(writePage(doc(table.child(2), table.child(0)))).toBe('* A | B\n  ---|---\n\n* a\n')
  })

  it('writes afresh a page whose links point to definitions elsewhere, each link with its address', () => {
    const page = 'See [the plan][p] and [Q].\n\n[p]: https://example.com/p "Plan"\n[q]: https://example.com/q\n'
    const text = writePage(readPage(page))
    expect(text).toBe('See [the plan](https://example.com/p "Plan") and [Q](https://example.com/q).')
    expect(html(text)).toBe(html(page))
  })
})

describe('a document written afresh', () => {
  const ID = MAYA
  it('writes what Markdown can hold, and the rest as what it reads back as', () => {
    const cases: [Node, string][] = [
      [doc(p('a', t(' b ', em), 'c')), 'a *b* c'],
      [doc(p('  lead', br(), 'trail  ', br(), '\u00A0')), 'lead\ntrail\n&nbsp;'],
      [doc(p(br())), '&nbsp;\n&nbsp;'],
      [doc(p()), ''],
      [doc(p(), p('x'), p(), p()), '&nbsp;\n\nx'],
      [doc(p('a', mention('user', ID, 'Maya'))), `a @[Maya](user:${ID})`],
      [doc(p(mention('doc', ID, '*C++* [draft]\nv2'))), `@[\\*C++\\* draft v2](doc:${ID})`],
      [doc(p(mention('user', 'nobody', 'Maya'))), '@Maya'],
      [doc(p(t('x', link(`user:${ID}`)), ' ', t('y', link('javascript:alert(1)')))), 'x y'],
      [
        doc(p(t('a b', link('https://example.com/a b', 'Line\nbreak')))),
        '[a b](https://example.com/a%20b "Line break")',
      ],
      // A heading can't hold a line break; pasted, it is a space.
      [doc(N.heading.create({ level: 2 }, inline(['a', br(), 'b'])), h(9, 'deep #')), '## a b\n\n###### deep \\#'],
      [
        doc(p('# no'), p('1. no'), p('- no'), p('+ no'), p('> no'), p('==='), p('|-|')),
        '\\# no\n\n1\\. no\n\n\\- no\n\n\\+ no\n\n\\> no\n\n\\===\n\n\\|-|',
      ],
      [
        doc(p('*a* _b_ a_b ~c~ ~~d~~ `e` [f] <g> &amp; \\ http://h.test x://y')),
        '\\*a\\* \\_b\\_ a_b ~c~ \\~\\~d\\~\\~ \\`e\\` \\[f\\] \\<g> \\&amp; \\\\ http\\://h.test x\\://y',
      ],
      [doc(p('a', t('(b)', em))), '&#x61;*(b)*'],
      [doc(p(t('a', strong), 'b')), '**a**b'],
      [doc(p(t('(a)', strong), 'b')), '**(a)**&#x62;'],
      [doc(p(t('(a)', strong), 'x_b')), '**(a)**&#x78;\\_b'],
      [doc(p(t('x', strong), t('a_b', em), t('(c)', em, strong))), '**x**_a\\_&#x62;**(c)**_'],
      [doc(p('\u2028_8)', t('x', strong), t('(y)', em))), '&#x2028;\\_8)**x**_(y)_'],
      // Bold and italic that overlap: one closes and opens again, never next to a space.
      [doc(p(t('Hello ', strong), t('world', strong, em), t(' today', em))), '**Hello *world*** *today*'],
      [doc(p(t('a', strong), t('b', strong, em), t('c', em))), '**a*b***_c_'],
      [doc(p(t('a', em), t('b', strong))), '*a*__b__'],
      [doc(p(t('both', em, strong), ' and ', t('more', strong))), '**_both_** and **more**'],
      [doc(p(t('https://example.com/a', link('https://example.com/a', null, true)))), 'https://example.com/a'],
      [doc(p('x', t('https://example.com/a', link('https://example.com/a', null, true)))), 'x<https://example.com/a>'],
      [doc(p(t('a@b.test', link('mailto:a@b.test', null, true)))), '<a@b.test>'],
      [
        doc(p(t('code with ` and ``', code), ' ', t(' x ', code), ' ', t('   ', code))),
        '``` code with ` and `` ``` `  x  ` `   `',
      ],
      [
        doc(pre('a\n```\nb', 'js'), pre('', 'a`b'), pre('x', '~y`')),
        '````js\na\n```\nb\n````\n\n~~~a`b\n~~~\n\n~~~ ~y`\nx\n~~~',
      ],
      [
        doc(
          ul('-', true, li(null, p('a'))),
          ul('-', true, li(null, p('b'))),
          ol(1, '.', true, li(null, p('c'))),
          ol(1, '.', true, li(null, p('d'))),
        ),
        '- a\n\n* b\n\n1. c\n\n1) d',
      ],
      [
        doc(ul('-', true, li(null, hr()), li(null, ul('-', true, li(null, ul('-', true, li(null, p()))))))),
        '- ***\n- - - &nbsp;',
      ],
      [
        doc(ul('*', true, li(null, p('a'), hr()), li(true, p()), li(false, p('x'), p('y')))),
        '* a\n\n  ---\n\n* [x]\n\n* [ ] x\n\n  y',
      ],
      [
        doc(ol(999_999_998, '.', true, li(null, p('a')), li(null, p('b')), li(null, p('c')))),
        '999999998. a\n999999999. b\n999999999. c',
      ],
      [doc(ul('-', true, li(null, p('a'), ul('-', true, li(null, p()))))), '- a\n\n  -'],
      [doc(ul('-', true, li(null, h(2, 'Title'), p('text')))), '- ## Title\n  text'],
      // An item of nothing has no paragraph to show the list loose.
      [doc(ol(2, ')', false, li(null, p()), li(null, hr()))), '2)\n3) ---'],
      // `---` right after a line could make it a table's first line.
      [doc(ul('-', true, li(null, h(2, 'a\\|b'), hr()))), '- ## a\\\\|b\n  ***'],
      [doc(quote(p())), '>'],
      [doc(quote(p(), p('a'))), '> &nbsp;\n>\n> a'],
      [
        doc(
          table(
            tr(th('left', 'A'), th(null, 'B|C')),
            tr(td('right', 'only one')),
            tr(td(null, 'x', br(), 'y'), td(null), td(null, 'extra')),
          ),
        ),
        '| A | B\\|C |  |\n| :--- | --- | --- |\n| only one |  |  |\n| x y |  | extra |',
      ],
    ]
    for (const [d, text] of cases) expect(roundTrip(d), JSON.stringify(text)).toBe(text)
  })

  it('makes a table of cells that span others a table of single cells', () => {
    const wide = N.table_cell.createChecked({ colspan: 2, rowspan: 2 }, p('wide'))
    const d = doc(table(tr(th(null, 'A'), th(null, 'B'), th(null, 'C')), tr(wide, td(null, '1')), tr(td(null, '2'))))
    expect(roundTrip(d)).toBe('| A | B | C |\n| --- | --- | --- |\n| wide |  | 1 |\n|  |  | 2 |')
  })

  it('lets a link go only to the web’s or mail’s addresses', () => {
    expect(linkable('https://example.com')).toBe(true)
    expect(linkable('mailto:a@b.test')).toBe(true)
    expect(linkable(`user:${MAYA}`)).toBe(false)
    expect(linkable('javascript:alert(1)')).toBe(false)
  })
})

// --- Random pages and documents: anything a person types or pastes. ---

let seed = 11
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0
  let r = Math.imul(seed ^ (seed >>> 15), 1 | seed)
  r = (r + Math.imul(r ^ (r >>> 7), 61 | r)) ^ r
  return ((r ^ (r >>> 14)) >>> 0) / 4294967296
}
const any = <T>(items: readonly T[]): T => items[Math.floor(random() * items.length)]!
const count = (most: number) => Math.floor(random() * (most + 1))

const TEXTS = [
  'plan',
  'two words',
  'خطة الإطلاق',
  'مرحبا WEB-12',
  'emoji 😀 here',
  '😀',
  ' ',
  '  ',
  '\t',
  '\u00A0',
  '\u2003',
  '\v',
  ' lead',
  'trail ',
  '*',
  '**',
  '_',
  '__',
  '~',
  '~~',
  '~~~',
  '`',
  '```',
  '\\',
  '[',
  ']',
  '[x] ',
  '[ ]',
  '<',
  '>',
  '&',
  '&amp;',
  '&#x41;',
  '&nbsp;',
  '#',
  '# h',
  '-',
  '- a',
  '+ a',
  '1.',
  '1) a',
  '=',
  '---',
  '|',
  'a | b',
  ':-:',
  '@',
  '@WEB-3',
  'a@b.test',
  'mailto:a@b.test',
  'https://example.com/a',
  'http://x.test/p?q=1*',
  'www.example.com',
  'a.http://b.test',
  '(',
  ')',
  '!',
  '"',
  ':',
  '//',
  '://',
  '\n',
  '\r\n',
  '\r',
  '\0',
  '\uD800',
  '\uDC00',
  '\u2028',
  'ab',
  'Z9',
  '.',
]
const HREFS = [
  'https://example.com/a',
  'https://example.com/a b',
  'https://example.com/(x)',
  'http://x.test/p?q=1&r=2',
  'mailto:a@b.test',
  'javascript:alert(1)',
  `user:${MAYA}`,
  `doc:${PLAN}`,
  '',
  'https://مثال.test/مسار',
  'HTTPS://EXAMPLE.COM',
  'https://example.com/<x>',
  'https://example.com/\\',
  'https://a.test/"q"',
]
const LABELS = [
  'Maya Chen',
  'نوف',
  '',
  ' spaced ',
  'a]b',
  '*star*',
  'back`tick',
  'line\nbreak',
  'a\\',
  '&amp;',
  '_u_',
  'R&D',
]
const IDS = [MAYA, PLAN, MAYA.toUpperCase(), 'nobody', `{${PLAN}}`]

function randomText(): string {
  let text = ''
  for (let n = 1 + count(2); n > 0; n--) text += random() < 0.8 ? any(TEXTS) : String.fromCharCode(32 + count(95))
  return text
}

function randomInline(breaks: boolean): Node[] {
  const out: Node[] = []
  for (let n = count(5); n > 0; n--) {
    const roll = random()
    if (roll < 0.12) {
      out.push(mention(any(['user', 'doc', 'user', 'team']), any(IDS), any(LABELS), ...randomMarks()))
    } else if (roll < 0.25 && breaks) {
      out.push(br())
    } else {
      const marks = randomMarks()
      const auto = marks.find((m) => m.type === M.link && m.attrs.auto === true)
      const text = auto !== undefined && random() < 0.7 ? String(auto.attrs.href) || 'x' : randomText()
      out.push(t(text, ...marks))
    }
  }
  return out
}

function randomMarks(): Mark[] {
  const marks: Mark[] = []
  if (random() < 0.2) marks.push(em)
  if (random() < 0.2) marks.push(strong)
  if (random() < 0.15) marks.push(strike)
  if (random() < 0.1) marks.push(code)
  if (random() < 0.15)
    marks.push(link(any(HREFS), any([null, null, 'Title', 'a "q"', 'x\ny', '', '\\']), random() < 0.5))
  return marks
}

function randomBlock(depth: number): Node {
  const kinds = depth > 2 ? ['p', 'h', 'code', 'hr'] : ['p', 'p', 'p', 'h', 'quote', 'code', 'hr', 'ul', 'ol', 'table']
  const blocks = () => Array.from({ length: 1 + count(2) }, () => randomBlock(depth + 1))
  switch (any(kinds)) {
    case 'h':
      return N.heading.createChecked({ level: any([1, 2, 3, 6, 0, 7]) }, randomInline(false))
    case 'quote':
      return N.blockquote.createChecked(null, blocks())
    case 'code': {
      const lines = Array.from({ length: count(3) }, () =>
        any(['', 'code', '  two', '\ttab', '```', '````', '~~~', '- item', '> q', '    ', '\u00A0', 'a`b', 'end\\']),
      )
      return pre(
        lines.join(any(['\n', '\n', '\r\n'])),
        any(['', 'js', ' ts', 'a`b', '~x`', '~~~', '``', ' ', 'a\nb', '\0']),
      )
    }
    case 'hr':
      return hr()
    case 'ul':
    case 'ol': {
      const items = Array.from({ length: 1 + count(2) }, () =>
        N.list_item.createChecked({ checked: any([null, null, true, false]) }, blocks()),
      )
      if (random() < 0.5)
        return N.bullet_list.createChecked({ bullet: any(['-', '*', '+', '?']), tight: random() < 0.7 }, items)
      const order = any([0, 1, 1, 2, 10, 999_999_998, 2e9, -3])
      return N.ordered_list.createChecked({ order, delimiter: any(['.', ')', 'x']), tight: random() < 0.7 }, items)
    }
    case 'table': {
      const rows = Array.from({ length: 1 + count(2) }, () =>
        N.table_row.createChecked(
          null,
          Array.from({ length: count(3) }, () =>
            (random() < 0.5 ? N.table_header : N.table_cell).createChecked(
              {
                align: any([null, 'left', 'center', 'right', 'middle']),
                colspan: random() < 0.1 ? 2 : 1,
                rowspan: random() < 0.1 ? 2 : 1,
              },
              N.paragraph.createChecked(null, randomInline(true)),
            ),
          ),
        ),
      )
      return N.table.createChecked(null, rows)
    }
    default:
      return N.paragraph.createChecked(null, randomInline(true))
  }
}

function randomDoc(): Node {
  return N.doc.createChecked(
    null,
    Array.from({ length: 1 + count(4) }, () => randomBlock(0)),
  )
}

/** Markdown as people write it, and as it comes from elsewhere. */
function randomPage(): string {
  const words = () =>
    any([
      'Plan the launch',
      'راجع الخطة WEB-3',
      `ask @[Maya](user:${MAYA}) about @WEB-3`,
      `a@[Maya](user:${MAYA}) and @[](doc:${PLAN})@[x](doc:${PLAN})`,
      '**bold** and `code` and _slanted_ and ~~gone~~',
      '***both*** *a **b** c* **a*b** *(x)*y',
      'https://example.com/a and https://board.test/w/acme. <https://x.test/b> <a@b.test>',
      '[x] done',
      '\\[ ] not done',
      '1. not first',
      'a | b',
      '&amp; &nbsp; &#0; &#x110000; &bogus;',
      '<b>html</b> &lt;',
      'trailing  ',
      'tab\tin',
      '\u00A0nbsp\u00A0',
      '[link](https://example.com/(x) "T") [bad](javascript:x) [user](user:nobody)',
      '`` a ` b `` `   ` ` x `',
    ])
  const indent = () => any(['', '', '', ' ', '  ', '   ', '    ', '\t'])
  const fence = () => any(['```', '```', '~~~', '````', '~~~~~'])
  const nest = (inner: string): string => {
    const lines = inner.split('\n')
    const isQuote = random() < 0.5
    const marker = any(['- ', '* ', '1. ', '10) ', '   - ', '-\t', '- [ ] ', '+ [x] '])
    const more = isQuote ? '> ' : ' '.repeat(marker.replace('\t', '  ').length)
    return lines
      .map((line, i) => {
        if (i === 0) return (isQuote ? any(['> ', '>', '   > ']) : marker) + line
        if (line === '') return isQuote ? any(['>', '> ', '']) : any(['', more])
        return `${any([more, more, more, '', isQuote ? '>' : '  '])}${line}`
      })
      .join('\n')
  }
  const piece = (): string => {
    switch (count(18)) {
      case 16:
        return nest(random() < 0.5 ? piece() : nest(piece()))
      case 17:
        return any([
          '* * *\n- a\n\n* * *',
          '7. a\n8. b\n\n   9. c',
          '\t- a\n\n\t- b',
          ' \t```\n\n```',
          '``````````\na\n\n```\n\n`````````` \t',
          '`a\n\nb`',
          '*\n\n1.\n\n-',
          '> ```\n> a\n>\n> b\nlazy\n\n```',
          '- a\n  | x |\n  | --- |',
          '- - -\n- - a\n* * *',
        ])
      case 18: {
        let deep = ''
        for (let i = 0, levels = 2 + count(7); i < levels; i++) {
          deep += `${' '.repeat(2 * i)}${any(['-', '1.'])} ${words()}\n${any(['', '\n'])}`
        }
        return deep.trimEnd()
      }
      case 0:
        return `${'#'.repeat(1 + count(6))} ${words()}${any(['', ' #', ' ##  '])}`
      case 1:
        return `${words()}\n${any(['===', '---', words(), `${words()}\n===`])}`
      case 2:
        return any(['---', '***', '- - -', '___', '* * *'])
      case 3:
      case 4: {
        const marker = any(['-', '+', '*', '1.', '2)', '10.'])
        const items = [`${marker} ${any(['', '[ ] ', '[x] '])}${words()}`]
        for (let n = count(3); n > 0; n--) {
          items.push(
            any([`${marker} ${words()}`, `  ${words()}`, `    ${words()}`, `  - ${words()}`, '', marker, words()]),
          )
        }
        return items.join('\n')
      }
      case 5:
        return [`> ${words()}`, any(['> ', '>', words(), `> > ${words()}`, `> ${words()}`])].join('\n')
      case 6:
      case 7: {
        const lines = [`${indent()}${fence()}${any(['', 'js', ' ts', 'a`b', ' | x'])}`]
        for (let n = count(4); n > 0; n--) {
          lines.push(
            any(['', '  ', 'code', '  code', '- item', '> quote', '```', '~~~', words(), `${indent()}${fence()}`]),
          )
        }
        if (random() < 0.7) lines.push(`${indent()}${fence()}${any(['', '', ' ', '\t', 'x'])}`)
        return lines.join('\n')
      }
      case 8:
        return `${any(['    ', '\t'])}code\n${any(['', '    more'])}\n${any(['    ', '\t'])}end`
      case 9:
        return [
          any(['| A | B |', 'A | B', '| :- | -: |']),
          any(['|---|---|', '---|---', '|-|']),
          `| 1 | ${words()} |`,
        ].join('\n')
      case 10:
        return `- item\n\n  ${fence()}\n  code\n\n${any(['  more', 'out', ''])}\n  ${fence()}`
      case 11:
        return `${indent()}${words()}`
      default:
        return words()
    }
  }
  const pieces: string[] = []
  for (let n = 1 + count(8); n > 0; n--) pieces.push(piece())
  let text = pieces[0]!
  for (const p of pieces.slice(1)) text += any(['\n', '\n\n', '\n\n', '\n\n', '\n  \n', '\n\n\n', '\n\t\n']) + p
  if (random() < 0.05) text = text.replace(/\n/g, () => any(['\n', '\r\n', '\r']))
  if (random() < 0.02) text += '\0'
  if (random() < 0.3) text += '\n'
  return text
}

describe('any page and any document', () => {
  it('reads back any document as it is written', () => {
    for (let n = 0; n < 3000; n++) roundTrip(randomDoc())
  }, 60_000)

  it('writes any page as it was, and afresh as what it reads as', () => {
    for (let n = 0; n < 2500; n++) {
      const page = randomPage()
      const read = readPage(page)
      expect(writePage(read), JSON.stringify(page)).toBe(page)
      roundTrip(read)
    }
  }, 60_000)

  it('keeps the text before a change, and reads back what was changed and what wasn’t', () => {
    for (let n = 0; n < 2500; n++) {
      const page = randomPage()
      if (/^ {0,3}\[[^\]]+\]:/m.test(page)) continue
      const read = readPage(page)
      const spans = blockSpans(page)
      if (spans.length !== read.childCount) continue
      const k = count(read.childCount - 1)
      let edited: Node
      const roll = random()
      if (roll < 0.3) {
        edited = read.copy(read.content.replaceChild(k, randomBlock(0)))
      } else if (roll < 0.5 && read.childCount > 1) {
        let from = 0
        for (let i = 0; i < k; i++) from += read.child(i).nodeSize
        edited = new Transform(read).delete(from, from + read.child(k).nodeSize).doc
      } else if (roll < 0.7) {
        let at = 0
        for (let i = 0; i < k; i++) at += read.child(i).nodeSize
        edited = new Transform(read).insert(at, randomBlock(0)).doc
      } else {
        let start = 0
        for (let i = 0; i < k; i++) start += read.child(i).nodeSize
        let at: number | null = null
        read.child(k).descendants((node, pos) => {
          if (at === null && node.isTextblock) at = start + 1 + pos + 1
          return at === null
        })
        edited = at === null ? read.copy(read.content.replaceChild(k, randomBlock(0))) : typed(read, at, 'Z')
      }
      const text = writePage(edited)
      const label = JSON.stringify([page, text])
      expect(json(canonical(readPage(text))), label).toEqual(json(canonical(edited)))
      if (k > 0 && !(k === spans.length - 1 && /^ {0,3}(```|~~~)/.test(page.slice(spans[k - 1]![0])))) {
        expect(text.startsWith(page.slice(0, spans[k - 1]![1])), label).toBe(true)
      }
    }
  }, 60_000)

  it('reads back a page whose blocks were moved, or copied, as each moved block reads', () => {
    for (let n = 0; n < 1500; n++) {
      const page = randomPage()
      if (/^ {0,3}\[[^\]]+\]:/m.test(page)) continue
      const read = readPage(page)
      if (read.childCount < 2) continue
      const blocks = [...read.content.content]
      const [moved] = blocks.splice(count(blocks.length - 1), 1)
      blocks.splice(count(blocks.length), 0, moved!)
      if (random() < 0.3) blocks.splice(count(blocks.length), 0, moved!)
      const edited = read.type.create(null, blocks)
      const text = writePage(edited)
      expect(json(canonical(readPage(text))), JSON.stringify([page, text])).toEqual(json(canonical(edited)))
    }
  }, 60_000)
})
