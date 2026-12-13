// What a page's editor draws on its blocks beyond their text (W7): each block in the direction of
// its first letter, as the formatted page reads it (`markdown.ts`: a quote's, a list's or a table's
// is that of the first letter inside; a block without one takes its parent's), a checklist item's
// box before its text, and the work items its text names as the formatted page shows them: a
// mention (`@WEB-12`) as a chip around the id, which stays text to edit, an id (`WEB-12`) as a
// link. A change works them out again only for the blocks it touched, and those around them, so a
// key on a long page costs what its own block costs; what the reader sees changing, only the work
// items whose look it changed. A block's direction is the block's own (`directed`), worked out
// when it is drawn and again when it changes: as decorations, one on each block of a long page,
// every key had the editor look through all of them for each block.
import { DOMSerializer, type DOMOutputSpec, type Node } from 'prosemirror-model'
import { Plugin, PluginKey, type EditorState, type Transaction } from 'prosemirror-state'
import {
  AddMarkStep,
  AddNodeMarkStep,
  AttrStep,
  RemoveMarkStep,
  RemoveNodeMarkStep,
  ReplaceAroundStep,
  ReplaceStep,
} from 'prosemirror-transform'
import { Decoration, DecorationSet, type NodeView, type NodeViewConstructor } from 'prosemirror-view'
import { firstStrong, taskChipParts, type Reader } from './markdown'
import { schema } from './page-doc'
import { startsWord } from './state/chat-rules'

const N = schema.nodes
const M = schema.marks

type Direction = 'rtl' | 'ltr'

/** The blocks the formatted page gives a direction (code reads left to right). */
const DIRECTED = new Set([
  N.paragraph,
  N.heading,
  N.blockquote,
  N.bullet_list,
  N.ordered_list,
  N.list_item,
  N.table,
  N.table_header,
  N.table_cell,
])

/** A work item mentioned (`@WEB-12`), as `markdown.ts` finds one: shown as a chip, which doesn't
 * decide its block's direction. */
const TASK_MENTION = /@[A-Z][A-Z0-9]{0,4}-[0-9]{1,9}(?![\p{Alphabetic}\p{N}_])/gu

/** `text` without the work items it mentions, `before` being what was written before it. */
function withoutTasks(text: string, before: string): string {
  if (!text.includes('@')) return text
  return text.replace(TASK_MENTION, (found, at: number) =>
    (at > 0 ? startsWord(text, at) : startsWord(before, before.length)) ? ' '.repeat(found.length) : found,
  )
}

/** The direction of a line's first strong letter, as the formatted page reads it: in its text and
 * its code, not in what it mentions. */
export function lineDirection(block: Node): Direction | null {
  let before = ''
  for (let i = 0; i < block.childCount; i++) {
    const child = block.child(i)
    if (child.isText) {
      const plain = !child.marks.some((m) => m.type === M.code || m.type === M.link)
      const direction = firstStrong(plain ? withoutTasks(child.text!, before) : child.text!)
      if (direction !== null) return direction
      before = child.text!
    } else {
      before = child.type === N.mention ? `@${String(child.attrs.label)}` : '\n'
    }
  }
  return null
}

/** The direction of a block's first strong letter (none in code). */
export function blockDirection(block: Node): Direction | null {
  if (block.isTextblock) return block.type.spec.code === true ? null : lineDirection(block)
  for (let i = 0; i < block.childCount; i++) {
    const direction = blockDirection(block.child(i))
    if (direction !== null) return direction
  }
  return null
}

/** A work item's id (`WEB-12`), as `markdown.ts` finds one: a key of up to five capitals and digits,
 * a dash, up to nine digits, and no letter or digit after. */
const REF = /([A-Z][A-Z0-9]{0,4})-([0-9]{1,9})(?![\p{Alphabetic}\p{N}_])/gu

/** A work item a line's text names: where, from the line's start; its id; and whether it is a
 * mention (`@WEB-12`, the `@` included) or an id alone. */
export interface Ref {
  from: number
  to: number
  ref: string
  key: string
  number: number
  mention: boolean
}

/** The work items a line names, as the formatted page finds them (`markdown.ts`): an id starting a
 * word, a mention if an `@` starting a word is right before it; not in code or a link. */
export function refsIn(block: Node): Ref[] {
  const out: Ref[] = []
  // What was written before the text at hand (its end is what counts).
  let before = ''
  let offset = 0
  for (let i = 0; i < block.childCount; i++) {
    const child = block.child(i)
    if (child.isText) {
      const text = child.text!
      if (!child.marks.some((m) => m.type === M.code || m.type === M.link)) {
        for (const match of text.matchAll(REF)) {
          const at = match.index
          const word = (i: number) => (i > 0 ? startsWord(text, i) : startsWord(before, before.length))
          const found = { ref: match[0], key: match[1]!, number: Number(match[2]), to: offset + at + match[0].length }
          if (at > 0 && text[at - 1] === '@') {
            // A mention, if its `@` starts a word; else neither a mention nor an id (`a@WEB-3`).
            if (word(at - 1)) out.push({ ...found, from: offset + at - 1, mention: true })
          } else if (word(at) && !(at === 0 && before.endsWith('@'))) {
            out.push({ ...found, from: offset + at, mention: false })
          }
        }
      }
      before = text
    } else {
      before = child.type === N.mention ? String(child.attrs.label) : '\n'
    }
    offset += child.nodeSize
  }
  return out
}

/** How a work item named looks to the reader: what its decorations are drawn from, so they are
 * drawn again when it changes. */
function lookOf(reader: Reader, ref: Ref): string {
  if (!ref.mention) return reader.taskLink(ref.ref) === null ? 'hidden' : 'link'
  const parts = taskChipParts(reader, ref.key, ref.number)
  return parts === null ? 'hidden' : `${parts.href}\n${parts.name}\n${parts.kind}\n${parts.title}`
}

/** The decorations of a work item a line at `start` names. */
function refDecorations(reader: Reader, start: number, ref: Ref, out: Decoration[]): void {
  const from = start + ref.from
  const to = start + ref.to
  const spec = { ref: ref.ref, mention: ref.mention, look: lookOf(reader, ref) }
  if (!ref.mention) {
    // Read left to right wherever it stands, as the formatted page's link.
    const attrs = spec.look === 'link' ? { class: 'ref-link', dir: 'ltr', 'data-ref': ref.ref } : { dir: 'ltr' }
    out.push(Decoration.inline(from, to, attrs, spec))
    return
  }
  const parts = taskChipParts(reader, ref.key, ref.number)
  if (parts === null) {
    out.push(Decoration.inline(from, to, { class: 'ref hid', dir: 'ltr' }, spec))
    out.push(Decoration.widget(to, () => hidden(), { side: 1, key: 'ref-hidden', ref: ref.ref }))
    return
  }
  out.push(Decoration.widget(from, () => kind(parts.kind), { side: 0, key: `ref-kind ${parts.kind}`, ref: ref.ref }))
  out.push(Decoration.inline(from, to, { class: 'ref', dir: 'ltr' }, spec))
  out.push(
    Decoration.widget(to, () => title(parts.href, parts.name, parts.title), {
      side: 1,
      key: `ref-title ${spec.look}`,
      ref: ref.ref,
    }),
  )
}

/** A chip's kind, before a work item's id. */
function kind(html: string): HTMLElement {
  const span = document.createElement('span')
  span.className = 'ref-kind'
  span.innerHTML = html
  return span
}

/** A chip's title, after a work item's id and a space (as the formatted page's chip reads): the
 * chip's link. */
function title(href: string, name: string, html: string): HTMLElement {
  const link = document.createElement('a')
  link.className = 'ref-title'
  link.href = href
  link.setAttribute('aria-label', name)
  link.innerHTML = ` ${html}`
  return link
}

/** A work item the reader can't see, as its chip says, after its id and a space. */
function hidden(): HTMLElement {
  const span = document.createElement('span')
  span.className = 'ref-title hid'
  span.title = "You don't have access"
  span.textContent = ' Hidden work item'
  return span
}

/** A checklist item's box, before its text, as the formatted page draws it: a box to tick here (a
 * click, or Cmd-Return in its text, `page-commands.ts`). */
function box(pos: number, done: boolean): Decoration {
  return Decoration.widget(
    pos,
    () => {
      const mark = document.createElement('span')
      mark.className = 'check'
      mark.setAttribute('role', 'checkbox')
      mark.setAttribute('aria-checked', String(done))
      mark.setAttribute('aria-label', 'Done')
      mark.textContent = done ? '☑' : '☐'
      return mark
    },
    { side: -1, key: done ? 'box-done' : 'box-open', box: done },
  )
}

/** How many blocks were worked out, for the tests. */
export const work = { blocks: 0 }

/** The direction a block is drawn in (`dir`): that of its first strong letter, for the blocks the
 * formatted page gives one. */
export function directionOf(node: Node): Direction | null {
  return DIRECTED.has(node.type) ? blockDirection(node) : null
}

/** A table as the formatted page draws it: in a box that scrolls it when it is wider than the text
 * (`markdown.ts`), which takes its direction. */
const TABLE: DOMOutputSpec = ['div', { class: 'table-wrap' }, ['table', ['tbody', 0]]]

/** A block drawn as the schema draws it (a table in its box), in its direction (`directionOf`):
 * worked out when the block is drawn, and again only when it changes (the editor redraws a block
 * whose markup changed); an empty cell marked so. */
class Directed implements NodeView {
  readonly dom: HTMLElement
  readonly contentDOM: HTMLElement | null
  #node: Node

  constructor(node: Node, document: Document) {
    const spec = node.type === N.table ? TABLE : node.type.spec.toDOM!(node)
    const { dom, contentDOM } = DOMSerializer.renderSpec(document, spec)
    this.dom = dom as HTMLElement
    this.contentDOM = (contentDOM ?? null) as HTMLElement | null
    this.#node = node
    this.#direct()
  }

  update(node: Node): boolean {
    if (!node.sameMarkup(this.#node)) return false
    this.#node = node
    this.#direct()
    return true
  }

  #direct() {
    const node = this.#node
    const dir = directionOf(node)
    if (dir === null) this.dom.removeAttribute('dir')
    else this.dom.setAttribute('dir', dir)
    // An empty cell keeps some width, so a new table's cells are there to click and type in.
    if (node.type === N.table_cell || node.type === N.table_header) {
      this.dom.classList.toggle('blank', node.textContent === '' && node.firstChild?.childCount === 0)
    }
  }
}

/** The editor's views of the blocks that have a direction (`nodeViews`). */
export const directed: Record<string, NodeViewConstructor> = Object.fromEntries(
  [...DIRECTED].map((type) => [type.name, (node, view) => new Directed(node, view.dom.ownerDocument)]),
)

/** What one block (not its children) draws: a checklist item's box, and, with a reader, the work
 * items its text names. */
function drawn(node: Node, pos: number, out: Decoration[], reader: Reader | null): void {
  work.blocks++
  // As the page writes it: a box only before a paragraph.
  if (node.type === N.list_item && node.attrs.checked !== null && node.firstChild?.type === N.paragraph) {
    out.push(box(pos + 2, node.attrs.checked === true))
  }
  if (reader !== null && node.isTextblock && node.type.spec.code !== true) {
    for (const ref of refsIn(node)) refDecorations(reader, pos + 1, ref, out)
  }
}

/** What every block of `doc` draws, the work items named as `reader` sees them. */
export function blocksOf(doc: Node, reader: Reader | null = null): DecorationSet {
  const out: Decoration[] = []
  doc.descendants((node, pos) => {
    drawn(node, pos, out, reader)
    return !node.isTextblock
  })
  return DecorationSet.create(doc, out)
}

/** Where `tr` changed its document, in the document it made: what each step replaced, wrapped, or
 * marked (a mark decides whether a mention counts), or the node whose attributes it set. Not only
 * what a step's map moves: wrapping a block maps it to itself, but makes it another block's child. */
function changes(tr: Transaction): [number, number][] {
  let ranges: [number, number][] = []
  tr.steps.forEach((step, i) => {
    const map = tr.mapping.maps[i]!
    ranges = ranges.map(([from, to]) => [map.map(from, -1), map.map(to, 1)])
    if (
      step instanceof ReplaceStep ||
      step instanceof ReplaceAroundStep ||
      step instanceof AddMarkStep ||
      step instanceof RemoveMarkStep
    ) {
      ranges.push([map.map(step.from, -1), map.map(step.to, 1)])
    } else if (step instanceof AttrStep || step instanceof AddNodeMarkStep || step instanceof RemoveNodeMarkStep) {
      ranges.push([step.pos, step.pos + 1])
    } else {
      ranges.push([0, tr.docs[i + 1]?.content.size ?? tr.doc.content.size])
    }
  })
  return ranges
}

/** What the blocks draw after `tr`: worked out again for the blocks it touched (each block the
 * change is in, those around them, and those it made), the rest moved along. */
export function blocksAfter(set: DecorationSet, tr: Transaction, reader: Reader | null = null): DecorationSet {
  if (!tr.docChanged) return set
  const doc = tr.doc
  const moved = set.map(tr.mapping, doc)
  const gone: Decoration[] = []
  const made: Decoration[] = []
  const seen = new Set<number>()
  const end = doc.content.size
  for (const [from, to] of changes(tr)) {
    // The blocks just before and after a change too: a block whose list item was joined to the one
    // before starts right after what was taken out, with the item's box still at its text.
    doc.nodesBetween(Math.max(from - 1, 0), Math.min(to + 1, end), (node, pos) => {
      if (node.isInline) return false
      if (seen.has(pos)) return !node.isTextblock
      seen.add(pos)
      // What it drew: a box where its text starts (a list item's in its first block), the work
      // items in its text.
      const text = node.isTextblock ? pos + 1 : node.type === N.list_item ? pos + 2 : -1
      if (text >= 0)
        for (const d of moved.find(text, text)) if (d.from === text && d.spec.box !== undefined) gone.push(d)
      if (node.isTextblock) gone.push(...moved.find(pos + 1, pos + node.nodeSize - 1, (spec) => spec.ref !== undefined))
      drawn(node, pos, made, reader)
      return !node.isTextblock
    })
  }
  return gone.length === 0 && made.length === 0 ? moved : moved.remove(gone).add(doc, made)
}

/** The work items named drawn again where `reader` sees them otherwise than they were drawn. */
export function blocksRead(set: DecorationSet, doc: Node, reader: Reader): DecorationSet {
  const blocks = new Set<number>()
  for (const d of set.find(undefined, undefined, (spec) => spec.look !== undefined)) {
    const spec = d.spec as { ref: string; mention: boolean; look: string }
    const [key, number] = spec.ref.split('-') as [string, string]
    const ref = { from: 0, to: 0, ref: spec.ref, key, number: Number(number), mention: spec.mention }
    if (lookOf(reader, ref) !== spec.look) blocks.add(doc.resolve(d.from).before())
  }
  if (blocks.size === 0) return set
  const gone: Decoration[] = []
  const made: Decoration[] = []
  for (const pos of blocks) {
    const node = doc.nodeAt(pos)!
    gone.push(...set.find(pos + 1, pos + node.nodeSize - 1, (spec) => spec.ref !== undefined))
    for (const ref of refsIn(node)) refDecorations(reader, pos + 1, ref, made)
  }
  return set.remove(gone).add(doc, made)
}

const key = new PluginKey<DecorationSet>('page-blocks')

/** Marks a transaction as saying that what the reader sees changed (`blocks`). */
export function readAgain(tr: Transaction): Transaction {
  return tr.setMeta(key, 'reader')
}

/** Draws the blocks of an editor's document, the work items named as `reader()` sees them. */
export function blocks(reader: () => Reader | null = () => null): Plugin<DecorationSet> {
  return new Plugin<DecorationSet>({
    key,
    state: {
      init: (_config, state: EditorState) => blocksOf(state.doc, reader()),
      apply: (tr, set, _old, state) => {
        const now = reader()
        const after = blocksAfter(set, tr, now)
        return tr.getMeta(key) === 'reader' && now !== null ? blocksRead(after, state.doc, now) : after
      },
    },
    props: {
      decorations(state) {
        return key.getState(state)
      },
    },
  })
}

/** An empty page says what to write, until something is: in its first line, and to screen
 * readers. */
export function placeholder(text: string | (() => string)): Plugin {
  const words = typeof text === 'string' ? () => text : text
  const empty = (doc: Node) =>
    doc.childCount === 1 && doc.firstChild!.type === N.paragraph && doc.firstChild!.content.size === 0
  return new Plugin({
    props: {
      decorations: (state) =>
        empty(state.doc)
          ? DecorationSet.create(state.doc, [Decoration.node(0, 2, { class: 'unwritten', 'data-placeholder': words() })])
          : null,
      attributes: (state): Record<string, string> => (empty(state.doc) ? { 'aria-placeholder': words() } : {}),
    },
  })
}
