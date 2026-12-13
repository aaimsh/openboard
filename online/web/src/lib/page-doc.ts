// A page as a document to edit in place (W7, like Notion's pages): the blocks and marks the page
// shows, as ProseMirror's model, read from the page's Markdown the way the app reads it
// (`markdown.ts`) and written back as Markdown. A block not changed since the page was read is
// written back as it was, to the letter; a changed one is written afresh, in Markdown that reads
// back as that block. So typing in a paragraph changes that paragraph's text only, and the rest of
// the page keeps the way its author wrote it. (A page whose links point to definitions elsewhere in
// it, `[text][name]` and `[name]: address`, is written afresh as a whole once it changes: its links
// then carry their addresses.)
//
// Markdown can't hold all a document can, so a block is first made what its Markdown will read back
// as (`canonical`): spaces at the ends of a line, and inside the edges of bold, italic and struck
// text, go; a line or paragraph left empty is written `&nbsp;`, which reads back as empty; lists
// side by side take different bullets, so they stay two lists; a mention right after a letter gets
// a space, as one written there wouldn't be one; a link can't go to a person or a page (it would
// read as its text).
import type { Env, Token } from 'markdown-it'
import { Fragment, Mark, Node, Schema, type Attrs, type MarkType, type NodeType } from 'prosemirror-model'
import { tableNodes } from 'prosemirror-tables'
import { checklistBox, markdownIt, mentionsRule } from './markdown'
import { parseUuid, startsWord } from './state/chat-rules'

/** How a table's column lines up its text, as its second line writes it. */
export type Align = 'left' | 'center' | 'right' | null

const ALIGNS: readonly string[] = ['left', 'center', 'right']

const md = markdownIt()

/** A link to a person, a page or a file: read as a mention after `@`, else as its text alone. */
const MENTION_HREF = /^(user|doc|image|file):(?!\/)/

/** Whether `href` is an address a link may have: the web's or mail's (`markdown.ts`). */
export function linkable(href: string): boolean {
  return md.validateLink(href) && !MENTION_HREF.test(href)
}

/** What a mention can stand for. */
export type MentionKind = 'user' | 'doc' | 'image' | 'file'

export function isMentionKind(kind: unknown): kind is MentionKind {
  return kind === 'user' || kind === 'doc' || kind === 'image' || kind === 'file'
}

const tables = tableNodes({
  tableGroup: 'block',
  // Markdown's cells hold a line of text each.
  cellContent: 'paragraph',
  cellAttributes: {
    align: {
      default: null,
      getFromDOM: (dom) => (ALIGNS.includes(dom.style.textAlign) ? dom.style.textAlign : null),
      setDOMAttr: (value, attrs) => {
        if (typeof value === 'string') attrs.style = `text-align:${value}`
      },
    },
  },
})

export const schema = new Schema({
  nodes: {
    doc: { content: 'block+' },
    paragraph: {
      content: 'inline*',
      group: 'block',
      parseDOM: [{ tag: 'p' }],
      toDOM: () => ['p', 0],
    },
    heading: {
      attrs: { level: { default: 1, validate: 'number' } },
      // A heading is one line.
      content: '(text | mention)*',
      group: 'block',
      defining: true,
      parseDOM: [1, 2, 3, 4, 5, 6].map((level) => ({ tag: `h${level}`, attrs: { level } })),
      toDOM: (node) => [`h${String(node.attrs.level)}`, 0],
    },
    blockquote: {
      content: 'block+',
      group: 'block',
      defining: true,
      parseDOM: [{ tag: 'blockquote' }],
      toDOM: () => ['blockquote', 0],
    },
    code_block: {
      // What follows the opening fence: the code's language, usually.
      attrs: { params: { default: '', validate: 'string' } },
      content: 'text*',
      marks: '',
      group: 'block',
      code: true,
      defining: true,
      parseDOM: [{ tag: 'pre', preserveWhitespace: 'full' }],
      toDOM: () => ['pre', ['code', 0]],
    },
    horizontal_rule: {
      group: 'block',
      parseDOM: [{ tag: 'hr' }],
      toDOM: () => ['hr'],
    },
    bullet_list: {
      // A list is tight when no blank line parts its items: they show without a paragraph's room.
      attrs: { tight: { default: true }, bullet: { default: '-', validate: 'string' } },
      content: 'list_item+',
      group: 'block',
      parseDOM: [{ tag: 'ul' }],
      toDOM: (node) => ['ul', { class: node.attrs.tight === true ? 'tight' : null }, 0],
    },
    ordered_list: {
      attrs: {
        order: { default: 1, validate: 'number' },
        tight: { default: true },
        delimiter: { default: '.', validate: 'string' },
      },
      content: 'list_item+',
      group: 'block',
      parseDOM: [
        {
          tag: 'ol',
          getAttrs: (dom) => ({ order: dom.hasAttribute('start') ? Number(dom.getAttribute('start')) || 1 : 1 }),
        },
      ],
      toDOM: (node) => [
        'ol',
        { start: node.attrs.order === 1 ? null : node.attrs.order, class: node.attrs.tight === true ? 'tight' : null },
        0,
      ],
    },
    list_item: {
      // A checklist item's box: null for none, else whether it is ticked.
      attrs: { checked: { default: null } },
      content: 'block+',
      defining: true,
      parseDOM: [{ tag: 'li' }],
      toDOM: (node) => [
        'li',
        node.attrs.checked === null ? {} : { class: 'task', 'data-checked': String(node.attrs.checked) },
        0,
      ],
    },
    ...tables,
    text: { group: 'inline' },
    hard_break: {
      inline: true,
      group: 'inline',
      selectable: false,
      // A line break in a paragraph is a new line in code, and back (turning one into the other).
      linebreakReplacement: true,
      parseDOM: [{ tag: 'br' }],
      toDOM: () => ['br'],
    },
    mention: {
      // A person (`user`), a page (`doc`) or a file put in the workspace (`image`, shown; `file`,
      // linked to), by id, and the name it was written with.
      attrs: {
        kind: { default: 'user', validate: 'string' },
        id: { validate: 'string' },
        label: { default: '', validate: 'string' },
      },
      inline: true,
      group: 'inline',
      atom: true,
      parseDOM: [
        {
          tag: 'span.mention[data-id]',
          getAttrs: (dom) => {
            const id = parseUuid(dom.dataset.id ?? '')
            if (id === null) return false
            const kind = dom.dataset.kind
            return { kind: isMentionKind(kind) ? kind : 'user', id, label: dom.dataset.label ?? '' }
          },
        },
      ],
      toDOM: (node) => [
        'span',
        { class: 'mention', 'data-kind': node.attrs.kind, 'data-id': node.attrs.id, 'data-label': node.attrs.label },
        `@${String(node.attrs.label)}`,
      ],
    },
  },
  marks: {
    link: {
      // `auto`: the address shown as itself (`https://…`, `<https://…>`).
      attrs: {
        href: { validate: 'string' },
        title: { default: null },
        auto: { default: false },
      },
      inclusive: false,
      parseDOM: [
        {
          tag: 'a[href]',
          getAttrs: (dom) => {
            const href = dom.getAttribute('href') ?? ''
            return linkable(href) ? { href, title: dom.getAttribute('title') } : false
          },
        },
      ],
      // An address shown as itself reads left to right, wherever it stands, as on the formatted page.
      toDOM: (mark) => [
        'a',
        { href: mark.attrs.href, title: mark.attrs.title, dir: mark.attrs.auto ? 'ltr' : null },
        0,
      ],
    },
    em: {
      parseDOM: [{ tag: 'em' }, { tag: 'i' }, { style: 'font-style=italic' }],
      toDOM: () => ['em', 0],
    },
    strong: {
      parseDOM: [{ tag: 'strong' }, { tag: 'b' }],
      toDOM: () => ['strong', 0],
    },
    strike: {
      parseDOM: [{ tag: 's' }, { tag: 'del' }, { tag: 'strike' }],
      toDOM: () => ['s', 0],
    },
    code: {
      code: true,
      parseDOM: [{ tag: 'code' }],
      toDOM: () => ['code', 0],
    },
  },
})

const N = schema.nodes
const M = schema.marks

// --- Reading: the tokens markdown-it reads the text as, made blocks and marks. ---

// A checklist item's box is its `checked`; the item's text starts after the box and its spaces.
md.core.ruler.before('text_join', 'checklists', (state) => {
  const tokens = state.tokens
  for (let i = 0; i < tokens.length; i++) {
    const box = checklistBox(tokens, i)
    if (box === null) continue
    tokens[i]!.meta = { checked: box.done }
    box.text.content = box.text.content.slice(box.length).replace(/^\s+/, '')
  }
})

md.core.ruler.push(
  'mentions',
  mentionsRule((state, kind, id, name) => {
    const token = new state.Token('mention', '', 0)
    // `written`: the text before a mention after it, as `markdown.ts` reads it.
    token.meta = { kind, id, label: name, written: name }
    return token
  }),
)

/** How a textblock's lines are read and written: a heading and a cell are one line each. */
type Mode = 'paragraph' | 'heading' | 'cell'

/** A list's tightness, as markdown-it marks it: its items' paragraphs hidden. */
function tightAt(tokens: readonly Token[], open: number): boolean {
  const level = tokens[open]!.level
  for (let i = open + 1; i < tokens.length; i++) {
    const t = tokens[i]!
    if (t.level === level) break
    if (t.type === 'paragraph_open' && t.level === level + 2) return t.hidden
  }
  return true
}

function alignOf(token: Token): Align {
  const style = String(token.attrGet('style') ?? '')
  const align = /^text-align:(left|center|right)$/.exec(style)?.[1]
  return (align ?? null) as Align
}

const EMPHASIS: Record<string, MarkType> = { em: M.em, strong: M.strong, s: M.strike }

/** A textblock's content from its inline token. */
function inlineOf(token: Token, mode: Mode): Node[] {
  const out: Node[] = []
  // Emphasis can be nested in itself (`*a *b* c*`): a mark holds while any of it is open.
  const depth = new Map<MarkType, number>()
  let link: Mark | null = null
  const marks = (): readonly Mark[] => {
    let set: readonly Mark[] = Mark.none
    for (const [type, n] of depth) if (n > 0) set = type.create().addToSet(set)
    return link === null ? set : link.addToSet(set)
  }
  for (const child of token.children ?? []) {
    const [kind, end] = child.type.split(/_(?=open$|close$)/) as [string, string | undefined]
    if (end !== undefined && Object.hasOwn(EMPHASIS, kind)) {
      const type = EMPHASIS[kind]!
      depth.set(type, (depth.get(type) ?? 0) + (end === 'open' ? 1 : -1))
      continue
    }
    switch (child.type) {
      case 'text':
        if (child.content !== '') out.push(schema.text(child.content, marks()))
        break
      case 'code_inline':
        if (child.content !== '') out.push(schema.text(child.content, M.code.create().addToSet(marks())))
        break
      case 'softbreak':
      case 'hardbreak':
        out.push(mode === 'paragraph' ? N.hard_break.create() : schema.text(' ', marks()))
        break
      case 'link_open':
        link = M.link.create({
          href: child.attrGet('href') ?? '',
          title: child.attrGet('title') || null,
          auto: child.markup === 'linkify' || child.markup === 'autolink',
        })
        break
      case 'link_close':
        link = null
        break
      case 'mention': {
        const { kind: which, id, label } = child.meta as { kind: string; id: string; label: string }
        out.push(N.mention.create({ kind: which, id, label }, null, marks().filter(onMention)))
        break
      }
    }
  }
  return mode === 'paragraph' ? withoutBlankMarks(out) : out
}

/** The marks a mention may have: none of a link's or code's. */
function onMention(mark: Mark): boolean {
  return mark.type !== M.link && mark.type !== M.code
}

const NBSP = ' '

/** A line that is only a no-break space is an empty one, as `&nbsp;` writes one. */
function withoutBlankMarks(nodes: Node[]): Node[] {
  return nodes.filter((node, i) => {
    if (!node.isText || node.text !== NBSP) return true
    const before = nodes[i - 1]
    const after = nodes[i + 1]
    return !(
      (before === undefined || before.type === N.hard_break) &&
      (after === undefined || after.type === N.hard_break)
    )
  })
}

/** A block being read: its type and attributes, and its content so far. */
interface Open {
  type: NodeType
  attrs: Attrs | null
  content: Node[]
  token: Token
}

const OPENED: Record<string, NodeType> = {
  paragraph_open: N.paragraph,
  heading_open: N.heading,
  blockquote_open: N.blockquote,
  bullet_list_open: N.bullet_list,
  ordered_list_open: N.ordered_list,
  list_item_open: N.list_item,
  table_open: N.table,
  tr_open: N.table_row,
  th_open: N.table_header,
  td_open: N.table_cell,
}

const CLOSED = new Set([
  'paragraph_close',
  'heading_close',
  'blockquote_close',
  'bullet_list_close',
  'ordered_list_close',
  'list_item_close',
  'table_close',
  'tr_close',
  'th_close',
  'td_close',
])

function attrsOf(tokens: readonly Token[], i: number): Attrs | null {
  const t = tokens[i]!
  switch (t.type) {
    case 'heading_open':
      return { level: Number(t.tag.slice(1)) }
    case 'bullet_list_open':
      return { bullet: t.markup, tight: tightAt(tokens, i) }
    case 'ordered_list_open':
      return { order: Number(t.attrGet('start') ?? 1), delimiter: t.markup, tight: tightAt(tokens, i) }
    case 'list_item_open':
      return { checked: (t.meta as { checked?: boolean } | null)?.checked ?? null }
    case 'th_open':
    case 'td_open':
      return { align: alignOf(t) }
    default:
      return null
  }
}

function made(type: NodeType, attrs: Attrs | null, content: readonly Node[]): Node {
  return type.createAndFill(attrs, content) ?? type.create(attrs, content)
}

/** A top-level block as markdown-it reads it: the token it starts with, and how its text ends. */
interface Read {
  node: Node
  token: Token
  ending: Ending
}

/** How a block's text ends: in fenced code never closed, which takes in every line after it
 * (`page`), or in such code in a list's item and in no quote, which takes in the blank lines after
 * it, up to a line that starts further left (`list`); else as any block does (null). */
type Ending = 'page' | 'list' | null

/** The page's blocks, as markdown-it reads it. */
function blocksOf(tokens: readonly Token[]): Read[] {
  const blocks: Read[] = []
  const stack: Open[] = []
  // The block's last leaf so far, and whether it is in a quote.
  let leaf: Token | null = null
  let quoted = false
  const add = (node: Node, token: Token) => {
    const open = stack.at(-1)
    if (open !== undefined) {
      open.content.push(node)
      return
    }
    let ending: Ending = null
    if (leaf?.type === 'fence' && !quoted && leaf.map![1] === token.map![1] && !closed(leaf)) {
      ending = leaf === token ? 'page' : 'list'
    }
    blocks.push({ node, token, ending })
  }
  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i]!
    if (t.type === 'inline' || t.type === 'fence' || t.type === 'code_block' || t.type === 'hr') {
      leaf = t
      quoted = stack.some((open) => open.type === N.blockquote)
    }
    const type = OPENED[t.type]
    if (type !== undefined) {
      stack.push({ type, attrs: attrsOf(tokens, i), content: [], token: t })
    } else if (CLOSED.has(t.type)) {
      const open = stack.pop()!
      add(made(open.type, open.attrs, open.content), open.token)
    } else if (t.type === 'inline') {
      const open = stack.at(-1)!
      if (open.type === N.table_header || open.type === N.table_cell) {
        open.content.push(N.paragraph.create(null, inlineOf(t, 'cell')))
      } else {
        open.content.push(...inlineOf(t, open.type === N.heading ? 'heading' : 'paragraph'))
      }
    } else if (t.type === 'fence' || t.type === 'code_block') {
      const text = t.content.endsWith('\n') ? t.content.slice(0, -1) : t.content
      add(N.code_block.create({ params: t.type === 'fence' ? t.info : '' }, text === '' ? null : schema.text(text)), t)
    } else if (t.type === 'hr') {
      add(N.horizontal_rule.create(), t)
    }
  }
  return blocks
}

/** Whether fenced code (in no quote) has its closing line. markdown-it reads its lines from the one
 * after the opening to the one before the closing, each ending with its line break, but the page's
 * last line without one (which has more than spaces: markdown-it drops a last line of spaces). */
function closed(fence: Token): boolean {
  const [from, to] = fence.map!
  if (fence.content !== '' && !fence.content.endsWith('\n')) return false
  return to - from === fence.content.split('\n').length + 1
}

// --- Where each block was read from, to write it back as it was. ---

/** A page as it was read. */
interface Page {
  /** The text before its first block (blank lines). */
  prefix: string
  /** Whether the text ended with a line break. */
  newline: boolean
  /** How its lines end ("\n", "\r\n" or "\r"): blocks written afresh in it end theirs alike. */
  eol: string
  blocks: readonly Node[]
  sources: Source[]
}

/** A block as it was read. */
interface Source {
  page: Page
  /** Its place among the page's blocks. */
  index: number
  /** Its text, each character as written. */
  text: string
  /** The text from its end to the next block's start (blank lines), or to the page's end. */
  after: string
  /** How its text ends: fenced code left open takes in what is written after it. */
  ending: Ending
  /** It starts with a space or a tab, which a list before it would take as its own. */
  indented: boolean
  /** The list its first line would carry on, after one: a list's own, or a table's that starts with
   * a bullet (`* A | B`, a table as markdown-it reads a page's block). */
  lead: { type: NodeType; bullet: string } | null
}

const sources = new WeakMap<Node, Source>()

/** A page's text as a document. */
export function readPage(text: string): Node {
  const env: Env = {}
  const blocks = blocksOf(md.parse(text, env))
  // A page of blank lines is an empty paragraph, written as those lines while it stays empty.
  const nodes = blocks.length > 0 ? blocks.map((b) => b.node) : [N.paragraph.create()]
  const doc = N.doc.create(null, nodes)
  // Links that point to definitions elsewhere would lose them: the page is written afresh.
  if (env.references !== undefined && Object.keys(env.references).length > 0) return doc
  // Where each line starts, its breaks as markdown-it reads them.
  const starts = [0]
  for (const end of text.matchAll(/\r\n?|\n/g)) starts.push(end.index + end[0].length)
  const at = (line: number) => (line < starts.length ? starts[line]! : text.length)
  const spans = blocks.map(({ token }) => [at(token.map![0]), at(token.map![1])] as const)
  const page: Page = {
    prefix: text.slice(0, spans[0]?.[0] ?? text.length),
    newline: /[\r\n]$/.test(text),
    eol: /\r\n?|\n/.exec(text)?.[0] ?? '\n',
    blocks: nodes,
    sources: [],
  }
  const list: Source[] = nodes.map((_, index) => {
    const [from, to] = spans[index] ?? [text.length, text.length]
    const own = text.slice(from, to)
    return {
      page,
      index,
      text: own,
      after: text.slice(to, spans[index + 1]?.[0] ?? text.length),
      ending: blocks[index]?.ending ?? null,
      indented: /^[ \t]/.test(own),
      lead: nodes[index]!.type === N.horizontal_rule ? null : leadOf(own),
    }
  })
  page.sources = list
  nodes.forEach((node, i) => sources.set(node, list[i]!))
  return doc
}

// --- Writing ---

/** The document's text: each block not changed since its page was read as it was written, the
 * others afresh (`canonical`). Empty paragraphs at the end are not written. */
export function writePage(doc: Node): string {
  return write(doc, true)
}

/** The document written afresh, every block. */
export function freshPage(doc: Node): string {
  return write(doc, false)
}

/** A block written: its type, the bullet it was written with if a list, and where it was read
 * from if written as read. */
interface Written {
  type: NodeType
  marker: string | null
  source: Source | null
  /** It follows the block it followed as read. */
  follows: boolean
}

function write(doc: Node, kept: boolean): string {
  let page: Page | undefined
  for (let i = 0; kept && i < doc.childCount && page === undefined; i++) page = sources.get(doc.child(i))?.page
  // Empty paragraphs at the end (as written: spaces only are none) aren't written.
  let count = doc.childCount
  while (
    count > 0 &&
    !(kept && sources.has(doc.child(count - 1))) &&
    isEmptyParagraph(canonicalTop(doc.child(count - 1)))
  ) {
    count--
  }
  const eol = page?.eol ?? '\n'
  let out = ''
  let last: Written | null = null
  // Where the next block was in the page as read.
  let next = 0
  for (let i = 0; i < count; i++) {
    const node = doc.child(i)
    let source = kept ? (sources.get(node) ?? null) : null
    if (source === null && page !== undefined && page.blocks[next]?.eq(node) === true) {
      // Changed and changed back (Undo): as it was read.
      source = page.sources[next]!
      sources.set(node, source)
    }
    const follows: boolean =
      source !== null &&
      (last === null ? source.index === 0 : last.source?.page === source.page && last.source.index + 1 === source.index)
    // As read only where it reads as itself: fenced code left open only last; a block that starts
    // with a space, or with a list's bullet after a list of that kind and bullet, only after the
    // block it followed.
    if (
      source !== null &&
      ((source.ending === 'page' && i < count - 1) ||
        (!follows && (source.indented || clashes(source.lead?.type, source.lead?.bullet ?? null, last))))
    ) {
      source = null
    }
    let text: string
    let marker: string | null
    if (source !== null) {
      text = source.text
      marker = bulletOf(node)
    } else {
      const block = canonicalTop(node)
      marker = bulletOf(block)
      if (clashes(block.type, marker, last)) marker = otherBullet(block.type, marker!)
      text = freshText(block, marker)
      if (eol !== '\n') text = text.replace(/\n/g, eol)
    }
    // Between blocks, the blank lines that were there: after the block before, or before this one,
    // where that block was written as read. Else a blank line; but none after code left open in a
    // list's item, which would take it in: the block starts on the next line, further left, which
    // ends the code and the list.
    if (last === null) {
      if (source !== null && follows) out += source.page.prefix
    } else if (follows) {
      out += last.source!.after
    } else if (last.source?.ending === 'list') {
      if (!/[\r\n]$/.test(out)) out += eol
    } else {
      const before = source === null ? undefined : gapBefore(source)
      const gap = [last.source?.after, before].find((g) => g !== undefined && /[\r\n]$/.test(g))
      if (gap === undefined) {
        out += separator(out, eol)
      } else {
        if (!/[\r\n]$/.test(out)) out += eol
        // After a line ended by "\r" alone, a "\n" would make "\r\n", that line's end.
        out += out.endsWith('\r') && gap.startsWith('\n') ? `\r${gap.slice(1)}` : gap
      }
    }
    out += text
    if (source !== null) next = source.index + 1
    else next += 1
    last = { type: node.type, marker, source, follows }
  }
  if (last?.source != null && last.source.index === last.source.page.sources.length - 1) {
    out += last.source.after
  } else {
    // A block moved to the end, written as read, leaves behind the blank lines it had before the
    // block after it (markdown-it counts them in a list's last item), unless they are code's (left
    // open in the item); its last line keeps its end (markdown-it drops a last line of spaces
    // without one, which code left open in a quote would lose).
    if (last?.source != null && !last.follows && last.source.ending === null) {
      out = out.replace(/(\r\n|\r|\n)[ \t\r\n]*$/, '$1')
    }
    if (page?.newline === true && out !== '' && !/[\r\n]$/.test(out)) out += eol
  }
  return out
}

/** The blank lines before a block as it was read. */
function gapBefore(source: Source): string {
  return source.index === 0 ? source.page.prefix : source.page.sources[source.index - 1]!.after
}

function isEmptyParagraph(node: Node): boolean {
  return node.type === N.paragraph && node.childCount === 0
}

/** What goes between a block and the one after it: a blank line, its lines ended by `eol`. (After a
 * line ended by "\r" alone, "\n" would make "\r\n", the same line's end.) */
function separator(out: string, eol: string): string {
  if (out === '' || /(^|\n|\r(?!\n))[ \t]*(\r\n|\r|\n)$/.test(out)) return ''
  if (out.endsWith('\r')) return eol === '\n' ? '\r' : eol
  return /[\r\n]$/.test(out) ? eol : eol + eol
}

/** A list's bullet (or an ordered list's `.` or `)`). */
function bulletOf(node: Node): string | null {
  if (node.type === N.bullet_list) return String(node.attrs.bullet)
  if (node.type === N.ordered_list) return String(node.attrs.delimiter)
  return null
}

/** The list a line would carry on (`Source.lead`): its bullet, or its number's `.` or `)`. */
function leadOf(text: string): Source['lead'] {
  const item = /^(?:([-*+])|[0-9]{1,9}([.)]))(?:[ \t]|[\r\n]|$)/.exec(text)
  if (item === null) return null
  return item[1] !== undefined ? { type: N.bullet_list, bullet: item[1] } : { type: N.ordered_list, bullet: item[2]! }
}

/** Whether a list of `type` with `bullet` right after the block `last` would be read as part of it:
 * `last` is a list of its kind written with that bullet. */
function clashes(type: NodeType | undefined, bullet: string | null, last: Written | null): boolean {
  return bullet !== null && last !== null && last.type === type && last.marker === bullet
}

/** The bullet a list of `type` takes instead of `bullet`. */
function otherBullet(type: NodeType, bullet: string): string {
  if (type === N.bullet_list) return bullet === '-' ? '*' : '-'
  return bullet === '.' ? ')' : '.'
}

/** `list` with `bullet`. */
function withBullet(list: Node, bullet: string): Node {
  return list.type.create(
    { ...list.attrs, [list.type === N.bullet_list ? 'bullet' : 'delimiter']: bullet },
    list.content,
  )
}

/** Each top-level block's canonical form, and that form's text with each bullet it was written with. */
const canonicals = new WeakMap<Node, Node>()
const texts = new WeakMap<Node, Map<string | null, string>>()

function canonicalTop(node: Node): Node {
  let block = canonicals.get(node)
  if (block === undefined) canonicals.set(node, (block = canonicalBlock(node)))
  return block
}

function freshText(block: Node, marker: string | null): string {
  let known = texts.get(block)
  if (known === undefined) texts.set(block, (known = new Map()))
  let text = known.get(marker)
  if (text === undefined) {
    text = blockText(marker === null || marker === bulletOf(block) ? block : withBullet(block, marker), null)
    known.set(marker, text)
  }
  return text
}

// --- What a block reads back as (`canonical`). ---

/** The document as its Markdown, written afresh, reads back. */
export function canonical(doc: Node): Node {
  const blocks = canonicalChildren(doc)
  while (blocks.length > 1 && isEmptyParagraph(blocks.at(-1)!)) blocks.pop()
  return N.doc.create(null, blocks)
}

/** A container's blocks as they read back: a list right after one of its kind with its bullet
 * takes another. */
function canonicalChildren(container: Node): Node[] {
  const out: Node[] = []
  container.forEach((child) => {
    const block = canonicalBlock(child)
    const before = out.at(-1)
    const bullet = bulletOf(block)
    const clash = before !== undefined && before.type === block.type && bullet !== null && bulletOf(before) === bullet
    out.push(clash ? withBullet(block, otherBullet(block.type, bullet)) : block)
  })
  return out
}

function canonicalBlock(node: Node): Node {
  switch (node.type) {
    case N.paragraph:
      return N.paragraph.create(null, canonicalInline(node, 'paragraph'))
    case N.heading: {
      const level = Math.min(6, Math.max(1, Math.trunc(Number(node.attrs.level)) || 1))
      return N.heading.create({ level }, canonicalInline(node, 'heading'))
    }
    case N.code_block: {
      const text = readable(node.textContent).replace(/\r\n?/g, '\n')
      let params = readable(oneLine(String(node.attrs.params)))
      // A fence of tildes (the params have a backtick) would take a tilde that starts them.
      if (params.includes('`') && params.startsWith('~')) params = ` ${params}`
      return N.code_block.create({ params }, text === '' ? null : schema.text(text))
    }
    case N.blockquote:
      return N.blockquote.create(null, canonicalChildren(node))
    case N.bullet_list:
    case N.ordered_list:
      return canonicalList(node)
    case N.table:
      return canonicalTable(node)
    default:
      return node
  }
}

function canonicalList(node: Node): Node {
  const items: Node[] = []
  node.forEach((item) => {
    const children = canonicalChildren(item)
    const checked = children[0]?.type === N.paragraph ? item.attrs.checked : null
    items.push(N.list_item.create({ checked: checked === null ? null : checked === true }, children))
  })
  // Tight, a list shows its items' paragraphs without a paragraph's room. Its items and their blocks
  // are written one line after another (`compact`), which only blocks that can follow each other so
  // keep apart; else with blank lines between, which make it loose, unless there is none to write
  // (one item of one block). Without paragraphs of its items' own (an item of an empty paragraph
  // alone is written as its bullet, without one), a list shows the same either way: it reads back as
  // tight.
  const tight =
    !items.some((item) => !bare(item) && item.content.content.some((child) => child.type === N.paragraph)) ||
    (items.length === 1 && items[0]!.childCount === 1) ||
    (node.attrs.tight === true && items.every(compact))
  if (node.type === N.bullet_list) {
    const bullet = ['-', '*', '+'].includes(String(node.attrs.bullet)) ? node.attrs.bullet : '-'
    return N.bullet_list.create({ tight, bullet }, items)
  }
  const order = Math.min(LAST_NUMBER, Math.max(0, Math.trunc(Number(node.attrs.order)) || 0))
  const delimiter = node.attrs.delimiter === ')' ? ')' : '.'
  return N.ordered_list.create({ tight, order, delimiter }, items)
}

/** Whether an item's blocks can be written one line after another. */
function compact(item: Node): boolean {
  for (let i = 1; i < item.childCount; i++) if (!followsTightly(item.child(i - 1), item.child(i))) return false
  return true
}

/** An item written as only its bullet (`-`, `1.`): its one block an empty paragraph. */
function bare(item: Node): boolean {
  return item.childCount === 1 && isEmptyParagraph(item.firstChild!) && item.attrs.checked === null
}

/** Whether `next`, written on the line after `before` (in a tight list's item), is read as a block
 * of its own: a paragraph would carry on a paragraph, a quote or a list before it, and a table's
 * rows take any line. A table carries on a quote or a list too, and after a paragraph's line with a
 * `|` a first row of dashes would be read as that line's table. */
function followsTightly(before: Node, next: Node): boolean {
  const open = before.type === N.heading || before.type === N.code_block || before.type === N.horizontal_rule
  switch (next.type) {
    case N.paragraph:
    case N.table:
      return open
    case N.heading:
    case N.code_block:
    case N.horizontal_rule:
      return true
    case N.blockquote:
      return before.type !== N.blockquote
    case N.bullet_list:
    case N.ordered_list: {
      if (open) return true
      // A list can break into a paragraph only with a first item that isn't empty, numbered 1.
      const first = next.firstChild!
      return !bare(first) && (next.type === N.bullet_list || next.attrs.order === 1)
    }
    default:
      return false
  }
}

/** A table as Markdown writes it: every row as many cells as the widest, the first row the
 * header's, each column lined up as its header cell is. A cell that spans columns or rows (pasted)
 * keeps its text in its first place, and the places it spanned are empty. */
function canonicalTable(node: Node): Node {
  const grid: { cell: Node; first: boolean }[][] = []
  node.forEach((row, _, r) => {
    const places = (grid[r] ??= [])
    let c = 0
    row.forEach((cell) => {
      while (places[c] !== undefined) c++
      const columns = Math.max(1, Math.trunc(Number(cell.attrs.colspan)) || 1)
      const rows = Math.max(1, Math.trunc(Number(cell.attrs.rowspan)) || 1)
      for (let dr = 0; dr < rows && r + dr < node.childCount; dr++) {
        for (let dc = 0; dc < columns; dc++) (grid[r + dr] ??= [])[c + dc] = { cell, first: dr === 0 && dc === 0 }
      }
      c += columns
    })
  })
  const width = Math.max(1, ...grid.map((places) => places.length))
  const aligns: Align[] = []
  for (let c = 0; c < width; c++) {
    const align = grid[0]?.[c]?.cell.attrs.align as unknown
    aligns.push(typeof align === 'string' && ALIGNS.includes(align) ? (align as Align) : null)
  }
  const rows = grid.map((places, r) => {
    const type = r === 0 ? N.table_header : N.table_cell
    const cells: Node[] = []
    for (let c = 0; c < width; c++) {
      const place = places[c]
      const text = place?.first === true && place.cell.firstChild?.isTextblock === true ? place.cell.firstChild : null
      const content = text === null ? [] : canonicalInline(text, 'cell')
      cells.push(type.create({ align: aligns[c] }, N.paragraph.create(null, content)))
    }
    return N.table_row.create(null, cells)
  })
  return N.table.create(null, rows)
}

// --- A textblock's inline content as it reads back, a character at a time. ---

/** A character of a line, or a mention, with its marks. */
interface Unit {
  char: string | null
  mention: Node | null
  marks: readonly Mark[]
}

const EMPHASES: readonly MarkType[] = [M.em, M.strong, M.strike]

/** Whitespace, as markdown-it tells it around bold and italic. */
function white(char: string): boolean {
  return md.utils.isWhiteSpace(char.codePointAt(0)!)
}

/** Punctuation and symbols, as markdown-it tells them around bold and italic. */
function punct(char: string): boolean {
  const code = char.codePointAt(0)!
  return md.utils.isMdAsciiPunct(code) || md.utils.isPunctChar(char)
}

function linkOf(marks: readonly Mark[]): Mark | undefined {
  return marks.find((m) => m.type === M.link)
}

function hasCode(marks: readonly Mark[]): boolean {
  return marks.some((m) => m.type === M.code)
}

const AUTOLINK = /^([a-zA-Z][a-zA-Z0-9+.-]{1,31}):([^<>\x00-\x20]*)$/
const EMAIL =
  /^([a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*)$/

/** Whether a link to `href` showing `text` can be written as its address (`<https://…>`). */
function autoWritable(href: string, text: string): boolean {
  if (AUTOLINK.test(href) && md.normalizeLink(href) === href && md.normalizeLinkText(href) === text) return true
  return EMAIL.test(text) && md.normalizeLink(`mailto:${text}`) === href && md.normalizeLinkText(text) === text
}

/** The line's units, as they read back. */
function canonicalLine(units: Unit[], mode: Mode): Unit[] {
  // A mention right after a letter, a digit or `_` gets a space: it would be read as text.
  for (let i = 0; i < units.length; i++) {
    const unit = units[i]!
    if (unit.mention === null) continue
    const before = writtenBefore(units, i)
    if (!startsWord(before, before.length)) units.splice(i++, 0, { char: ' ', mention: null, marks: unit.marks })
  }
  // Then, until none changes anything (each takes marks or units away, so they end): links shown as
  // their address, bold, italic and struck text, and the line's ends, as they can be written.
  for (let changed = true; changed; ) {
    const { nodes, starts } = nodesOf(units)
    changed = autoLinks(units, nodes, starts) || emphasisEdges(units, nodes, starts) || lineEnds(units)
  }
  // A line that is only a no-break space reads back as an empty one.
  if (mode === 'paragraph' && units.length === 1 && units[0]!.char === NBSP) units.length = 0
  return units
}

/** Links shown as their address stay so only where they can be written so: one text, marked alike
 * all along, that the address shows as; such a link has no title. True when one changed. */
function autoLinks(units: Unit[], nodes: readonly Node[], starts: readonly number[]): boolean {
  for (let i = 0; i < nodes.length; i++) {
    const link = linkOf(nodes[i]!.marks)
    if (link === undefined || link.attrs.auto !== true) continue
    let end = i + 1
    while (end < nodes.length && linkOf(nodes[end]!.marks)?.eq(link) === true) end++
    const node = nodes[i]!
    const auto =
      end === i + 1 && node.isText && !hasCode(node.marks) && autoWritable(String(link.attrs.href), node.text!)
    if (auto && link.attrs.title === null) {
      i = end - 1
      continue
    }
    const made = M.link.create({ ...link.attrs, auto, title: auto ? null : link.attrs.title })
    for (let u = starts[i]!; u < starts[end]!; u++) {
      units[u] = { ...units[u]!, marks: made.addToSet(link.removeFromSet(units[u]!.marks)) }
    }
    return true
  }
  return false
}

/** Bold, italic and struck text neither starts nor ends with whitespace where its delimiters are
 * written (`nesting`), as markdown-it would read them there as text (code keeps its own). True when
 * one changed. */
function emphasisEdges(units: Unit[], nodes: readonly Node[], starts: readonly number[]): boolean {
  let changed = false
  const strip = (u: number, type: MarkType): boolean => {
    const unit = units[u]!
    if (!spaceIn(unit) || !type.isInSet(unit.marks)) return false
    units[u] = unmarked(unit, type)
    return (changed = true)
  }
  const opened = new Map<Mark, number>()
  nesting(nodes).forEach((step, i) => {
    for (const mark of step.close) {
      const first = opened.get(mark)!
      if (!EMPHASES.includes(mark.type)) continue
      // Its first node's whitespace at the start, and its last node's at the end.
      for (let u = starts[first]!; u < starts[first + 1]! && strip(u, mark.type); u++);
      for (let u = starts[i]! - 1; u >= starts[i - 1]! && strip(u, mark.type); u--);
    }
    for (const mark of step.open) opened.set(mark, i)
  })
  return changed
}

/** Spaces and tabs at the line's ends go, as markdown-it drops them (but not inside a link or code,
 * which keep theirs). Other spaces at a paragraph's ends are written as `&#…;`. True when one went. */
function lineEnds(units: Unit[]): boolean {
  const plain = (u: Unit) =>
    (u.char === ' ' || u.char === '\t') && !u.marks.some((m) => m.type === M.link || m.type === M.code)
  const length = units.length
  while (units.length > 0 && plain(units[0]!)) units.shift()
  while (units.length > 0 && plain(units.at(-1)!)) units.pop()
  return units.length !== length
}

function unmarked(unit: Unit, type: MarkType): Unit {
  return { ...unit, marks: type.removeFromSet(unit.marks) }
}

/** A unit of whitespace that bold or italic can't start or end with. */
function spaceIn(unit: Unit): boolean {
  return unit.char !== null && white(unit.char) && !hasCode(unit.marks)
}

/** What markdown-it reads as written right before unit `i` (`markdown.ts`'s `written`): the last
 * text before it, a mention's being its name. */
function writtenBefore(units: readonly Unit[], i: number): string {
  for (let j = i - 1; j >= 0; j--) {
    const unit = units[j]!
    const text = unit.char ?? String(unit.mention?.attrs.label ?? '')
    if (text !== '') return text
  }
  return ''
}

/** Characters markdown-it reads as U+FFFD (NUL), or can't write as `&#…;` (control characters and
 * noncharacters), which may be needed to write the text beside bold or italic; and half a surrogate
 * pair, which the server can't take. */
const UNREADABLE =
  /[\0-\x08\x0B\x0E-\x1F\x7F-\x9F\uFDD0-\uFDEF\uFFFE\uFFFF]|[\uD83F\uD87F\uD8BF\uD8FF\uD93F\uD97F\uD9BF\uD9FF\uDA3F\uDA7F\uDABF\uDAFF\uDB3F\uDB7F\uDBBF\uDBFF][\uDFFE\uDFFF]|[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g

/** Text as it is written: each character markdown-it can't read back as itself is U+FFFD. */
function readable(text: string): string {
  return text.replace(UNREADABLE, '\uFFFD')
}

/** Text on one line: line breaks are spaces. */
function oneLine(text: string): string {
  return text.replace(/\r\n?|\n/g, ' ')
}

/** A textblock's lines of units: hard breaks end lines (a heading's and a cell's are spaces). */
function unitLines(block: Node, mode: Mode): Unit[][] {
  const lines: Unit[][] = [[]]
  const add = (text: string, marks: readonly Mark[]) => {
    // A line break in the text ends a line ("\r\n" is one).
    for (const char of readable(text).replace(/\r\n?/g, '\n')) {
      if (char !== '\n') lines.at(-1)!.push({ char, mention: null, marks })
      else if (mode === 'paragraph') lines.push([])
      else lines.at(-1)!.push({ char: ' ', mention: null, marks })
    }
  }
  block.forEach((child) => {
    if (child.type === N.hard_break) {
      if (mode === 'paragraph') lines.push([])
      else lines.at(-1)!.push({ char: ' ', mention: null, marks: Mark.none })
    } else if (child.type === N.mention) {
      // A name in brackets can't hold brackets or a line break; a mention of no one is its text.
      const label = readable(oneLine(String(child.attrs.label))).replace(/[[\]]/g, '')
      const kind = String(child.attrs.kind)
      const id = parseUuid(String(child.attrs.id))
      const marks = child.marks.filter(onMention)
      if (id === null || !isMentionKind(kind)) {
        add(`@${label}`, marks)
      } else {
        const mention = N.mention.create({ kind, id, label }, null, marks)
        lines.at(-1)!.push({ char: null, mention, marks })
      }
    } else if (child.isText) {
      add(
        child.text!,
        child.marks.map((m) => (m.type === M.link ? canonicalLink(m) : m)).filter((m) => m !== null),
      )
    }
  })
  return lines
}

/** A link as it reads back (its address as markdown-it keeps it, its title on one line), or null for
 * one to an address no link may have. */
function canonicalLink(mark: Mark): Mark | null {
  const href = md.normalizeLink(readable(String(mark.attrs.href)))
  if (!linkable(href)) return null
  const title = mark.attrs.title === null ? null : readable(oneLine(String(mark.attrs.title))) || null
  if (href === mark.attrs.href && title === mark.attrs.title) return mark
  return M.link.create({ ...mark.attrs, href, title })
}

/** A textblock's content as it reads back. */
function canonicalInline(block: Node, mode: Mode): Node[] {
  const out: Node[] = []
  unitLines(block, mode).forEach((line, i) => {
    if (i > 0) out.push(N.hard_break.create())
    out.push(...nodesOf(canonicalLine(line, mode)).nodes)
  })
  return out
}

/** Units made nodes again: characters with the same marks one text. `starts[i]` is where node `i`
 * starts among the units, and the last start where they end. */
function nodesOf(units: readonly Unit[]): { nodes: Node[]; starts: number[] } {
  const nodes: Node[] = []
  const starts: number[] = []
  let text = ''
  let start = 0
  let marks: readonly Mark[] = Mark.none
  const flush = () => {
    if (text === '') return
    nodes.push(schema.text(text, marks))
    starts.push(start)
    text = ''
  }
  units.forEach((unit, u) => {
    if (unit.mention !== null) {
      flush()
      nodes.push(unit.mention.mark(unit.marks))
      starts.push(u)
    } else if (text !== '' && Mark.sameSet(marks, unit.marks)) {
      text += unit.char
    } else {
      flush()
      text = unit.char!
      start = u
      marks = unit.marks
    }
  })
  flush()
  starts.push(units.length)
  return { nodes, starts }
}

// --- Writing blocks (canonical ones) as Markdown. ---

/** A block's Markdown, without a line break at its end; `marker` the bullet of the list item it is
 * first in, if any. */
function blockText(node: Node, marker: string | null): string {
  switch (node.type) {
    case N.paragraph:
      return paragraphText(node, true)
    case N.heading: {
      const text = lineText(node.content, 'heading', false, true, true)
      return '#'.repeat(Number(node.attrs.level)) + (text === '' ? '' : ` ${text}`)
    }
    case N.blockquote:
      return quoted(childrenText(node, false, null))
    case N.code_block:
      return codeText(node)
    case N.horizontal_rule:
      // `- ---` would be a rule, not a list item with one.
      return marker === '-' ? '***' : '---'
    case N.bullet_list:
    case N.ordered_list:
      return listText(node)
    case N.table:
      return tableText(node)
    default:
      return ''
  }
}

/** A paragraph's lines; `start` whether its first line starts a block (else it follows a box). */
function paragraphText(node: Node, start: boolean): string {
  const lines: Node[][] = [[]]
  node.forEach((child) => {
    if (child.type === N.hard_break) lines.push([])
    else lines.at(-1)!.push(child)
  })
  return lines
    .map((line, i) => {
      const text = lineText(Fragment.fromArray(line), 'paragraph', start || i > 0, i === 0, i === lines.length - 1)
      return text === '' ? '&nbsp;' : text
    })
    .join('\n')
}

/** A container's blocks from its `from`th, one after another: with a blank line between them, or
 * (`tight`) none. */
function childrenText(container: Node, tight: boolean, marker: string | null, from = 0): string {
  let out = ''
  container.forEach((child, _, i) => {
    if (i < from) return
    let text: string
    if (isEmptyParagraph(child)) {
      // A quote or an item of an empty paragraph alone is written empty.
      text = container.childCount === 1 && container.attrs.checked == null ? '' : '&nbsp;'
    } else if (child.type === N.horizontal_rule) {
      // Right after a line, `---` would make it a heading's, or a table's first line (`a \\| b`).
      text = (i === 0 && marker === '-') || (tight && i > 0) ? '***' : '---'
    } else {
      text = blockText(child, i === 0 ? marker : null)
    }
    out += (i === from ? '' : tight ? '\n' : '\n\n') + text
  })
  return out
}

function quoted(text: string): string {
  return text
    .split('\n')
    .map((line) => (line === '' ? '>' : `> ${line}`))
    .join('\n')
}

/** The largest number an ordered list's item can have (markdown-it reads nine digits at most). */
const LAST_NUMBER = 999_999_999

function listText(node: Node): string {
  let tight = node.attrs.tight === true
  node.forEach((item) => (tight &&= compact(item)))
  const items: string[] = []
  node.forEach((item, _, i) => {
    const number = Math.min(Number(node.attrs.order) + i, LAST_NUMBER)
    const marker = node.type === N.bullet_list ? String(node.attrs.bullet) : `${number}${String(node.attrs.delimiter)}`
    items.push(itemText(item, marker, tight))
  })
  return items.join(tight ? '\n' : '\n\n')
}

/** A line markdown-it reads as a rule: three or more of `-`, `*` or `_`, alone with spaces. */
const RULE = /^[ \t]*([-*_])(?:[ \t]*\1){2,}[ \t]*$/

function itemText(item: Node, marker: string, tight: boolean): string {
  const checked = item.attrs.checked as boolean | null
  let text: string
  if (checked === null) {
    text = childrenText(item, tight, marker)
  } else {
    // The box, then the first paragraph's text, which doesn't start a block there.
    const box = checked ? '[x]' : '[ ]'
    const first = item.firstChild!
    text = isEmptyParagraph(first) ? box : `${box} ${paragraphText(first, false)}`
    if (item.childCount > 1) text += (tight ? '\n' : '\n\n') + childrenText(item, tight, null, 1)
  }
  if (text === '') return marker
  const lines = text.split('\n')
  // Items whose first block is an item with nothing in it, `- - -`, would be read as a rule: the
  // last one gets an empty line (`&nbsp;`), which reads as nothing too.
  if (item.firstChild!.type !== N.horizontal_rule && (RULE.test(lines[0]!) || RULE.test(`${marker} ${lines[0]!}`))) {
    lines[0] += ' &nbsp;'
  }
  const indent = ' '.repeat(marker.length + 1)
  return lines.map((line, i) => (i === 0 ? `${marker} ${line}` : line === '' ? '' : indent + line)).join('\n')
}

function codeText(node: Node): string {
  const text = node.textContent
  const params = String(node.attrs.params)
  const char = params.includes('`') ? '~' : '`'
  let longest = 0
  for (const run of text.matchAll(char === '`' ? /`+/g : /~+/g)) longest = Math.max(longest, run[0].length)
  const fence = char.repeat(Math.max(3, longest + 1))
  return `${fence}${params}\n${text === '' ? '' : `${text}\n`}${fence}`
}

function tableText(node: Node): string {
  const rows: string[] = []
  const aligns: Align[] = []
  node.forEach((row, _, r) => {
    const cells: string[] = []
    row.forEach((cell) => {
      cells.push(lineText(cell.firstChild!.content, 'cell', false, true, true).replace(/\|/g, '\\|'))
      if (r === 0) aligns.push(cell.attrs.align as Align)
    })
    rows.push(`| ${cells.join(' | ')} |`)
  })
  const rule = aligns.map((a) => (a === 'left' ? ':---' : a === 'right' ? '---:' : a === 'center' ? ':---:' : '---'))
  return [rows[0], `| ${rule.join(' | ')} |`, ...rows.slice(1)].join('\n')
}

// --- A line of text: its marks as delimiters around it, its text escaped where Markdown would read
// it otherwise. ---

/** A piece of a line as written. */
interface Piece {
  kind: 'text' | 'code' | 'mention' | 'open' | 'close' | 'url' | 'link'
  out: string
  /** A text's text; an address's text. */
  raw: string
  /** An address's link: written `<…>` instead of bare. */
  href: string
  angle: boolean
}

function piece(kind: Piece['kind'], out: string, raw = ''): Piece {
  return { kind, out, raw, href: '', angle: false }
}

/** How far from node `i` the mark goes, in nodes. */
function extent(nodes: readonly Node[], i: number, mark: Mark): number {
  let end = i
  while (end < nodes.length && mark.isInSet(nodes[end]!.marks)) end++
  return end - i
}

/** The order marks open in: those going further first; of those going as far, a link last and bold
 * before italic (`**_both_**`), then as the schema has them (a node's marks are in the schema's
 * order, and sorting keeps the order of equals). */
function opening(nodes: readonly Node[], i: number, marks: readonly Mark[]): Mark[] {
  const rank = (mark: Mark) => (mark.type === M.link ? 2 : mark.type === M.strong ? 0 : 1)
  return [...marks].sort((a, b) => extent(nodes, i, b) - extent(nodes, i, a) || rank(a) - rank(b))
}

function destination(href: string): string {
  return /[\s<>]/.test(href) || href === '' ? `<${href.replace(/[<>\\]/g, '\\$&')}>` : href.replace(/[\\()]/g, '\\$&')
}

function linkEnd(mark: Mark): string {
  const title = mark.attrs.title === null ? '' : ` "${String(mark.attrs.title).replace(/[\\"]/g, '\\$&')}"`
  return `](${destination(String(mark.attrs.href))}${title})`
}

/** Code in backticks, more than any run in it. markdown-it takes a space off each end of code that
 * has one at both and isn't all spaces, so such code, and code that starts or ends with a backtick,
 * gets one more space each side. */
function codeSpan(text: string): string {
  const runs = new Set((text.match(/`+/g) ?? []).map((run) => run.length))
  let n = 1
  while (runs.has(n)) n++
  const fence = '`'.repeat(n)
  const pad = /^`|`$/.test(text) || (text.startsWith(' ') && text.endsWith(' ') && /[^ ]/.test(text)) ? ' ' : ''
  return `${fence}${pad}${text}${pad}${fence}`
}

function mentionText(node: Node): string {
  return `@[${escaped(String(node.attrs.label), false)}](${String(node.attrs.kind)}:${String(node.attrs.id)})`
}

/** Where a line's marks open and close: before node `i` (and after the last), the marks that close
 * there, inner ones first, and those that open, outer ones first, and a link written as its
 * address (`url`), which is only that node. Marks nest: one that ends closes those opened inside
 * it, and those go on open again. */
interface Step {
  close: Mark[]
  open: Mark[]
  url: Mark | null
}

function nesting(nodes: readonly Node[]): Step[] {
  const steps: Step[] = []
  const stack: Mark[] = []
  for (let i = 0; i <= nodes.length; i++) {
    const marks = i < nodes.length ? nodes[i]!.marks.filter((m) => m.type !== M.code) : []
    let keep = 0
    while (keep < stack.length && stack[keep]!.isInSet(marks)) keep++
    const step: Step = { close: stack.splice(keep).reverse(), open: [], url: null }
    const opens = marks.filter((m) => !m.isInSet(stack))
    for (const mark of opening(nodes, i, opens)) {
      if (mark.type === M.link && mark.attrs.auto === true && extent(nodes, i, mark) === 1) {
        step.url = mark
      } else {
        step.open.push(mark)
        stack.push(mark)
      }
    }
    steps.push(step)
  }
  return steps
}

/** The pieces of a line of (canonical) inline nodes. */
function piecesOf(nodes: readonly Node[]): Piece[] {
  const out: Piece[] = []
  // What each mark open was written with, to close it alike.
  const delimiters = new Map<Mark, string>()
  nesting(nodes).forEach((step, i) => {
    for (const mark of step.close) {
      out.push(piece('close', mark.type === M.link ? linkEnd(mark) : delimiters.get(mark)!))
    }
    // Bold and italic open with `*`, but with `_` where a `*` would be read in one run with another:
    // right after a `*` that closes, and after bold or italic opening with `*` at the same place.
    // (Three `*`s that open both would leave one open when the other closes, and markdown-it may
    // close that one with a `*` that opens later.)
    let opened: string | null = null
    for (const mark of step.open) {
      let delimiter = mark.type === M.link ? '[' : '~~'
      if (mark.type === M.em || mark.type === M.strong) {
        const before = out.at(-1)
        const char: string = (before?.kind === 'close' && before.out.startsWith('*')) || opened === '*' ? '_' : '*'
        delimiter = mark.type === M.strong ? char + char : char
        opened = char
      }
      delimiters.set(mark, delimiter)
      out.push(piece(mark.type === M.link ? 'link' : 'open', delimiter))
    }
    const node = nodes[i]
    if (node === undefined) return
    if (step.url !== null) {
      const p = piece('url', node.text!, node.text!)
      p.href = String(step.url.attrs.href)
      // An e-mail address is a link only in `<…>`.
      p.angle = md.normalizeLinkText(p.href) !== p.raw
      out.push(p)
    } else if (node.type === N.mention) {
      out.push(piece('mention', mentionText(node)))
    } else if (hasCode(node.marks)) {
      out.push(piece('code', codeSpan(node.text!)))
    } else {
      out.push(piece('text', '', node.text!))
    }
  })
  return out
}

const ENTITY = /^&(?:#[xX][0-9a-fA-F]{1,6}|#[0-9]{1,7}|[a-zA-Z][a-zA-Z0-9]{1,31});/

/** Text escaped where Markdown would read it otherwise: as emphasis, code, a link, an address, an
 * entity; at a line's start (`start`), as a block's start. */
function escaped(text: string, start: boolean): string {
  const chars = [...text]
  let out = ''
  let at = 0
  for (let i = 0; i < chars.length; i++) {
    const c = chars[i]!
    const before = chars[i - 1]
    const after = chars[i + 1]
    switch (c) {
      case '\\':
      case '`':
      case '*':
      case '[':
      case ']':
        out += `\\${c}`
        break
      case '_':
        out += before !== undefined && after !== undefined && word(before) && word(after) ? c : '\\_'
        break
      case '~':
        out += before === undefined || after === undefined || before === '~' || after === '~' ? '\\~' : c
        break
      case '<':
        out += after !== undefined && white(after) ? c : '\\<'
        break
      case '&':
        out += ENTITY.test(text.slice(at)) ? '\\&' : c
        break
      case ':':
        out += text.startsWith('//', at + 1) ? '\\:' : c
        break
      default:
        out += c
    }
    at += c.length
  }
  return start ? startEscaped(out, text) : out
}

/** A letter or digit: neither whitespace nor punctuation. */
function word(char: string): boolean {
  return !white(char) && !punct(char)
}

/** `out`, the escaped `text` that starts a line, escaped where the line would start a block: a
 * heading, a quote, a list item, a rule, a heading's underline, a table's line of dashes. */
function startEscaped(out: string, text: string): string {
  if (/^#{1,6}(?:[ \t]|$)/.test(text) || text.startsWith('>') || text.startsWith('-')) return `\\${out}`
  if (/^\+(?:[ \t]|$)/.test(text) || /^=+[ \t]*$/.test(text)) return `\\${out}`
  if (/^[|:][|:\- \t]*$/.test(text) && text.includes('-')) return `\\${out}`
  const number = /^([0-9]{1,9})([.)])(?:[ \t]|$)/.exec(text)
  if (number !== null) return `${number[1]!}\\${out.slice(number[1]!.length)}`
  return out
}

/** `char` as an entity, which reads as that character whatever is around it. */
function entity(char: string): string {
  return `&#x${char.codePointAt(0)!.toString(16).toUpperCase()};`
}

/** The first character of `text`, and the last. */
function firstChar(text: string): string {
  return String.fromCodePoint(text.codePointAt(0)!)
}

function lastChar(text: string): string {
  const low = text.charCodeAt(text.length - 1)
  return low >= 0xdc00 && low <= 0xdfff && text.length > 1 ? text.slice(-2) : text.slice(-1)
}

/** A line of inline nodes as Markdown. `start`: the line starts a block (its first text escaped as
 * one); `first` and `last`: the paragraph's first and last line, where markdown-it trims any
 * space, so other spaces there are written as entities. */
function lineText(content: Fragment, mode: Mode, start: boolean, first: boolean, last: boolean): string {
  const nodes: Node[] = []
  content.forEach((node) => nodes.push(node))
  const pieces = piecesOf(nodes)
  for (let i = 0; i < pieces.length; i++) {
    const p = pieces[i]!
    if (p.kind === 'text') p.out = escaped(p.raw, start && i === 0)
  }
  // Spaces markdown-it trims from a paragraph's ends (other than spaces and tabs, which are gone).
  const head = pieces[0]
  if (first && head?.kind === 'text' && /^\s/u.test(head.out)) head.out = entityAt(head.out, 'start')
  const tail = pieces.at(-1)
  if (last && tail?.kind === 'text' && /\s$/u.test(tail.out)) tail.out = entityAt(tail.out, 'end')
  for (let changed = true; changed; ) changed = flanked(pieces) || bareChecked(pieces)
  let text = pieces.map(written).join('')
  // A heading's text ending with `#`s after a space would lose them as its closing ones.
  if (mode === 'heading') {
    const closing = /(^|[ \t])(#+)$/.exec(text)
    if (closing !== null) text = `${text.slice(0, text.length - closing[2]!.length)}\\${closing[2]!}`
  }
  return text
}

function written(p: Piece): string {
  if (p.kind !== 'url') return p.out
  return p.angle ? `<${md.normalizeLinkText(p.href) === p.raw ? p.href : p.raw}>` : p.raw
}

/** Emphasis delimiters that markdown-it would read as such where they are: one that opens must be
 * left-flanking (not followed by whitespace, nor by punctuation unless after whitespace or
 * punctuation), one that closes right-flanking (the other way round); `_` opens or closes between
 * two letters or digits only where punctuation is on its other side. Where one isn't, the letter
 * beside it is written as an entity (an address in `<…>`). True when something changed. */
function flanked(pieces: Piece[]): boolean {
  let changed = false
  for (let i = 0; i < pieces.length; ) {
    const run = delimiterChar(pieces[i]!)
    if (run === null) {
      i++
      continue
    }
    let end = i
    while (end < pieces.length && delimiterChar(pieces[end]!) === run) end++
    const before = i > 0 ? lastChar(written(pieces[i - 1]!)) : ' '
    const after = end < pieces.length ? firstChar(written(pieces[end]!)) : ' '
    const left = !white(after) && (!punct(after) || white(before) || punct(before))
    const right = !white(before) && (!punct(before) || white(after) || punct(after))
    const canOpen = run === '_' ? left && (!right || punct(before)) : left
    const canClose = run === '_' ? right && (!left || punct(after)) : right
    const delimiters = pieces.slice(i, end)
    if (!canOpen && delimiters.some((p) => p.kind === 'open')) changed = punctuated(pieces, i - 1, 'end') || changed
    if (!canClose && delimiters.some((p) => p.kind === 'close')) changed = punctuated(pieces, end, 'start') || changed
    i = end
  }
  return changed
}

/** The delimiter character a piece is made of (`*`, `_` or `~`), if it is a delimiter. */
function delimiterChar(p: Piece): string | null {
  if (p.kind !== 'open' && p.kind !== 'close') return null
  const char = p.out[0]!
  return char === '*' || char === '_' || char === '~' ? char : null
}

/** Makes the end (or start) of piece `i` punctuation: its letter as an entity, an address in
 * `<…>`. */
function punctuated(pieces: Piece[], i: number, side: 'start' | 'end'): boolean {
  const p = pieces[i]
  if (p === undefined) return false
  if (p.kind === 'url') {
    if (p.angle) return false
    p.angle = true
    return true
  }
  if (p.kind !== 'text' || p.out === '') return false
  const c = side === 'end' ? lastChar(p.out) : firstChar(p.out)
  if (punct(c) || white(c)) return false
  p.out = entityAt(p.out, side)
  return true
}

/** `out` with its first (or last) character written as an entity. A `_` left bare beside it
 * (between two letters, `escaped`) is escaped then: it would be beside punctuation. */
function entityAt(out: string, side: 'start' | 'end'): string {
  if (side === 'start') {
    const c = firstChar(out)
    const rest = out.slice(c.length)
    return entity(c) + (rest.startsWith('_') ? `\\${rest}` : rest)
  }
  const c = lastChar(out)
  const rest = out.slice(0, -c.length)
  const bare = /(^|[^\\])(\\\\)*_$/.test(rest)
  return (bare ? `${rest.slice(0, -1)}\\_` : rest) + entity(c)
}

/** Addresses written bare only where markdown-it reads them back as the same link: no letter or
 * digit runs into them before, and they end where the link did. True when something changed. */
function bareChecked(pieces: Piece[]): boolean {
  let changed = false
  for (let i = 0; i < pieces.length; i++) {
    const p = pieces[i]!
    if (p.kind !== 'url' || p.angle) continue
    const before = i > 0 ? written(pieces[i - 1]!) : ''
    let after = ''
    for (let j = i + 1; j < pieces.length && after.length < 256; j++) after += written(pieces[j]!)
    // markdown-it reads the scheme from the text before `:`, and drops `*`s that end the address.
    const match = /[A-Za-z0-9+.-]$/.test(before) ? null : md.linkify.matchAtStart(p.raw + after)
    const url = match?.url.replace(/\*+$/, '') ?? ''
    if (url !== p.raw || md.normalizeLink(url) !== p.href || md.normalizeLinkText(url) !== p.raw) {
      p.angle = true
      changed = true
    }
  }
  return changed
}
