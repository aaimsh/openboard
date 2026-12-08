// Notes in Markdown, as people read them (the prototype's `md()`, M2's formatted notes): headings,
// emphasis, lists and checklists, quotes, code, tables and links, with each block in the direction
// of its first letter. HTML and images show as their text. Only web and mail addresses are links;
// the app's own open in the app, other sites in a new tab. A work item's id (`WEB-12`) leads to it
// when the reader can see it.
//
// markdown-it is large, so the screens load this module when they first show notes.
import MarkdownIt, { type StateCore, type Token } from 'markdown-it'

/** What the reader can see, and where the page is. */
export interface Reader {
  /** The page's origin: links to it open in the app, others in a new tab. */
  origin: string
  /** Where a work item's id leads (`?item=WEB-12`), or null when the reader can't see it. */
  taskLink(ref: string): string | null
}

const md = new MarkdownIt({ html: false, linkify: true, breaks: true, typographer: false })
md.disable('image')
// Bare addresses become links only with their scheme, and only web ones (as the prototype's):
// markdown-it leaves `example.com` alone, and without the `mailto:` scheme `a@example.com` and
// `mailto:a@example.com` stay text too (validateLink refuses `ftp:` and `//` addresses).
md.linkify.add('mailto:', null)
md.validateLink = (url) => /^(https?:|mailto:)/i.test(url)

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

// --- Work item ids: `WEB-12`, outside code and links, starting a word, not after `@` (a mention,
// which chat brings). As `ob_shared::chat::task_ref`: a key of up to five capitals and digits,
// a dash, up to nine digits, and no letter or digit after. ---

const REF = /([A-Z][A-Z0-9]{0,4})-([0-9]{1,9})(?![\p{L}\p{N}_])/gu
const WORD = /[\p{L}\p{N}_@]/u

md.core.ruler.push('task_ids', (state) => {
  const reader = readerOf(state)
  for (const block of state.tokens) {
    if (block.type !== 'inline' || block.children === null) continue
    const out: Token[] = []
    let before = ''
    let inLink = 0
    for (const token of block.children) {
      if (token.type === 'link_open') inLink++
      if (token.type === 'link_close') inLink--
      if (token.type !== 'text' || inLink > 0) {
        out.push(token)
        if (token.type === 'code_inline') before = token.content.slice(-1)
        else if (token.type === 'softbreak' || token.type === 'hardbreak') before = '\n'
        else if (token.type === 'text') before = token.content.slice(-1)
        continue
      }
      out.push(...ids(state, token, before, reader))
      before = token.content.slice(-1)
    }
    block.children = out
  }
})

/** A text token with the ids in it made links (or isolated, for one the reader can't see). */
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
    const previous = at === 0 ? before : text.charAt(at - 1)
    if (WORD.test(previous)) continue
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
