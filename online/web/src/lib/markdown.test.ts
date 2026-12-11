import { describe, expect, it } from 'vitest'
import { KIND_COLORS } from './colors'
import { iconHtml } from './icons'
import { BlockRenderer, CHUNK, Chunker, renderMarkdown, splitBlocks, type Chunk, type Reader } from './markdown'

const ME = '3f2a0000-0000-4000-8000-00000000000a'
const OMAR = '3f2a0000-0000-4000-8000-00000000000b'
const GONE = '3f2a0000-0000-4000-8000-00000000000c'
const PLAN = '3f2a0000-0000-4000-8000-00000000000d'
const SPEC = '3f2a0000-0000-4000-8000-00000000000e'

/** A reader on https://board.test, Maya Chen, who can see Omar, WEB-3 and the launch plan, and
 * nothing else. */
const reader: Reader = {
  origin: 'https://board.test',
  taskLink: (ref) => (ref === 'WEB-3' ? '?item=WEB-3' : null),
  person: (id) =>
    id === ME ? { name: 'Maya Chen', me: true } : id === OMAR ? { name: 'Omar <Old>', me: false } : null,
  task: (key, number) =>
    key === 'WEB' && number === 3
      ? { ref: 'WEB-3', title: 'Login & sign up', kind: 'bug', done: true, href: '?item=WEB-3' }
      : null,
  page: (id) => (id === PLAN ? { title: 'Launch plan', href: `/w/acme/d/${PLAN}` } : null),
}

const html = (text: string) => renderMarkdown(text, reader)

describe('notes in Markdown', () => {
  it('show headings, emphasis, quotes, lists, code and line breaks', () => {
    expect(html('# Plan\n\n**bold** and *slanted* and `code`\nnext line')).toBe(
      '<h1 dir="ltr">Plan</h1>\n' +
        '<p dir="ltr"><strong>bold</strong> and <em>slanted</em> and <code>code</code><br>\nnext line</p>\n',
    )
    expect(html('> quoted')).toBe('<blockquote dir="ltr">\n<p dir="ltr">quoted</p>\n</blockquote>\n')
    expect(html('1. one\n2. two')).toBe('<ol dir="ltr">\n<li dir="ltr">one</li>\n<li dir="ltr">two</li>\n</ol>\n')
    expect(html('```\nlet x = 1;\n```')).toBe('<pre><code>let x = 1;\n</code></pre>\n')
  })

  it('give each block the direction of its first letter, and leave one without letters to its parent', () => {
    expect(html('## خطة العمل\n\nمرحبا WEB team\n\nHello عالم\n\n123')).toBe(
      '<h2 dir="rtl">خطة العمل</h2>\n<p dir="rtl">مرحبا WEB team</p>\n<p dir="ltr">Hello عالم</p>\n<p>123</p>\n',
    )
    expect(html('> اقتباس\n>\n> quote'), 'a quote reads the way its first letter does').toBe(
      '<blockquote dir="rtl">\n<p dir="rtl">اقتباس</p>\n<p dir="ltr">quote</p>\n</blockquote>\n',
    )
    expect(html('- 12\n- عنصر'), 'a list too, from the first item with a letter').toBe(
      '<ul dir="rtl">\n<li>12</li>\n<li dir="rtl">عنصر</li>\n</ul>\n',
    )
    expect(html('[رابط](https://example.com) then'), 'a link’s text counts, not its address').toContain(
      '<p dir="rtl">',
    )
    expect(html('`code` نص'), 'code counts').toBe('<p dir="ltr"><code>code</code> نص</p>\n')
    expect(html('שלום world'), 'Hebrew reads right to left too').toBe('<p dir="rtl">שלום world</p>\n')
  })

  it('show checklists as boxes in place of bullets, and skip the box when finding the direction', () => {
    expect(html('- [ ] Buy milk\n- [x] كتابة')).toBe(
      '<ul dir="ltr">\n' +
        '<li class="task" dir="ltr"><span class="check" role="img" aria-label="Not done">☐</span> Buy milk</li>\n' +
        '<li class="task" dir="rtl"><span class="check" role="img" aria-label="Done">☑</span> كتابة</li>\n' +
        '</ul>\n',
    )
    expect(html('- [x] كتابة\n- [X] done'), 'the box is no letter').toContain('<ul dir="rtl">')
    expect(html('- [X] Done too')).toContain('aria-label="Done"')
    expect(html('- [] not a box\n- [x]no space')).not.toContain('class="check"')
    expect(html('- \\[ ] written as text\n- [x\\] too'), 'a bracket escaped is text').not.toContain('class="check"')
    expect(html('- \\[ ] text'), 'shown as written').toContain('<li dir="ltr">[ ] text</li>')
    expect(html('- # [ ] a heading\n- > [ ] a quote'), 'a box starts an item’s paragraph').not.toContain(
      'class="check"',
    )
  })

  it('lead only to web and mail addresses; other sites open in a new tab', () => {
    const out = html(
      '[site](https://example.com), [run](javascript:alert(1)), [file](file:///etc/hosts), ' +
        '[mail](mailto:a@b.test), [up](../x), see https://openboard.test/a?b=1. (http://x.test/p) ' +
        '`https://code.test` example.com www.example.com a@example.com mailto:b@example.com 1.2.3.4',
    )
    const links = [...out.matchAll(/<a ([^>]*)>([^<]*)<\/a>/g)].map((m) => [m[2], m[1]])
    expect(links).toEqual([
      ['site', 'href="https://example.com" target="_blank" rel="noopener noreferrer"'],
      ['mail', 'href="mailto:a@b.test"'],
      [
        'https://openboard.test/a?b=1',
        'href="https://openboard.test/a?b=1" target="_blank" rel="noopener noreferrer" dir="ltr"',
      ],
      ['http://x.test/p', 'href="http://x.test/p" target="_blank" rel="noopener noreferrer" dir="ltr"'],
    ])
    expect(html('<https://example.com/a> and <mailto:a@b.test>'), 'an address in <…> reads left to right too').toBe(
      '<p dir="ltr"><a href="https://example.com/a" target="_blank" rel="noopener noreferrer" dir="ltr">' +
        'https://example.com/a</a> and <a href="mailto:a@b.test" dir="ltr">mailto:a@b.test</a></p>\n',
    )
    expect(out, 'the rest shows as written').toContain('[run](javascript:alert(1))')
    expect(out).toContain('[file](file:///etc/hosts)')
    expect(out).toContain('<code>https://code.test</code>')
  })

  it('open the app’s own addresses in the app', () => {
    expect(html('[board](https://board.test/w/acme/p/WEB) https://board.test/w/acme?item=WEB-3')).toBe(
      '<p dir="ltr"><a href="https://board.test/w/acme/p/WEB">board</a> ' +
        '<a href="https://board.test/w/acme?item=WEB-3" dir="ltr">https://board.test/w/acme?item=WEB-3</a></p>\n',
    )
  })

  it('make work item ids links when the reader can see the item', () => {
    expect(html('See WEB-3, OPS-9 and `WEB-3`; a@WEB-3, aWEB-3, WEB-3x, WEB-31 and [WEB-3](https://x.test).')).toBe(
      '<p dir="ltr">See <a href="?item=WEB-3" dir="ltr">WEB-3</a>, <bdi>OPS-9</bdi> and <code>WEB-3</code>; ' +
        'a@WEB-3, aWEB-3, WEB-3x, <bdi>WEB-31</bdi> and ' +
        '<a href="https://x.test" target="_blank" rel="noopener noreferrer">WEB-3</a>.</p>\n',
    )
    expect(html('[@](https://x.test)WEB-3 and 𝐀WEB-3 and ٣WEB-3'), 'not after an @ or a letter, in any script').toBe(
      '<p dir="ltr"><a href="https://x.test" target="_blank" rel="noopener noreferrer">@</a>WEB-3 and 𝐀WEB-3 ' +
        'and ٣WEB-3</p>\n',
    )
    expect(html('راجع WEB-3 الآن')).toBe('<p dir="rtl">راجع <a href="?item=WEB-3" dir="ltr">WEB-3</a> الآن</p>\n')
    expect(html('ABCDEF-1 WEB-1234567890 web-3'), 'not ids').not.toMatch(/<a|<bdi/)
  })

  it('show mentions as chips of what the reader can see now, and hide the rest', () => {
    const bug = KIND_COLORS.bug
    const task =
      '<a class="mention obj" href="?item=WEB-3"><span class="kind" role="img" title="Bug" aria-label="Bug" ' +
      `style="background:${bug}22;color:${bug}">${iconHtml('bug')}</span>` +
      '<bdi class="mono">WEB-3</bdi> <bdi>Login &amp; sign up</bdi> <span class="faint">done</span></a>'
    const hidden = (what: string) => `<span class="mention hid" title="You don't have access">@Hidden ${what}</span>`
    expect(
      html(
        `Hi @[Maya](user:${ME}), @[Omar](user:${OMAR}) and @[Gus <G>](user:${GONE}); ` +
          `see @WEB-3, @OPS-9, @WEB-0, @[Plan](doc:${PLAN}) and @[Spec](doc:${SPEC}).`,
      ),
    ).toBe(
      '<p dir="ltr">Hi <span class="mention me" dir="auto">@Maya Chen</span>, ' +
        '<span class="mention" dir="auto">@Omar &lt;Old&gt;</span> and ' +
        '<span class="mention" dir="auto">@Gus &lt;G&gt;</span>; ' +
        `see ${task}, ${hidden('work item')}, ${hidden('work item')}, ` +
        `<a class="mention obj" href="/w/acme/d/${PLAN}">${iconHtml('doc')}<bdi>Launch plan</bdi></a> and ` +
        `${hidden('page')}.</p>\n`,
    )
    expect(html(`- @[Maya](user:${ME})\n\n| @WEB-3 |\n|---|\n| x |`), 'in lists and tables too').toBe(
      `<ul>\n<li><span class="mention me" dir="auto">@Maya Chen</span></li>\n</ul>\n` +
        `<div class="table-wrap" dir="ltr">\n<table dir="ltr">\n<thead>\n<tr>\n<th>${task}</th>\n</tr>\n</thead>\n` +
        '<tbody>\n<tr>\n<td dir="ltr">x</td>\n</tr>\n</tbody>\n</table>\n</div>\n',
    )
  })

  it('read the ids of mentions as the server does', () => {
    const upper = ME.toUpperCase()
    const maya = '<span class="mention me" dir="auto">@Maya Chen</span>'
    for (const id of [upper, `{${ME}}`, `urn:uuid:${ME}`, ME.replaceAll('-', '')]) {
      expect(html(`@[M](user:${id})`), id).toBe(`<p>${maya}</p>\n`)
    }
    expect(html(`@[M](user:${ME}x) @[M](user:) @[M](doc:nope)`)).toBe('<p dir="ltr">@M @M @M</p>\n')
  })

  it('leave as text what is not a mention: in code or a link, inside a word, without @', () => {
    expect(html(`\`@[Maya](user:${ME})\` and \`@WEB-3\``)).toBe(
      `<p dir="ltr"><code>@[Maya](user:${ME})</code> and <code>@WEB-3</code></p>\n`,
    )
    expect(html('[see @WEB-3](https://x.test)')).toBe(
      '<p dir="ltr"><a href="https://x.test" target="_blank" rel="noopener noreferrer">see @WEB-3</a></p>\n',
    )
    expect(html(`a@[Maya](user:${ME}), [Maya](user:${ME}), **@**[Omar](user:${OMAR})`)).toBe(
      '<p dir="ltr">a@Maya, Maya, <strong>@</strong>Omar</p>\n',
    )
    expect(html(`@[Maya](user:${ME})@[Omar](user:${OMAR})`), 'an @ right after a mention is inside a word').toBe(
      '<p dir="ltr"><span class="mention me" dir="auto">@Maya Chen</span>@Omar</p>\n',
    )
    expect(html(`@[Maya](User:${ME})`), 'other links show as written').toBe(`<p dir="ltr">@[Maya](User:${ME})</p>\n`)
  })

  it('leave a block’s direction to its words, not its chips', () => {
    expect(html(`@[Maya](user:${ME}) مرحبا`)).toMatch(/^<p dir="rtl">/)
    expect(html(`@[مايا](user:${GONE}) hello`)).toBe(
      '<p dir="ltr"><span class="mention" dir="auto">@مايا</span> hello</p>\n',
    )
    expect(html('@WEB-3 تم')).toMatch(/^<p dir="rtl">/)
  })

  it('show HTML and images as text', () => {
    expect(html('<script>alert(1)</script> <b onclick="x()">b</b>')).toBe(
      '<p dir="ltr">&lt;script&gt;alert(1)&lt;/script&gt; &lt;b onclick=&quot;x()&quot;&gt;b&lt;/b&gt;</p>\n',
    )
    expect(html('![alt](https://example.com/a.png)')).not.toContain('<img')
  })

  it('show tables with a header row, each cell in its own direction, in a box that scrolls them when wide', () => {
    expect(html('| Page | Owner |\n|---|---|\n| About | **Rami** |\n| من نحن | 12 |')).toBe(
      '<div class="table-wrap" dir="ltr">\n' +
        '<table dir="ltr">\n<thead>\n<tr>\n<th dir="ltr">Page</th>\n<th dir="ltr">Owner</th>\n</tr>\n</thead>\n' +
        '<tbody>\n<tr>\n<td dir="ltr">About</td>\n<td dir="ltr"><strong>Rami</strong></td>\n</tr>\n' +
        '<tr>\n<td dir="rtl">من نحن</td>\n<td>12</td>\n</tr>\n</tbody>\n</table>\n</div>\n',
    )
    // The box scrolls from the table's start: an Arabic one's from the right.
    expect(html('| الصفحة |\n|---|\n| 12 |')).toMatch(/^<div class="table-wrap" dir="rtl">\n<table dir="rtl">\n/)
    expect(html('| 1 |\n|---|\n| 2 |')).toMatch(/^<div class="table-wrap">\n<table>\n/)
  })
})

describe('a page a block at a time', () => {
  /** The text as markdown-it reads it: lines end with `\n`, and a NUL is U+FFFD. */
  const read = (text: string) => text.replace(/\r\n?/g, '\n').replace(/\0/g, '�')
  /** The blocks' HTML, one after another. */
  const inBlocks = (text: string, by: Reader = reader) =>
    new BlockRenderer()
      .render(text, by)
      .map((b) => b.html)
      .join('')

  it('cut where a block starts afresh, and render as the whole text does', () => {
    const cases: [string, string[]][] = [
      [
        '# Plan\n\nWhy.\n\n- a\n- b\n\n> quoted\n\n---\n\nEnd',
        ['# Plan\n\n', 'Why.\n\n', '- a\n- b\n\n', '> quoted\n\n', '---\n\n', 'End'],
      ],
      ['- a\n\n- b\n\nafter', ['- a\n\n- b\n\n', 'after']],
      ['- a\n\npara\n\n- b\n\n    in b\n\nend', ['- a\n\n', 'para\n\n', '- b\n\n    in b\n\n', 'end']],
      ['1) a\n\n2) b\n\n3. c\n\nafter', ['1) a\n\n2) b\n\n3. c\n\n', 'after']],
      ['- a\n\n  more of a\n\n-\n\nafter', ['- a\n\n  more of a\n\n-\n\n', 'after']],
      ['x\n\n-a and +b\n\n*c*', ['x\n\n', '-a and +b\n\n', '*c*']],
      ['    code\n\n    more\n\n\tand more\n\nafter', ['    code\n\n    more\n\n\tand more\n\n', 'after']],
      ['Title\n===\n\na\n  \t\nb', ['Title\n===\n\n', 'a\n  \t\n', 'b']],
      ['\n\nfirst\n\nsecond\n\n', ['\n\nfirst\n\n', 'second\n\n']],
      ['```\na\n\nb\n```\n\nafter', ['```\na\n\nb\n```\n\n', 'after']],
      ['```\na\n\nb\n   ``` \t\n\nafter', ['```\na\n\nb\n   ``` \t\n\n', 'after']],
      ['```\na\n\nb\n```\nafter\n\nend', ['```\na\n\nb\n```\nafter\n\n', 'end']],
      ['~~~~ js\na\n\n~~~\n\nb\n~~~~~\n\nafter', ['~~~~ js\na\n\n~~~\n\nb\n~~~~~\n\n', 'after']],
      ['```\na\n\nb\n````\n\nafter', ['```\na\n\nb\n````\n\n', 'after']],
      ['```\na\n\n~~~\n\nb', ['```\na\n\n~~~\n\nb']],
      ['```js`\n\nnot code', ['```js`\n\n', 'not code']],
      ['- x\n\n  ```\n  a\n\nb\n\nc', ['- x\n\n  ```\n  a\n\n', 'b\n\n', 'c']],
      [
        '- a\n\n  ```\n  code\n     ```\n\nb\n\n```\ninside\n\nc\n```\n\nd',
        ['- a\n\n  ```\n  code\n     ```\n\n', 'b\n\n', '```\ninside\n\nc\n```\n\n', 'd'],
      ],
      ['``` | a\n---|---\n\n```\n\npara\n\nmore', ['``` | a\n---|---\n\n', '```\n\npara\n\nmore']],
      ['> a\n\n> b\nlazy\n\nc', ['> a\n\n', '> b\nlazy\n\n', 'c']],
      ['| A | B |\n|---|---|\n| 1 | 2 |\n\nafter', ['| A | B |\n|---|---|\n| 1 | 2 |\n\n', 'after']],
      ['a\r\n\r\nb\rc\r\rd\0', ['a\n\n', 'b\nc\n\n', 'd�']],
    ]
    for (const [text, blocks] of cases) {
      expect(splitBlocks(text), JSON.stringify(text)).toEqual(blocks)
      expect(inBlocks(text), JSON.stringify(text)).toBe(html(text))
    }
  })

  it('use the link references the whole text defines, in every block', () => {
    const text =
      'See [the plan][p] and [q].\n\n[p]: https://example.com/plan\n[q]:\n  https://example.com/q "Q"\n\n' +
      'And [p] again, and [p]: here.'
    expect(splitBlocks(text)).toHaveLength(3)
    expect(inBlocks(text)).toBe(html(text))
    expect(inBlocks(text)).toContain('<a href="https://example.com/q" title="Q"')
    const twice = '[a]: https://example.com/first\n\n[a].\n\n[A]: https://example.com/second'
    expect(inBlocks(twice), 'a label defined again keeps its first').toBe(html(twice))
    expect(inBlocks(twice)).toContain('https://example.com/first')
  })

  it('leave whole what nests past markdown-it’s limit, which then reads no further', () => {
    let deep = ''
    for (let i = 0; i < 60; i++) deep += `${' '.repeat(2 * i)}- x\n`
    const text = `${deep}\nafter\n\n\`\`\`\n\nmore`
    expect(splitBlocks(text)).toEqual([text])
    expect(inBlocks(text)).toBe(html(text))
    expect(inBlocks(text)).not.toContain('after')
  })

  it('render any text as markdown-it renders it whole', () => {
    let seed = 7
    const random = () => {
      seed = (seed + 0x6d2b79f5) | 0
      let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296
    }
    const any = <T>(items: readonly T[]): T => items[Math.floor(random() * items.length)]!
    const words = () =>
      any([
        'Plan the launch',
        'راجع الخطة WEB-3',
        `ask @[Maya](user:${ME}) about @WEB-3`,
        'see [the plan][p] and [Q]',
        '**bold** and `code` and _slanted_',
        'https://example.com/a and https://board.test/w/acme',
        `the @[Plan](doc:${PLAN}) page`,
        '[x] done',
        '[p]: https://example.com/inline',
        '1. not first',
        'a | b',
      ])
    const indent = () => any(['', '', '', ' ', '  ', '   ', '    ', '\t'])
    const fence = () => any(['```', '```', '~~~', '````', '~~~~~'])
    /** `inner` inside a quote or a list item, its lines carried on as markdown-it reads them, or
     * lazily, or not at all. */
    const nest = (inner: string): string => {
      const lines = inner.split('\n')
      const quote = random() < 0.5
      const marker = any(['- ', '* ', '1. ', '10) ', '   - ', '-\t'])
      const more = quote ? '> ' : ' '.repeat(marker.replace('\t', '  ').length)
      return lines
        .map((line, i) => {
          if (i === 0) return (quote ? any(['> ', '>', '   > ']) : marker) + line
          if (line === '') return quote ? any(['>', '> ', '']) : any(['', more])
          return `${any([more, more, more, '', quote ? '>' : '  '])}${line}`
        })
        .join('\n')
    }
    const piece = (): string => {
      switch (Math.floor(random() * 19)) {
        case 16:
          return nest(random() < 0.5 ? piece() : nest(piece()))
        case 17:
          return any([
            '[ P ]: https://example.com/P',
            '[q][]',
            '[ p ] and [P][] and [p] [q]',
            '* * *\n- a\n\n* * *',
            '7. a\n8. b\n\n   9. c',
            '\t- a\n\n\t- b',
            ' \t```\n\n```',
            '``````````\na\n\n```\n\n`````````` \t',
            '`a\n\nb`',
            '*\n\n1.\n\n-',
            '> ```\n> a\n>\n> b\nlazy\n\n```',
          ])
        case 18: {
          let deep = ''
          for (let i = 0, levels = 2 + Math.floor(random() * 8); i < levels; i++) {
            deep += `${' '.repeat(2 * i)}${any(['-', '1.'])} ${words()}\n${any(['', '\n'])}`
          }
          return deep.trimEnd()
        }
        case 0:
          return `${'#'.repeat(1 + Math.floor(random() * 3))} ${words()}`
        case 1:
          return `${words()}\n${any(['===', '---', words()])}`
        case 2:
          return any(['---', '***', '- - -', '___', '* * *'])
        case 3:
        case 4: {
          const marker = any(['-', '+', '*', '1.', '2)', '10.'])
          const items = [`${marker} ${any(['', '[ ] ', '[x] '])}${words()}`]
          for (let n = Math.floor(random() * 4); n > 0; n--) {
            items.push(
              any([
                `${marker} ${words()}`,
                `  ${words()}`,
                `    ${words()}`,
                `  - ${words()}`,
                '',
                marker,
                `${any(['-', '1.'])} ${words()}`,
                words(),
              ]),
            )
          }
          return items.join('\n')
        }
        case 5:
          return [`> ${words()}`, any(['> ', '>', words(), `> > ${words()}`, `> ${words()}`])].join('\n')
        case 6:
        case 7: {
          const open = `${indent()}${fence()}${any(['', 'js', ' ts', 'a`b', ' | x'])}`
          const lines = [open]
          for (let n = Math.floor(random() * 5); n > 0; n--) {
            lines.push(any(['', 'code', '  code', '- item', '> quote', '```', '~~~', words(), `${indent()}${fence()}`]))
          }
          if (random() < 0.7) lines.push(`${indent()}${fence()}${any(['', '', ' ', '\t', 'x'])}`)
          return lines.join('\n')
        }
        case 8:
          return `${any(['    ', '\t'])}code\n${any(['', '    more'])}\n${any(['    ', '\t'])}end`
        case 9:
          return [
            any(['| A | B |', '``` | a', 'A | B']),
            any(['|---|---|', '---|---', '|-|']),
            `| 1 | ${words()} |`,
          ].join('\n')
        case 10:
          return any([
            '[p]: https://example.com/p',
            '[Q]: https://example.com/q "Q"',
            '[q]:\n  https://example.com/q2',
            '[p]: ftp://example.com/p',
            '> [r]: https://example.com/r',
          ])
        case 11:
          return `- item\n\n  ${fence()}\n  code\n\n${any(['  more', 'out', ''])}\n  ${fence()}`
        case 12:
          return `${indent()}${words()}`
        default:
          return words()
      }
    }
    let blocks = 0
    for (let n = 0; n < 2500; n++) {
      const pieces: string[] = []
      for (let count = 1 + Math.floor(random() * 10); count > 0; count--) pieces.push(piece())
      let text = pieces[0]!
      for (const p of pieces.slice(1)) text += any(['\n', '\n\n', '\n\n', '\n\n', '\n  \n', '\n\n\n', '\n\t\n']) + p
      if (random() < 0.05) text = text.replace(/\n/g, () => any(['\n', '\r\n', '\r']))
      if (random() < 0.02) text += '\0'
      const cut = splitBlocks(text)
      blocks += cut.length
      expect(cut.join(''), JSON.stringify(text)).toBe(read(text))
      expect(inBlocks(text), JSON.stringify(text)).toBe(html(text))
    }
    expect(blocks / 2500, 'blocks a text, on average').toBeGreaterThan(3)
  })

  it('keep the HTML of the blocks whose text and answers stay', () => {
    const renderer = new BlockRenderer()
    const keys = (text: string, by: Reader = reader) => renderer.render(text, by).map((b) => b.key)
    const [a, b, c] = keys('a\n\nb\n\nc')
    expect(new Set([a, b, c]).size).toBe(3)
    const typed = keys('a\n\nbe\n\nc')
    expect(typed[0]).toBe(a)
    expect(typed[1]).not.toBe(b)
    expect(typed[2]).toBe(c)
    const same = keys('x\n\nx\n\nx')
    expect(new Set(same).size, 'the same text three times is three blocks').toBe(3)

    const text = `Hi @[Omar](user:${OMAR}).\n\nSee https://board.test/w/acme.\n\nPlain.`
    const first = keys(text)
    expect(keys(text, { ...reader }), 'another reader with the same answers').toEqual(first)
    const renamed: Reader = { ...reader, person: (id) => (id === OMAR ? { name: 'Omar Haddad', me: false } : null) }
    const now = renderer.render(text, renamed)
    expect(now.map((b) => b.key)).toEqual([expect.not.stringMatching(`^${first[0]}$`), first[1], first[2]])
    expect(now[0]!.html).toContain('@Omar Haddad')
    const elsewhere = renderer.render(text, { ...renamed, origin: 'https://other.test' })
    expect(elsewhere[0]!.key).toBe(now[0]!.key)
    expect(elsewhere[1]!.key, 'a link to the app’s address opens elsewhere now').not.toBe(now[1]!.key)
    expect(elsewhere[1]!.html).toContain('target="_blank"')
    expect(elsewhere[2]!.key).toBe(now[2]!.key)
  })

  it('make again the blocks a changed link reference changes', () => {
    const renderer = new BlockRenderer()
    const render = (text: string) => renderer.render(text, reader)
    expect(render('See [a].\n\nPlain.')[0]!.html).toBe('<p dir="ltr">See [a].</p>\n')
    const first = render('[a]: https://example.com/one\n\nSee [a].\n\nPlain.')
    expect(first[1]!.html, 'a reference defined now, after the block was made').toContain('https://example.com/one')
    const changed = render('[a]: https://example.com/two\n\nSee [a].\n\nPlain.')
    expect(changed[1]!.key).not.toBe(first[1]!.key)
    expect(changed[1]!.html).toContain('https://example.com/two')
    expect(changed[2]!.key).toBe(first[2]!.key)
    const gone = render('[b]: https://example.com/two\n\nSee [a].\n\nPlain.')
    expect(gone[1]!.html).toBe('<p dir="ltr">See [a].</p>\n')
    const none = render('No references.\n\nSee [a].\n\nPlain.')
    expect(none.map((b) => b.html).join('')).toBe(html('No references.\n\nSee [a].\n\nPlain.'))
    const again = render('[a]: https://example.com/three\n\nSee [a].\n\nPlain.')
    expect(again[1]!.html).toContain('https://example.com/three')
  })
})

describe('a page’s blocks in runs, which the browser skips while they are out of sight', () => {
  /** `n` paragraphs, each its own block. */
  const paragraphs = (n: number) => Array.from({ length: n }, (_, i) => `Paragraph ${i}.`)
  const sizes = (runs: readonly Chunk[]) => runs.map((run) => run.blocks.length)
  /** The runs of `n` paragraphs, made at once. */
  const first = (n: number) => new Chunker().chunk(new BlockRenderer().render(paragraphs(n).join('\n\n'), reader))

  it('start in runs of as near CHUNK blocks as can be, with every block once and in order', () => {
    expect(CHUNK).toBe(16)
    const blocks = new BlockRenderer().render(paragraphs(100).join('\n\n'), reader)
    const runs = new Chunker().chunk(blocks)
    expect(sizes(runs)).toEqual([15, 15, 14, 14, 14, 14, 14])
    expect(runs.flatMap((run) => run.blocks)).toEqual(blocks)
    expect(new Set(runs.map((run) => run.key)).size).toBe(7)
    // Up to twice CHUNK blocks are one run.
    expect(sizes(first(32))).toEqual([32])
    expect(sizes(first(33))).toEqual([11, 11, 11])
    expect(sizes(first(48))).toEqual([16, 16, 16])
    expect(new Chunker().chunk([])).toEqual([])
  })

  it('stay as the text changes, so that a change touches only the runs where it is', () => {
    const renderer = new BlockRenderer()
    const chunker = new Chunker()
    const text = paragraphs(100)
    let runs = chunker.chunk(renderer.render(text.join('\n\n'), reader))
    /** The runs of the text now: which are new (by their place), and their sizes. */
    const changed = () => {
      const before = new Set(runs)
      runs = chunker.chunk(renderer.render(text.join('\n\n'), reader))
      return { touched: runs.flatMap((run, i) => (before.has(run) ? [] : [i])), sizes: sizes(runs) }
    }
    const keys = runs.map((run) => run.key)

    // Typed in a block inside a run, the first of a run, the last of one: that run, with the block
    // in its place.
    text[40] = 'Typed in 40.'
    expect(changed()).toEqual({ touched: [2], sizes: [15, 15, 14, 14, 14, 14, 14] })
    expect(runs[2]!.blocks[10]!.html).toContain('Typed in 40.')
    text[44] = 'Typed in 44.'
    expect(changed().touched).toEqual([3])
    expect(runs[3]!.blocks[0]!.html).toContain('Typed in 44.')
    text[43] = 'Typed in 43.'
    expect(changed().touched).toEqual([2])
    expect(runs[2]!.blocks.at(-1)!.html).toContain('Typed in 43.')
    // The last paragraph of a run and the first of the next made one: the first run has it, the
    // next is a block shorter.
    text.splice(29, 2, 'Paragraph 29.\nParagraph 30.')
    expect(changed()).toEqual({ touched: [1, 2], sizes: [15, 15, 13, 14, 14, 14, 14] })
    // A paragraph cut in two (Return twice) and a paragraph added: their run, a block longer.
    text.splice(50, 1, 'Half of 50.', 'The other half of 50.')
    expect(changed()).toEqual({ touched: [3], sizes: [15, 15, 13, 15, 14, 14, 14] })
    // (After the last block of a run: that run.)
    text.splice(72, 0, 'A new paragraph.')
    expect(changed()).toEqual({ touched: [4], sizes: [15, 15, 13, 15, 15, 14, 14] })
    expect(runs[4]!.blocks.at(-1)!.html).toContain('A new paragraph.')
    // A paragraph taken away: its run, a block shorter.
    text.splice(80, 1)
    expect(changed()).toEqual({ touched: [5], sizes: [15, 15, 13, 15, 15, 13, 14] })
    // A paragraph added at the top: the first run, which isn't full.
    text.unshift('A first paragraph.')
    expect(changed()).toEqual({ touched: [0], sizes: [16, 15, 13, 15, 15, 13, 14] })
    expect(runs.map((run) => run.key)).toEqual(keys)
    // And to a full run, which grows: a run is cut only past twice CHUNK.
    text.splice(5, 0, 'Grown.')
    expect(changed()).toEqual({ touched: [0], sizes: [17, 15, 13, 15, 15, 13, 14] })
    // Every block made again (the reader can see other things now, say): the same runs, made again.
    text.forEach((paragraph, i) => (text[i] = `${paragraph} Again.`))
    expect(changed()).toEqual({ touched: [0, 1, 2, 3, 4, 5, 6], sizes: [17, 15, 13, 15, 15, 13, 14] })
    expect(runs.map((run) => run.key)).toEqual(keys)

    // A run grown past twice CHUNK is cut into runs of as near CHUNK as can be; it keeps its key.
    text.splice(33, 0, ...paragraphs(20).map((paragraph) => `New ${paragraph}`))
    expect(changed()).toEqual({ touched: [2, 3, 4], sizes: [17, 15, 11, 11, 11, 15, 15, 13, 14] })
    expect(runs.map((run) => run.key)).toEqual([...keys.slice(0, 3), runs[3]!.key, runs[4]!.key, ...keys.slice(3)])
    expect(keys).not.toContain(runs[3]!.key)
    expect(keys).not.toContain(runs[4]!.key)
    // Runs side by side with CHUNK blocks or fewer between them are joined, under the longer's key.
    text.splice(95, 11)
    expect(changed()).toEqual({ touched: [7], sizes: [17, 15, 11, 11, 11, 15, 15, 16] })
    expect(runs.at(-1)!.key).toBe(keys.at(-1))
    // Paragraphs moved from the top to the end, after a full run: a run of their own there, under a
    // new key. (The run before them changes too: the text's last block, before, is made again with
    // the blank line after it now.)
    text.push(...text.splice(0, 3))
    expect(changed()).toEqual({ touched: [0, 7, 8], sizes: [14, 15, 11, 11, 11, 15, 15, 16, 3] })
    expect(new Set(runs.map((run) => run.key)).size).toBe(9)
    expect(runs.flatMap((run) => run.blocks)).toEqual(renderer.render(text.join('\n\n'), reader))
  })
})
