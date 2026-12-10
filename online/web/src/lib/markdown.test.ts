import { describe, expect, it } from 'vitest'
import { KIND_COLORS } from './colors'
import { iconHtml } from './icons'
import { renderMarkdown, type Reader } from './markdown'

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
        `<table dir="ltr">\n<thead>\n<tr>\n<th>${task}</th>\n</tr>\n</thead>\n` +
        '<tbody>\n<tr>\n<td dir="ltr">x</td>\n</tr>\n</tbody>\n</table>\n',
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

  it('show tables with a header row, each cell in its own direction', () => {
    expect(html('| Page | Owner |\n|---|---|\n| About | **Rami** |\n| من نحن | 12 |')).toBe(
      '<table dir="ltr">\n<thead>\n<tr>\n<th dir="ltr">Page</th>\n<th dir="ltr">Owner</th>\n</tr>\n</thead>\n' +
        '<tbody>\n<tr>\n<td dir="ltr">About</td>\n<td dir="ltr"><strong>Rami</strong></td>\n</tr>\n' +
        '<tr>\n<td dir="rtl">من نحن</td>\n<td>12</td>\n</tr>\n</tbody>\n</table>\n',
    )
  })
})
