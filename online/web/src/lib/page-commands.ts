// What a page editor's menus and their keys do (W7), each a change to the editor's state, or null
// where it changes nothing: a line turned into another kind of block (`/`, a block's menu), and a
// table, a divider or a mention put in by `/`; a block duplicated, moved up or down, or deleted; a
// table's rows and columns added and deleted, and the keys that go from cell to cell; a checklist
// item's box ticked; the chosen text's marks and link (the bar over it). A block is what has a
// handle beside it: a list's item, or a block of the page (a quote with all it holds).
//
// Turning lines into another kind, as in Notion, where each line is a block of its own:
// - text, a heading or code: the lines leave the lists and quotes around them;
// - a quote: they leave their lists, and go into a quote (unless they are in one);
// - a list (bulleted, numbered, a checklist): a list's items become that kind, the list parted
//   around them when its kind changes; other lines go into a list of that kind (in the quote they
//   are in), which joins a list of the same kind just before or after it.
import { liftListItem, wrapRangeInList } from 'prosemirror-schema-list'
import { type Attrs, type MarkType, type Node, type NodeType, type ResolvedPos } from 'prosemirror-model'
import {
  EditorState,
  NodeSelection,
  Plugin,
  Selection,
  TextSelection,
  type Command,
  type Transaction,
} from 'prosemirror-state'
import { addColumn, addRow, cellAround, removeColumn, removeRow, TableMap } from 'prosemirror-tables'
import { canJoin, findWrapping, liftTarget } from 'prosemirror-transform'
import { linkable, schema } from './page-doc'
import type { KindId } from './page-menus'

const N = schema.nodes
const M = schema.marks

const LISTS: ReadonlySet<NodeType> = new Set([N.bullet_list, N.ordered_list])
const CELLS: ReadonlySet<NodeType> = new Set([N.table_cell, N.table_header])

/** Runs `command` on the state `tr` has made so far, its steps and selection added to `tr`. */
function run(tr: Transaction, command: Command): boolean {
  const state = EditorState.create({ schema, doc: tr.doc, selection: tr.selection })
  let ran = false
  command(state, (made) => {
    for (const step of made.steps) tr.step(step)
    tr.setSelection(Selection.fromJSON(tr.doc, made.selection.toJSON()))
    ran = true
  })
  return ran
}

// --- Blocks ---

/** A block: where it starts in the page, and itself. */
export interface Block {
  pos: number
  node: Node
}

/** The block `$pos` is in: the innermost list item around it, else the page's block it is in; for a
 * place between blocks, the block after it. */
export function blockAround($pos: ResolvedPos): Block | null {
  for (let d = $pos.depth; d > 0; d--) {
    if ($pos.node(d).type === N.list_item) return { pos: $pos.before(d), node: $pos.node(d) }
  }
  if ($pos.depth > 0) return { pos: $pos.before(1), node: $pos.node(1) }
  const after = $pos.nodeAfter
  return after === null ? null : { pos: $pos.pos, node: after }
}

/** The block the selection is in, or the block chosen. */
export function chosenBlock(state: EditorState): Block | null {
  const selection = state.selection
  if (selection instanceof NodeSelection && blockAt(state.doc, selection.from) !== null) {
    return { pos: selection.from, node: selection.node }
  }
  return blockAround(selection.$from)
}

/** The block that starts at `pos`, if one does: a list's item, or a block of the page (a list is
 * its items). */
export function blockAt(doc: Node, pos: number): Block | null {
  if (pos < 0 || pos >= doc.content.size) return null
  const node = doc.nodeAt(pos)
  if (node === null || node.isInline || LISTS.has(node.type)) return null
  return node.type === N.list_item || doc.resolve(pos).depth === 0 ? { pos, node } : null
}

/** What kind a block is, as its menu names it; null for a divider or a table. */
export function kindOf(doc: Node, block: Block): KindId | null {
  const { node } = block
  if (node.type === N.list_item) {
    if (node.attrs.checked !== null) return 'checklist'
    return doc.resolve(block.pos).parent.type === N.ordered_list ? 'numbers' : 'bullets'
  }
  if (node.type === N.paragraph) return 'text'
  if (node.type === N.heading) return (['h1', 'h2', 'h3'] as const)[Number(node.attrs.level) - 1] ?? null
  if (node.type === N.code_block) return 'code'
  if (node.type === N.blockquote) return 'quote'
  return null
}

/** The lines a block's menu turns into another kind: a list item's first line, or all of a block's
 * (a quote's); none for a divider or a table, or a list item that doesn't start with a line. */
export function linesOf(block: Block): { from: number; to: number } | null {
  const { node, pos } = block
  if (node.type === N.list_item) {
    const line = node.firstChild!
    return line.isTextblock ? { from: pos + 2, to: pos + 2 + line.content.size } : null
  }
  if (node.isTextblock) return { from: pos + 1, to: pos + 1 + node.content.size }
  if (node.type !== N.blockquote) return null
  let first: number | null = null
  let last = 0
  node.descendants((child, at) => {
    if (!child.isTextblock) return true
    first ??= pos + 1 + at + 1
    last = pos + 1 + at + 1 + child.content.size
    return false
  })
  return first === null ? null : { from: first, to: last }
}

/** Whether `$pos` is in a table's cell. */
export function inCell($pos: ResolvedPos): boolean {
  for (let d = $pos.depth; d > 0; d--) if (CELLS.has($pos.node(d).type)) return true
  return false
}

// --- Turning lines into another kind ---

/** The innermost list item or quote around both ends of the selection, as its depth; null where
 * there is none, or a table's cell comes first. */
function wrapperDepth(tr: Transaction): number | null {
  const { $from, $to } = tr.selection
  for (let d = $from.sharedDepth($to.pos); d > 0; d--) {
    const type = $from.node(d).type
    if (type === N.list_item || type === N.blockquote) return d
    if (CELLS.has(type) || type === N.table) return null
  }
  return null
}

/** The selection's lines out of the lists around them, and out of quotes too (`quotes`), however
 * many there are. */
function liftOut(tr: Transaction, quotes: boolean): void {
  for (let depth = wrapperDepth(tr); depth !== null; depth = wrapperDepth(tr)) {
    const { $from, $to } = tr.selection
    const before = tr.doc
    if ($from.node(depth).type === N.list_item) {
      run(tr, liftListItem(N.list_item))
    } else {
      if (!quotes) return
      const range = $from.blockRange($to)
      const target = range === null ? null : liftTarget(range)
      if (range !== null && target !== null) tr.lift(range, target)
    }
    if (tr.doc === before) return
  }
}

/** Each textblock of the selection made `type`: a heading's line breaks spaces (it is one line),
 * code's mentions their text (it is only text). */
function setLines(tr: Transaction, type: NodeType, attrs: Attrs | null): void {
  const { from, to } = tr.selection
  const replaced: { pos: number; size: number; text: string }[] = []
  tr.doc.nodesBetween(from, to, (block, at) => {
    if (!block.isTextblock) return true
    block.forEach((node, offset) => {
      const pos = at + 1 + offset
      if (type === N.heading && node.type === N.hard_break) replaced.push({ pos, size: 1, text: ' ' })
      if (type === N.code_block && node.type === N.mention) {
        replaced.push({ pos, size: 1, text: `@${String(node.attrs.label)}` })
      }
    })
    return false
  })
  for (const { pos, size, text } of replaced.reverse()) tr.replaceWith(pos, pos + size, schema.text(text))
  const { from: start, to: end } = tr.selection
  tr.setBlockType(start, end, type, attrs)
}

const LINE_TYPES: Partial<Record<KindId, [NodeType, Attrs | null]>> = {
  text: [N.paragraph, null],
  h1: [N.heading, { level: 1 }],
  h2: [N.heading, { level: 2 }],
  h3: [N.heading, { level: 3 }],
  code: [N.code_block, { params: '' }],
}

/** A list of `kind`'s attributes, after `like` (a list it was) where it can. */
function listAttrs(type: NodeType, like: Node | null): Attrs {
  const tight = like === null ? true : like.attrs.tight !== false
  if (type === N.ordered_list) return { order: 1, tight, delimiter: '.' }
  return { tight, bullet: like?.type === N.bullet_list ? like.attrs.bullet : '-' }
}

/** Joins the list at `pos` with a list of its type just before it, and just after it. */
function joinLists(tr: Transaction, pos: number): void {
  const list = tr.doc.nodeAt(pos)
  if (list === null) return
  const end = pos + list.nodeSize
  if (tr.doc.resolve(end).nodeAfter?.type === list.type && canJoin(tr.doc, end)) tr.join(end)
  if (tr.doc.resolve(pos).nodeBefore?.type === list.type && canJoin(tr.doc, pos)) tr.join(pos)
}

/** The selection's lines as a list of `kind`'s. */
function toList(tr: Transaction, kind: 'bullets' | 'numbers' | 'checklist'): void {
  const type = kind === 'numbers' ? N.ordered_list : N.bullet_list
  const boxed = kind === 'checklist'
  // A list's line is text.
  setLines(tr, N.paragraph, null)
  const { $from, $to } = tr.selection
  const inItems = $from.node(-1).type === N.list_item && $to.node(-1).type === N.list_item
  const range = inItems ? $from.blockRange($to, (node) => LISTS.has(node.type)) : null
  if (range !== null) {
    const list = range.parent
    let at = range.$from.before(range.depth)
    const starts: number[] = []
    list.forEach((_item, offset) => starts.push(at + 1 + offset))
    const retyped = list.type !== type
    if (retyped) {
      // The list parted around the items that change: after them first, so `starts` still hold.
      if (range.endIndex < list.childCount) tr.split(starts[range.endIndex]!)
      if (range.startIndex > 0) {
        tr.split(starts[range.startIndex]!)
        at = starts[range.startIndex]! + 1
      }
      tr.setNodeMarkup(at, type, listAttrs(type, list))
    }
    const changed = tr.doc.nodeAt(at)!
    const [first, end] = retyped ? [0, changed.childCount] : [range.startIndex, range.endIndex]
    changed.forEach((item, offset, index) => {
      const checked = boxed ? ((item.attrs.checked as boolean | null) ?? false) : null
      if (index >= first && index < end && checked !== item.attrs.checked) {
        tr.setNodeMarkup(at + 1 + offset, null, { ...item.attrs, checked })
      }
    })
    // A list made another kind goes on one of that kind beside it.
    if (retyped) joinLists(tr, at)
    return
  }
  const lines = $from.blockRange($to)
  if (lines === null || !wrapRangeInList(tr, lines, type, listAttrs(type, null))) return
  // The list made: the lines' first item is in it.
  const $start = tr.doc.resolve(tr.mapping.map(lines.start) + 1)
  let at = -1
  for (let d = $start.depth; d > 0; d--) {
    if ($start.node(d).type === type) {
      at = $start.before(d)
      break
    }
  }
  if (at < 0) return
  if (boxed) {
    tr.doc.nodeAt(at)!.forEach((item, offset) => {
      tr.setNodeMarkup(at + 1 + offset, null, { ...item.attrs, checked: false })
    })
  }
  joinLists(tr, at)
}

/** A divider for the selection's line: in its place when it is empty (out of lists and quotes),
 * else after the page's block it is in; a new line after the divider, the caret in it. */
function toRule(tr: Transaction): void {
  if (tr.selection.$from.parent.content.size === 0) {
    liftOut(tr, true)
    setLines(tr, N.paragraph, null)
    const $line = tr.selection.$from
    if ($line.depth !== 1) return
    tr.replaceWith($line.before(), $line.after(), [N.horizontal_rule.create(), N.paragraph.create()])
    tr.setSelection(TextSelection.create(tr.doc, $line.before() + 2))
    return
  }
  const after = tr.selection.$from.after(1)
  tr.insert(after, [N.horizontal_rule.create(), N.paragraph.create()])
  tr.setSelection(TextSelection.create(tr.doc, after + 2))
}

/** `kind` made of the selection's lines (`tr`'s), as the menus do. */
function turn(tr: Transaction, kind: KindId): void {
  const line = LINE_TYPES[kind]
  if (line !== undefined) {
    liftOut(tr, true)
    setLines(tr, line[0], line[1])
  } else if (kind === 'quote') {
    liftOut(tr, false)
    const { $from, $to } = tr.selection
    const range = $from.blockRange($to)
    const wrapping = range === null || range.parent.type === N.blockquote ? null : findWrapping(range, N.blockquote)
    if (range !== null && wrapping !== null) tr.wrap(range, wrapping)
  } else if (kind === 'bullets' || kind === 'numbers' || kind === 'checklist') {
    toList(tr, kind)
  } else if (kind === 'rule') {
    toRule(tr)
  } else if (kind === 'table') {
    toTable(tr)
  } else if (kind === 'mention') {
    tr.insertText('@')
  }
  // A file: the `/` goes, and the page asks which file (`page-editor.ts` puts it in).
}

/** Whether lines from `$from` to `$to` can be turned into other kinds: text, not in a table. */
function turnable($from: ResolvedPos, $to: ResolvedPos): boolean {
  return $from.parent.isTextblock && $to.parent.isTextblock && !inCell($from) && !inCell($to)
}

/** What `/` and the words after it ask for, picked: they go (from `from` up to the caret), and the
 * caret's line is turned into `kind` (or a divider or a mention put in). Null unless the caret is
 * after `from` in its line. */
export function slashed(state: EditorState, from: number, kind: KindId): Transaction | null {
  const { $head, empty } = state.selection
  if (!empty || from > $head.pos || from < $head.start() || !turnable($head, $head)) return null
  const tr = state.tr.delete(from, $head.pos)
  turn(tr, kind)
  return tr.scrollIntoView()
}

/** The block at `pos` turned into `kind`, from its block's menu (`linesOf`); the caret stays where
 * it was. Null where it can't be, or is that kind already. */
export function turnedInto(state: EditorState, pos: number, kind: KindId): Transaction | null {
  const block = blockAt(state.doc, pos)
  const lines =
    block === null || kind === 'rule' || kind === 'mention' || kind === 'table' || kind === 'file'
      ? null
      : linesOf(block)
  if (lines === null) return null
  if (!turnable(state.doc.resolve(lines.from), state.doc.resolve(lines.to))) return null
  const tr = state.tr.setSelection(TextSelection.create(state.doc, lines.from, lines.to))
  turn(tr, kind)
  return tr.docChanged ? tr.setSelection(state.selection.map(tr.doc, tr.mapping)) : null
}

// --- A block's handle and menu: add, duplicate, move, delete ---

/** A new line after the block at `pos` (before it, with `before`), as `+` beside it adds: `/` typed
 * in it, for the block menu, the caret after that. A list's item in a list (unticked in a
 * checklist), else a paragraph; an empty paragraph takes the `/` itself. */
export function added(state: EditorState, pos: number, before = false): Transaction | null {
  const block = blockAt(state.doc, pos)
  if (block === null) return null
  const { node } = block
  if (node.type === N.paragraph && node.content.size === 0) {
    const tr = state.tr.insertText('/', pos + 1)
    return tr.setSelection(TextSelection.create(tr.doc, pos + 2)).scrollIntoView()
  }
  const line = N.paragraph.create(null, schema.text('/'))
  const item = node.type === N.list_item
  const made = item ? N.list_item.create({ checked: node.attrs.checked === null ? null : false }, line) : line
  const at = before ? pos : pos + node.nodeSize
  const tr = state.tr.insert(at, made)
  return tr.setSelection(TextSelection.create(tr.doc, at + (item ? 3 : 2))).scrollIntoView()
}

/** A copy of the block at `pos` right after it, the caret at its start. */
export function duplicated(state: EditorState, pos: number): Transaction | null {
  const block = blockAt(state.doc, pos)
  if (block === null) return null
  const end = pos + block.node.nodeSize
  const tr = state.tr.insert(end, block.node)
  return tr.setSelection(Selection.near(tr.doc.resolve(end), 1)).scrollIntoView()
}

/** Cmd-D: the block the caret is in duplicated (`duplicated`). */
export const duplicate: Command = (state, dispatch) => {
  const block = chosenBlock(state)
  const tr = block === null ? null : duplicated(state, block.pos)
  if (tr === null) return false
  if (dispatch) dispatch(tr)
  return true
}

/** The block at `pos` moved before the block before it (`-1`) or after the one after it (`1`), among
 * its list's items or the page's blocks; the caret goes with it, if it was in it, else to its
 * start. Null at the start or end. */
export function movedBlock(state: EditorState, pos: number, by: -1 | 1): Transaction | null {
  const block = blockAt(state.doc, pos)
  if (block === null) return null
  const $pos = state.doc.resolve(pos)
  const index = $pos.index()
  const other = $pos.parent.maybeChild(index + by)
  if (other === null) return null
  const size = block.node.nodeSize
  const tr = state.tr
  let at: number
  if (by < 0) {
    at = pos - other.nodeSize
    tr.replaceWith(at, pos + size, [block.node, other])
  } else {
    at = pos + other.nodeSize
    tr.replaceWith(pos, pos + size + other.nodeSize, [other, block.node])
  }
  const { anchor, head } = state.selection
  const inside = (p: number) => p > pos && p < pos + size
  const selection =
    inside(anchor) && inside(head)
      ? TextSelection.create(tr.doc, at + anchor - pos, at + head - pos)
      : Selection.near(tr.doc.resolve(at), 1)
  return tr.setSelection(selection).scrollIntoView()
}

/** The block at `pos` deleted, and what holds only it (its list, when it is its only item); the
 * page's only block leaves an empty line. The caret goes to the block after it, if it was in it. */
export function deletedBlock(state: EditorState, pos: number): Transaction | null {
  const block = blockAt(state.doc, pos)
  if (block === null) return null
  let from = pos
  let to = pos + block.node.nodeSize
  let $from = state.doc.resolve(from)
  while ($from.depth > 0 && $from.parent.childCount === 1) {
    from = $from.before()
    to = $from.after()
    $from = state.doc.resolve(from)
  }
  const tr = state.tr
  if ($from.depth === 0 && $from.parent.childCount === 1) tr.replaceWith(from, to, N.paragraph.create())
  else tr.delete(from, to)
  const { anchor, head } = state.selection
  if (anchor > pos && head < pos + block.node.nodeSize) {
    tr.setSelection(Selection.near(tr.doc.resolve(Math.min(from, tr.doc.content.size)), 1))
  }
  return tr.scrollIntoView()
}

// --- A block dragged by its grip ---

/** The block a block dragged by its grip goes beside, let go over `over` (the block under the mouse,
 * as `blockAround` finds it): a list's item goes among a list's items (beside the item there), or,
 * away from lists, among the page's blocks; a block of the page goes among the page's blocks (beside
 * the one `over` is in). Null over the dragged block itself, or what it holds. */
export function dropBeside(doc: Node, dragged: Block, over: Block): Block | null {
  const $over = doc.resolve(over.pos)
  const top = $over.depth === 0 ? over : { pos: $over.before(1), node: $over.node(1) }
  const beside = dragged.node.type === N.list_item && over.node.type === N.list_item ? over : top
  const inside = beside.pos >= dragged.pos && beside.pos < dragged.pos + dragged.node.nodeSize
  return inside ? null : beside
}

/** The block dragged by its grip, moved before `beside` or after it (`after`): its place left (with
 * what held only it, as `deletedBlock`), and, for a list's item going among the page's blocks, in a
 * list of its own kind, joined to one of that kind beside it. The caret at its start. Null where it
 * would stay where it is. */
export function dropped(state: EditorState, dragged: Block, beside: Block, after: boolean): Transaction | null {
  const at = after ? beside.pos + beside.node.nodeSize : beside.pos
  const size = dragged.node.nodeSize
  if (at === dragged.pos || at === dragged.pos + size) return null
  let from = dragged.pos
  let to = from + size
  let $from = state.doc.resolve(from)
  while ($from.depth > 0 && $from.parent.childCount === 1) {
    from = $from.before()
    to = $from.after()
    $from = state.doc.resolve(from)
  }
  const tr = state.tr.delete(from, to)
  const pos = tr.mapping.map(at)
  const list = dragged.node.type === N.list_item ? state.doc.resolve(dragged.pos).parent : null
  if (list !== null && beside.node.type !== N.list_item) {
    tr.insert(pos, list.type.create(listAttrs(list.type, list), dragged.node))
    const steps = tr.steps.length
    joinLists(tr, pos)
    const start = tr.mapping.slice(steps).map(pos + 1)
    return tr.setSelection(Selection.near(tr.doc.resolve(start), 1))
  }
  tr.insert(pos, dragged.node)
  return tr.setSelection(Selection.near(tr.doc.resolve(pos), 1))
}

// --- Tables ---

/** A table as `/` makes it: three columns, the header's row and two rows under it, all empty. */
function newTable(): Node {
  const row = (type: NodeType) =>
    N.table_row.create(null, [type.createAndFill()!, type.createAndFill()!, type.createAndFill()!])
  return N.table.create(null, [row(N.table_header), row(N.table_cell), row(N.table_cell)])
}

/** A table for the selection's line: in its place when it is empty (out of lists and quotes), else
 * after the page's block it is in; the caret in its first cell, and an empty line after it when it
 * ends the page, to write on after it. */
function toTable(tr: Transaction): void {
  let from = tr.selection.$from.after(1)
  let to = from
  if (tr.selection.$from.parent.content.size === 0) {
    liftOut(tr, true)
    setLines(tr, N.paragraph, null)
    const $line = tr.selection.$from
    if ($line.depth !== 1) return
    from = $line.before()
    to = $line.after()
  }
  const last = to === tr.doc.content.size
  tr.replaceWith(from, to, last ? [newTable(), N.paragraph.create()] : newTable())
  tr.setSelection(TextSelection.create(tr.doc, from + 4))
}

/** A table's cell: where its table starts in the page, and its row and column there (those of its
 * top left corner). */
export interface Cell {
  table: number
  row: number
  column: number
}

/** The cell the selection's head is in, if it is in a table's (with cells chosen, the last of them:
 * a CellSelection's head is in it). */
export function cellOf(state: EditorState): Cell | null {
  const $cell = cellAround(state.selection.$head)
  if ($cell === null) return null
  const start = $cell.start(-1)
  const rect = TableMap.get($cell.node(-1)).findCell($cell.pos - start)
  return { table: start - 1, row: rect.top, column: rect.left }
}

/** The cell a table's menu is for: the one the caret is in, when it is in the table at `pos`, else
 * its first. */
export function menuCell(state: EditorState, pos: number): Cell {
  const cell = cellOf(state)
  return cell !== null && cell.table === pos ? cell : { table: pos, row: 0, column: 0 }
}

/** The caret at the end of the text of the cell at `row` and `column` (or the nearest there is) of
 * the table at `table`. */
function intoCell(tr: Transaction, table: number, row: number, column: number): Transaction {
  const node = tr.doc.nodeAt(table)!
  const map = TableMap.get(node)
  const r = Math.max(0, Math.min(row, map.height - 1))
  const c = Math.max(0, Math.min(column, map.width - 1))
  const at = table + 1 + map.map[r * map.width + c]!
  // A cell holds a line: its end is before the line's end and the cell's.
  return tr.setSelection(TextSelection.create(tr.doc, at + tr.doc.nodeAt(at)!.nodeSize - 2))
}

/** The table at `pos` in `tr`'s page as Markdown has it (as it is written): its first row's cells
 * the header's, the others not, and each column lined up one way, as the first of its cells that
 * is lined up (a row added over the header's, or a column added, has none of its own). Not a table
 * with rows of different lengths: prosemirror-tables evens those out first (its map has holes). */
export function headed(tr: Transaction, pos: number): void {
  const table = tr.doc.nodeAt(pos)
  if (table === null || table.type !== N.table) return
  const map = TableMap.get(table)
  if (map.problems !== null) return
  const aligns: unknown[] = Array.from({ length: map.width }, () => null)
  map.map.forEach((at, index) => {
    aligns[index % map.width] ??= table.nodeAt(at)!.attrs.align
  })
  const seen = new Set<number>()
  map.map.forEach((at, index) => {
    if (seen.has(at)) return
    seen.add(at)
    const cell = table.nodeAt(at)!
    // A cell's place is its top left corner's, which comes first.
    const type = index < map.width ? N.table_header : N.table_cell
    const align = aligns[index % map.width]
    if (cell.type !== type || cell.attrs.align !== align) {
      tr.setNodeMarkup(pos + 1 + at, type, { ...cell.attrs, align })
    }
  })
}

/** What a table's menu does to a row or a column, by the cell it is for (`menuCell`). */
export type TableAction = 'row-above' | 'row-below' | 'column-before' | 'column-after' | 'delete-row' | 'delete-column'

/** The table at `pos`, a row or a column added beside the cell its menu is for, or that cell's row
 * or column deleted (`what`): the caret goes to the cell beside it in what was added, or to the
 * cell that took its place. Null where it can't be (a table's only row or column). */
export function tableActed(state: EditorState, pos: number, what: TableAction): Transaction | null {
  const table = state.doc.nodeAt(pos)
  if (table === null || table.type !== N.table) return null
  const map = TableMap.get(table)
  let { row, column } = menuCell(state, pos)
  const rect = { left: column, top: row, right: column + 1, bottom: row + 1, map, table, tableStart: pos + 1 }
  const tr = state.tr
  switch (what) {
    case 'row-above':
      addRow(tr, rect, row)
      break
    case 'row-below':
      addRow(tr, rect, ++row)
      break
    case 'column-before':
      addColumn(tr, rect, column)
      break
    case 'column-after':
      addColumn(tr, rect, ++column)
      break
    case 'delete-row':
      if (map.height === 1) return null
      removeRow(tr, rect, row)
      break
    case 'delete-column':
      if (map.width === 1) return null
      removeColumn(tr, rect, column)
      break
  }
  headed(tr, pos)
  return intoCell(tr, pos, row, column).scrollIntoView()
}

/** Tab and Shift-Tab in a table (`by` 1 and -1): the caret to the end of the next cell's text, or
 * the one before's; Tab in the last cell adds a row, Shift-Tab in the first keeps the caret there. */
export function nextCell(by: 1 | -1): Command {
  return (state, dispatch) => {
    const cell = cellOf(state)
    if (cell === null) return false
    const table = state.doc.nodeAt(cell.table)!
    const map = TableMap.get(table)
    // The cells in the page's order, each once.
    const order = [...new Set(map.map)]
    const at = order.indexOf(map.map[cell.row * map.width + cell.column]!) + by
    if (at < 0) return true
    let tr = state.tr
    if (at === order.length) {
      addRow(tr, { left: 0, top: 0, right: 0, bottom: 0, map, table, tableStart: cell.table + 1 }, map.height)
      headed(tr, cell.table)
      tr = intoCell(tr, cell.table, map.height, 0)
    } else {
      const rect = map.findCell(order[at]!)
      tr = intoCell(tr, cell.table, rect.top, rect.left)
    }
    if (dispatch) dispatch(tr.scrollIntoView())
    return true
  }
}

/** Return and Shift-Return in a table (`by` 1 and -1): the caret to the cell under the one it is
 * in, a row added under the last, or to the cell over it (none over the header's: a cell has one
 * line, so it stays). */
export function cellDown(by: 1 | -1): Command {
  return (state, dispatch) => {
    const cell = cellOf(state)
    if (cell === null) return false
    const table = state.doc.nodeAt(cell.table)!
    const map = TableMap.get(table)
    const rect = map.findCell(map.map[cell.row * map.width + cell.column]!)
    const row = by > 0 ? rect.bottom : rect.top - 1
    if (row < 0) return true
    const tr = state.tr
    if (row === map.height) {
      addRow(tr, { ...rect, map, table, tableStart: cell.table + 1 }, row)
      headed(tr, cell.table)
    }
    if (dispatch) dispatch(intoCell(tr, cell.table, row, cell.column).scrollIntoView())
    return true
  }
}

/** Cmd-Return in a table: a row under the caret's, the caret in it. */
export const rowBelow: Command = (state, dispatch) => {
  const cell = cellOf(state)
  if (cell === null) return false
  const tr = tableActed(state, cell.table, 'row-below')
  if (tr !== null && dispatch) dispatch(tr)
  return true
}

/** Calls `found` with where each table in `now` is that isn't in `before` as it was: a block not
 * changed is the same node in both, so only what changed is looked through. */
function changedTables(before: Node, now: Node, start: number, found: (pos: number) => void): void {
  let j = 0
  now.forEach((child, offset) => {
    for (let k = j; k < Math.min(before.childCount, j + 4); k++) {
      if (before.child(k) !== child) continue
      j = k + 1
      return
    }
    const pos = start + offset
    if (child.type === N.table) {
      found(pos)
    } else if (!child.isTextblock && !child.isLeaf) {
      const was = j < before.childCount ? before.child(j) : null
      if (was !== null && was.type === child.type) changedTables(was, child, pos + 1, found)
      else
        child.descendants((node, at) => {
          if (node.type === N.table) found(pos + 1 + at)
          return node.type !== N.table && !node.isTextblock
        })
    }
  })
}

/** Each table a change made or changed kept as Markdown has it (`headed`), however it came: pasted
 * from another page, say. */
export function tableShapes(): Plugin {
  return new Plugin({
    appendTransaction(trs, before, now) {
      if (!trs.some((tr) => tr.docChanged)) return null
      const tr = now.tr
      changedTables(before.doc, now.doc, 0, (pos) => headed(tr, pos))
      return tr.docChanged ? tr : null
    },
  })
}

// --- Checklists ---

/** The box of the checklist item at `pos` ticked, or unticked. */
export function ticked(state: EditorState, pos: number): Transaction | null {
  const item = state.doc.nodeAt(pos)
  if (item?.type !== N.list_item || item.attrs.checked === null) return null
  return state.tr.setNodeMarkup(pos, null, { ...item.attrs, checked: item.attrs.checked !== true })
}

/** Cmd-Return: the box of the checklist item the caret is in, ticked or unticked. */
export const tick: Command = (state, dispatch) => {
  const { $from } = state.selection
  for (let d = $from.depth; d > 0; d--) {
    if ($from.node(d).type !== N.list_item) continue
    const tr = ticked(state, $from.before(d))
    if (tr === null) return false
    if (dispatch) dispatch(tr)
    return true
  }
  return false
}

// --- The chosen text's marks and link ---

export type MarkName = 'strong' | 'em' | 'strike' | 'code'

/** Whether a mention can have `type`: not code's, which would make it text, nor a link's, which
 * it is itself. */
function onMention(type: MarkType): boolean {
  return type !== M.code && type !== M.link
}

/** A piece of the chosen text: a text's part (`start` is where the text starts), or a mention. */
interface Piece {
  node: Node
  start: number
  from: number
  to: number
}

/** The part of a text a piece is. */
function textOf(piece: Piece): string {
  return piece.node.isText ? piece.node.text!.slice(piece.from - piece.start, piece.to - piece.start) : ''
}

/** Whether a piece is only spaces. */
function blank(piece: Piece): boolean {
  return piece.node.isText && textOf(piece).trim() === ''
}

/** The pieces of the chosen text that can have `type`, in order: parts of texts, and mentions (but
 * for code and links); no spaces at either end of a run of them, as a mark's edges in Markdown are
 * never spaces. */
function pieces(state: EditorState, type: MarkType): Piece[] {
  const found: Piece[] = []
  for (const { $from, $to } of state.selection.ranges) {
    state.doc.nodesBetween($from.pos, $to.pos, (node, pos, parent) => {
      if (parent === null || !parent.type.allowsMarkType(type)) return true
      if (!(node.isText || (node.type === N.mention && onMention(type)))) return true
      found.push({ node, start: pos, from: Math.max(pos, $from.pos), to: Math.min(pos + node.nodeSize, $to.pos) })
      return true
    })
  }
  const kept: Piece[] = []
  for (let first = 0; first < found.length; ) {
    let last = first
    while (last + 1 < found.length && found[last + 1]!.from === found[last]!.to) last++
    const run = found.slice(first, last + 1)
    while (run.length > 0 && blank(run[0]!)) run.shift()
    while (run.length > 0 && blank(run.at(-1)!)) run.pop()
    if (run.length > 0) {
      const head = run[0]!
      const tail = run.at(-1)!
      if (head.node.isText) head.from += textOf(head).length - textOf(head).trimStart().length
      if (tail.node.isText) tail.to -= textOf(tail).length - textOf(tail).trimEnd().length
    }
    kept.push(...run)
    first = last + 1
  }
  return kept
}

/** Whether `type` marks all the chosen text that can have it (spaces aside); false when none can. */
export function everywhere(state: EditorState, type: MarkType): boolean {
  const found = pieces(state, type).filter((piece) => !blank(piece))
  return found.length > 0 && found.every((piece) => type.isInSet(piece.node.marks) !== undefined)
}

/** The chosen text marked `name` (the bar's buttons, their keys), or no longer where all of it is.
 * Null for no text chosen, or none that can have it. */
export function toggled(state: EditorState, name: MarkName): Transaction | null {
  const type = M[name]
  if (state.selection.empty) return null
  const all = everywhere(state, type)
  const tr = state.tr
  for (const { from, to } of pieces(state, type)) {
    if (all) tr.removeMark(from, to, type)
    else tr.addMark(from, to, type.create())
  }
  return tr.docChanged ? tr.scrollIntoView() : null
}

/** A mark's key: the chosen text marked (`toggled`), or with a caret, what is typed next. */
export function markKey(name: MarkName): Command {
  return (state, dispatch) => {
    if (!state.selection.empty) {
      const tr = toggled(state, name)
      if (tr !== null && dispatch) dispatch(tr)
      return tr !== null
    }
    const type = M[name]
    const $cursor = (state.selection as TextSelection).$cursor
    if ($cursor === null || $cursor === undefined || !$cursor.parent.type.allowsMarkType(type)) return false
    if (dispatch) {
      const marks = state.storedMarks ?? $cursor.marks()
      dispatch(type.isInSet(marks) ? state.tr.removeStoredMark(type) : state.tr.addStoredMark(type.create()))
    }
    return true
  }
}

/** What the bar over chosen text shows: which marks are on all of it, and its link, when one link
 * is on all of it. Null when no text that can have them is chosen (none, or code). */
export interface Chosen {
  strong: boolean
  em: boolean
  strike: boolean
  code: boolean
  link: string | null
}

export function chosenMarks(state: EditorState): Chosen | null {
  if (state.selection.empty || !(state.selection instanceof TextSelection)) return null
  if (pieces(state, M.strong).length === 0) return null
  let link: string | null | undefined
  for (const piece of pieces(state, M.link)) {
    if (blank(piece)) continue
    const href = (M.link.isInSet(piece.node.marks)?.attrs.href as string | undefined) ?? null
    link = link === undefined || link === href ? href : null
  }
  return {
    strong: everywhere(state, M.strong),
    em: everywhere(state, M.em),
    strike: everywhere(state, M.strike),
    code: everywhere(state, M.code),
    link: link ?? null,
  }
}

/** The chosen text linked to `href` (its mentions aside, which are links themselves), or no longer
 * linked (null). Null for no text chosen, an address the page can't show as a link, or no change. */
export function linked(state: EditorState, href: string | null): Transaction | null {
  if (state.selection.empty || (href !== null && !linkable(href))) return null
  const tr = state.tr
  for (const { $from, $to } of state.selection.ranges) tr.removeMark($from.pos, $to.pos, M.link)
  if (href !== null) for (const { from, to } of pieces(state, M.link)) tr.addMark(from, to, M.link.create({ href }))
  return tr.docChanged ? tr.scrollIntoView() : null
}
