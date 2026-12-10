// Notes and messages in Markdown, as people read them (the prototype's `md()`, M2's formatted
// notes): headings, emphasis, lists and checklists, quotes, code, tables and links, with each block
// in the direction of its first letter. HTML and images show as their text. Only web and mail
// addresses are links; the app's own open in the app, other sites in a new tab. A work item's id
// (`WEB-12`) leads to it when the reader can see it, and mentions show as chips of what the reader
// can see.
//
// markdown-it is large, so the screens load this module when they first show notes or messages.
import MarkdownIt, { type StateCore, type Token } from 'markdown-it'
import { KIND_COLORS } from './colors'
import { iconHtml } from './icons'
import { parseUuid, startsWord } from './state/chat-rules'
import { KIND_TITLES } from './state/model'
import type { TaskKind } from './types/TaskKind'

/** What the reader can see, and where the page is. */
export interface Reader {
  /** The page's origin: links to it open in the app, others in a new tab. */
  origin: string
  /** Where a work item's id leads (`?item=WEB-12`), or null when the reader can't see it. */
  taskLink(ref: string): string | null
  /** The person a mention names, as the reader knows them now; null for someone the reader can't
   * see, who shows by the name the mention was written with. */
  person(id: string): { name: string; me: boolean } | null
  /** The work item a mention names (`@WEB-14`), if the reader can see it. */
  task(key: string, number: number): MentionedTask | null
  /** The page a mention names, if the reader can see it: its title now, and where it leads (none
   * until pages have their screens). */
  page(id: string): { title: string; href: string | null } | null
}

/** A work item a mention names, as its chip shows it. */
export interface MentionedTask {
  ref: string
  title: string
  kind: TaskKind
  done: boolean
  href: string
}

const md = new MarkdownIt({ html: false, linkify: true, breaks: true, typographer: false })
md.disable('image')
// Bare addresses become links only with their scheme, and only web ones (as the prototype's):
// markdown-it leaves `example.com` alone, and without the `mailto:` scheme `a@example.com` and
// `mailto:a@example.com` stay text too (validateLink refuses `ftp:` and `//` addresses).
md.linkify.add('mailto:', null)
// Links to people and pages (`user:<id>`, `doc:<id>`) are read too, for mentions; their ids stay
// as written (not percent-encoded), so they read as the server reads them (`ob_shared::chat`).
const MENTION_LINK = /^(user|doc):/
md.validateLink = (url) => /^(https?:|mailto:)/i.test(url) || MENTION_LINK.test(url)
const normalizeLink = md.normalizeLink.bind(md)
md.normalizeLink = (url) => (MENTION_LINK.test(url) ? url : normalizeLink(url))

/** Renders `text`, read by `reader`. */
export function renderMarkdown(text: string, reader: Reader): string {
  return md.render(text, { reader })
}

function readerOf(state: StateCore): Reader {
  return (state.env as { reader: Reader }).reader
}

// --- Checklists: `- [ ] to do` and `- [x] done`. ---

const BOX = /^\[([ xX])\](?=\s|$)/

md.core.ruler.push('checklists', (state) => {
  const tokens = state.tokens
  for (let i = 0; i < tokens.length; i++) {
    if (tokens[i]!.type !== 'list_item_open') continue
    const inline = tokens[i + 2]
    const first = inline?.type === 'inline' ? inline.children?.[0] : undefined
    const box = first?.type === 'text' ? BOX.exec(first.content) : null
    if (box === null || first === undefined) continue
    const done = box[1] !== ' '
    const mark = new state.Token('html_inline', '', 0)
    mark.content = done
      ? '<span class="check" role="img" aria-label="Done">☑</span>'
      : '<span class="check" role="img" aria-label="Not done">☐</span>'
    first.content = first.content.slice(box[0].length)
    inline!.children!.unshift(mark)
    tokens[i]!.attrSet('class', 'task')
  }
})

// --- Mentions: a person or a page as `@` and a link to `user:<id>` or `doc:<id>` (written by the
// composer: `@[Maya Chen](user:<id>)`), and a work item as `@WEB-14` (below, with ids). Each starts
// a word, outside code and links, as in the desktop app's `markdown::mentions`. They show as chips
// of what the reader can see now: a person by their name now, a work item by its kind, id and
// title, a page by its title; what the reader can't see as "@Hidden work item" or "@Hidden page",
// which leaks no title. A chip doesn't decide its block's direction (as the prototype's, which are
// isolated). A link to `user:` or `doc:` that isn't a mention shows as its text. ---

const escape = md.utils.escapeHtml

md.core.ruler.push('mentions', (state) => {
  const reader = readerOf(state)
  for (const block of state.tokens) {
    if (block.type !== 'inline' || block.children === null) continue
    const children = block.children
    if (!children.some(isMentionLink)) continue
    const out: Token[] = []
    for (let i = 0; i < children.length; i++) {
      const open = children[i]!
      if (!isMentionLink(open)) {
        out.push(open)
        continue
      }
      const close = closing(children, i)
      const inside = children.slice(i + 1, close)
      i = close
      const href = String(open.attrGet('href'))
      const scheme = MENTION_LINK.exec(href)![1]
      const id = parseUuid(href.slice(scheme!.length + 1))
      const at = id === null ? null : atBefore(out)
      if (at === null || id === null) {
        out.push(...inside)
        continue
      }
      at.content = at.content.slice(0, -1)
      const name = inside.map(written).join('')
      out.push(chip(state, name, scheme === 'user' ? personChip(reader, id, name) : pageChip(reader, id)))
    }
    block.children = out.filter((t) => t.type !== 'text' || t.content !== '')
  }
})

function isMentionLink(token: Token): boolean {
  return token.type === 'link_open' && MENTION_LINK.test(String(token.attrGet('href') ?? ''))
}

/** Where the link opened at `open` closes. */
function closing(tokens: readonly Token[], open: number): number {
  let depth = 0
  for (let i = open; i < tokens.length; i++) {
    if (tokens[i]!.type === 'link_open') depth++
    else if (tokens[i]!.type === 'link_close' && --depth === 0) return i
  }
  return tokens.length
}

/** The text a token stands for, as written: a chip's is the text it took the place of. */
function written(token: Token): string {
  switch (token.type) {
    case 'text':
    case 'code_inline':
      return token.content
    case 'softbreak':
    case 'hardbreak':
      return '\n'
    default:
      return (token.meta as { written?: string } | null)?.written ?? ''
  }
}

/** The text token that ends right before a mention with its `@`, if that `@` starts a word. */
function atBefore(tokens: readonly Token[]): Token | null {
  const last = tokens.at(-1)
  if (last?.type !== 'text' || !last.content.endsWith('@')) return null
  let before = last.content.slice(0, -1)
  for (let i = tokens.length - 2; i >= 0 && before === ''; i--) before = written(tokens[i]!)
  return startsWord(before, before.length) ? last : null
}

/** A chip, as HTML in place of the text it stands for. */
function chip(state: StateCore, text: string, html: string): Token {
  const token = new state.Token('html_inline', '', 0)
  token.content = html
  token.meta = { written: text }
  return token
}

function personChip(reader: Reader, id: string, written: string): string {
  const person = reader.person(id)
  const me = person?.me === true ? ' me' : ''
  return `<span class="mention${me}" dir="auto">@${escape(person?.name ?? written)}</span>`
}

function taskChip(reader: Reader, key: string, number: number): string {
  const task = reader.task(key, number)
  if (task === null) return hiddenChip('work item')
  const color = KIND_COLORS[task.kind]
  const kind = escape(KIND_TITLES[task.kind])
  const icon =
    `<span class="kind" role="img" title="${kind}" aria-label="${kind}" ` +
    `style="background:${color}22;color:${color}">${iconHtml(task.kind === 'task' ? 'check' : task.kind)}</span>`
  const done = task.done ? ' <span class="faint">done</span>' : ''
  return (
    `<a class="mention obj" href="${escape(task.href)}">${icon}<bdi class="mono">${escape(task.ref)}</bdi> ` +
    `<bdi>${escape(task.title)}</bdi>${done}</a>`
  )
}

function pageChip(reader: Reader, id: string): string {
  const page = reader.page(id)
  if (page === null) return hiddenChip('page')
  const inside = `${iconHtml('doc')}<bdi>${escape(page.title)}</bdi>`
  return page.href === null
    ? `<span class="mention obj">${inside}</span>`
    : `<a class="mention obj" href="${escape(page.href)}">${inside}</a>`
}

function hiddenChip(what: string): string {
  return `<span class="mention hid" title="You don't have access">@Hidden ${what}</span>`
}

// --- Links ---

md.core.ruler.push('links', (state) => {
  const { origin } = readerOf(state)
  for (const block of state.tokens) {
    for (const token of block.children ?? []) {
      if (token.type !== 'link_open') continue
      const href = token.attrGet('href')
      const own = typeof href === 'string' && sameOrigin(href, origin)
      if (!own && typeof href === 'string' && /^https?:/i.test(href)) {
        token.attrSet('target', '_blank')
        token.attrSet('rel', 'noopener noreferrer')
      }
      // An address shown as itself reads left to right, wherever it stands.
      if (token.markup === 'linkify') token.attrSet('dir', 'ltr')
    }
  }
})

function sameOrigin(href: string, origin: string): boolean {
  try {
    return new URL(href).origin === origin
  } catch {
    return false
  }
}

// --- Work item ids and mentions: `WEB-12` and `@WEB-12`, outside code and links, starting a word.
// As `ob_shared::chat::task_ref`: a key of up to five capitals and digits, a dash, up to nine
// digits, and no letter or digit after. ---

const REF = /([A-Z][A-Z0-9]{0,4})-([0-9]{1,9})(?![\p{Alphabetic}\p{N}_])/gu

md.core.ruler.push('task_ids', (state) => {
  const reader = readerOf(state)
  for (const block of state.tokens) {
    if (block.type !== 'inline' || block.children === null) continue
    const out: Token[] = []
    // The text written before the token at hand (its end is what counts).
    let before = ''
    let inLink = 0
    for (const token of block.children) {
      if (token.type === 'link_open') inLink++
      if (token.type === 'link_close') inLink--
      if (token.type === 'text' && inLink === 0) out.push(...ids(state, token, before, reader))
      else out.push(token)
      const text = written(token)
      if (text !== '') before = text
    }
    block.children = out
  }
})

/** Whether position `i` of `text` starts a word, `before` being what was written before `text`. */
function wordAt(text: string, i: number, before: string): boolean {
  return i > 0 ? startsWord(text, i) : startsWord(before, before.length)
}

/** A text token with the ids in it made links (or isolated, for one the reader can't see), and
 * the mentions chips. */
function ids(state: StateCore, token: Token, before: string, reader: Reader): Token[] {
  const text = token.content
  const out: Token[] = []
  let done = 0
  const plain = (content: string) => {
    const t = new state.Token('text', '', 0)
    t.content = content
    out.push(t)
  }
  for (const match of text.matchAll(REF)) {
    const at = match.index
    if (at > 0 && text[at - 1] === '@') {
      // A mention, if its `@` starts a word; else neither a mention nor an id (`a@WEB-3`).
      if (!wordAt(text, at - 1, before)) continue
      plain(text.slice(done, at - 1))
      out.push(chip(state, `@${match[0]}`, taskChip(reader, match[1]!, Number(match[2]))))
      done = at + match[0].length
      continue
    }
    // After a letter or digit, or an `@` before this token (`**@**WEB-3`), it's no id.
    if (!wordAt(text, at, before) || (at === 0 && before.endsWith('@'))) continue
    plain(text.slice(done, at))
    const ref = match[0]
    const href = reader.taskLink(ref)
    const open = new state.Token(href === null ? 'bdi_open' : 'link_open', href === null ? 'bdi' : 'a', 1)
    if (href !== null) {
      open.attrSet('href', href)
      open.attrSet('dir', 'ltr')
    }
    out.push(open)
    plain(ref)
    out.push(new state.Token(href === null ? 'bdi_close' : 'link_close', href === null ? 'bdi' : 'a', -1))
    done = at + ref.length
  }
  if (done === 0) return [token]
  if (done < text.length) plain(text.slice(done))
  return out.filter((t) => t.type !== 'text' || t.content !== '')
}

// --- Directions: each block takes the direction of its first strong letter; one without any
// takes its parent's (a quote's, a list's or a table's is that of the first letter inside). ---

const RTL = /[\u0590-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF\u200F]/u
const STRONG = /[\p{L}\u200E\u200F]/u

/** The direction of the first strong letter in `text`, if it has one. */
export function firstStrong(text: string): 'rtl' | 'ltr' | null {
  for (const c of text) {
    if (STRONG.test(c)) return RTL.test(c) ? 'rtl' : 'ltr'
  }
  return null
}

function inlineDirection(inline: Token): 'rtl' | 'ltr' | null {
  for (const child of inline.children ?? []) {
    if (child.type !== 'text' && child.type !== 'code_inline') continue
    const dir = firstStrong(child.content)
    if (dir !== null) return dir
  }
  return null
}

const DIRECTED = new Set([
  'paragraph_open',
  'heading_open',
  'blockquote_open',
  'bullet_list_open',
  'ordered_list_open',
  'list_item_open',
  'table_open',
  'th_open',
  'td_open',
])

md.core.ruler.push('directions', (state) => {
  // The blocks open around this point that have no direction yet.
  const waiting: Token[] = []
  for (const token of state.tokens) {
    if (token.nesting === 1 && DIRECTED.has(token.type)) {
      waiting.push(token)
    } else if (token.nesting === -1) {
      const open = waiting.at(-1)
      if (open !== undefined && open.level === token.level && open.tag === token.tag) waiting.pop()
    } else if (token.type === 'inline') {
      const dir = inlineDirection(token)
      if (dir === null) continue
      for (const open of waiting) open.attrSet('dir', dir)
      waiting.length = 0
    }
  }
})
