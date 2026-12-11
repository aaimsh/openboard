// What typing does in a page's editor (W7), beyond letters, as in Notion: Markdown typed at a
// block's start makes the block what it stands for (`#` a heading, `-` `*` `+` a list, `1.` a
// numbered one, `[ ]` a checklist, `>` a quote, ``` code, `---` a rule), and around words bold,
// italic, struck-through text and code; Backspace right after takes it back. Backspace at a block's
// start makes it text again; Return goes on with a list (a checklist's new item unticked) and
// leaves it from an empty item; Shift-Return breaks the line, and leaves code; Tab and Shift-Tab
// move a list's item in and out. In a table, Tab and Shift-Tab go from cell to cell (a row added
// after the last), Return and Shift-Return down and up a column (a cell has one line), and
// Cmd-Return adds a row. Cmd-B, Cmd-I, Shift-Cmd-S and Cmd-E mark text bold, italic, struck
// through and code (Notion's keys), Cmd-Return ticks a checklist's box, Cmd-D duplicates the block
// the caret is in, and Shift-Cmd-Up and Down move it (`page-commands.ts`). The rest are the keys
// of any text box, with Undo and Redo.
import {
  baseKeymap,
  chainCommands,
  deleteSelection,
  exitCode,
  joinBackward,
  selectNodeBackward,
  setBlockType,
} from 'prosemirror-commands'
import { redo, undo } from 'prosemirror-history'
import { InputRule, inputRules, textblockTypeInputRule, undoInputRule, wrappingInputRule } from 'prosemirror-inputrules'
import { keymap } from 'prosemirror-keymap'
import { Fragment, type MarkType, type Node } from 'prosemirror-model'
import { liftListItem, sinkListItem, splitListItem } from 'prosemirror-schema-list'
import { TextSelection, type Command, type EditorState, type Plugin, type Transaction } from 'prosemirror-state'
import { canJoin, findWrapping, liftTarget } from 'prosemirror-transform'
import { cellDown, chosenBlock, duplicate, markKey, movedBlock, nextCell, rowBelow, tick } from './page-commands'
import { schema } from './page-doc'

const N = schema.nodes
const M = schema.marks

// --- Markdown as it is typed ---

/** None of the rules works in code, nor in text marked as code. */
const plain = { inCodeMark: false } as const

/** `#` to `######` and a space: a heading of that level. */
const heading = textblockTypeInputRule(/^(#{1,6})\s$/, {
  ...plain,
  nodeType: N.heading,
  getAttrs: (m) => ({ level: m[1]!.length }),
})

/** `>` and a space: a quote. One right after another stays a quote of its own, as written. */
const quote = wrappingInputRule(/^>\s$/, { ...plain, nodeType: N.blockquote, joinPredicate: () => false })

/** `-`, `*` or `+` and a space: a list, which goes on a list just before it with that bullet. */
const bullets = wrappingInputRule(/^([-+*])\s$/, {
  ...plain,
  nodeType: N.bullet_list,
  getAttrs: (m) => ({ bullet: m[1]!, tight: true }),
  joinPredicate: (m, before) => before.attrs.bullet === m[1],
})

/** A number with `.` or `)` and a space: a numbered list from that number, which goes on a list
 * just before it whose next number it is. */
const numbers = wrappingInputRule(/^(\d{1,9})([.)])\s$/, {
  ...plain,
  nodeType: N.ordered_list,
  getAttrs: (m) => ({ order: Number(m[1]), delimiter: m[2]!, tight: true }),
  joinPredicate: (m, before) =>
    before.attrs.delimiter === m[2] && Number(before.attrs.order) + before.childCount === Number(m[1]),
})

/** `[ ]` (or `[]`, or `[x]` ticked) and a space: a box for a list's item, at its start; elsewhere
 * the block becomes a checklist's item, going on a list just before it. */
const checklist = new InputRule(
  /^\[([ xX]?)\]\s$/,
  (state, match, start, end) => {
    const checked = match[1] === 'x' || match[1] === 'X'
    const $start = state.doc.resolve(start)
    if ($start.parent.type !== N.paragraph) return null
    const item = $start.depth >= 2 ? $start.node(-1) : null
    if (item?.type === N.list_item && $start.index(-1) === 0) {
      if (item.attrs.checked !== null) return null
      return state.tr.delete(start, end).setNodeMarkup($start.before(-1), null, { ...item.attrs, checked })
    }
    const tr = state.tr.delete(start, end)
    const range = tr.doc.resolve(start).blockRange()
    const wrapping = range === null ? null : findWrapping(range, N.bullet_list, { bullet: '-', tight: true })
    if (range === null || wrapping === null || wrapping.at(-1)?.type !== N.list_item) return null
    wrapping[wrapping.length - 1] = { type: N.list_item, attrs: { checked } }
    tr.wrap(range, wrapping)
    const before = tr.doc.resolve(start - 1).nodeBefore
    if (before?.type === N.bullet_list && before.attrs.bullet === '-' && canJoin(tr.doc, start - 1)) tr.join(start - 1)
    return tr
  },
  plain,
)

/** ``` and what follows it (the code's language), then a space: code. (Return does it too.) */
const code = textblockTypeInputRule(/^```([^\s`]*)\s$/, {
  ...plain,
  nodeType: N.code_block,
  getAttrs: (m) => ({ params: m[1]! }),
})

/** `---` alone on a line: a rule, and a new line after it to go on writing. */
const rule = new InputRule(
  /^---$/,
  (state, _match, start, end) => {
    const $start = state.doc.resolve(start)
    const block = $start.parent
    // Nothing else in the line.
    if (block.type !== N.paragraph || block.content.size !== end - start) return null
    const after = Fragment.fromArray([N.horizontal_rule.create(), N.paragraph.create()])
    const index = $start.index(-1)
    if (!$start.node(-1).canReplace(index, index + 1, after)) return null
    const from = $start.before()
    const tr = state.tr.replaceWith(from, $start.after(), after)
    return tr.setSelection(TextSelection.create(tr.doc, from + 2)).scrollIntoView()
  },
  plain,
)

/** Text between `marker`s (`**bold**`): marked `type`, the markers gone, and what is typed next
 * not. The text starts and ends with a letter, not a space, as Markdown's does. */
function marked(pattern: RegExp, marker: string, type: MarkType): InputRule {
  return new InputRule(
    pattern,
    (state, match, start, end) => {
      const text = match[1]!
      const from = start + marker.length
      const to = from + text.length
      // The last marker's last letter was typed, and isn't in the text yet.
      const tr = state.tr.delete(to, end).delete(start, from)
      tr.addMark(start, start + text.length, type.create())
      return tr.removeStoredMark(type)
    },
    plain,
  )
}

const strong = marked(/(?<!\*)\*\*(?=[^*\s])([^*]*[^*\s])\*\*$/, '**', M.strong)
const em = marked(/(?<!\*)\*(?=[^*\s])([^*]*[^*\s])\*$/, '*', M.em)
const strike = marked(/(?<!~)~~(?=[^~\s])([^~]*[^~\s])~~$/, '~~', M.strike)
const codeMark = marked(/(?<!`)`([^`]+)`$/, '`', M.code)

/** The rules, the first that matches winning. */
export const RULES: readonly InputRule[] = [
  heading,
  quote,
  checklist,
  bullets,
  numbers,
  code,
  rule,
  strong,
  em,
  strike,
  codeMark,
]

/** Markdown as it is typed, in an editor. */
export function shortcuts(): Plugin {
  return inputRules({ rules: RULES })
}

// --- Keys ---

/** Backspace at a block's start: a heading or code becomes text; the first block of a quote, or of
 * a list's item, leaves it as text (the item's box with the item). */
export const toText: Command = (state, dispatch) => {
  const selection = state.selection
  if (!(selection instanceof TextSelection) || selection.$cursor === null) return false
  const $cursor = selection.$cursor
  if ($cursor.parentOffset > 0) return false
  const block = $cursor.parent
  if (block.type === N.heading || block.type === N.code_block) return setBlockType(N.paragraph)(state, dispatch)
  if ($cursor.depth < 2 || $cursor.index(-1) !== 0) return false
  const around = $cursor.node(-1).type
  if (around !== N.list_item && around !== N.blockquote) return false
  const range = $cursor.blockRange()
  const target = range === null ? null : liftTarget(range)
  if (range === null || target === null) return false
  if (dispatch) dispatch(state.tr.lift(range, target).scrollIntoView())
  return true
}

/** The list item `tr`'s caret is in, and where it starts. */
function itemAt(tr: Transaction): { item: Node; pos: number } | null {
  const $head = tr.selection.$head
  for (let d = $head.depth; d > 0; d--) {
    if ($head.node(d).type === N.list_item) return { item: $head.node(d), pos: $head.before(d) }
  }
  return null
}

/** Return in a list's item: a new item, after the caret's text (before it, from the item's start).
 * In a checklist the new item's box is unticked, the other keeping its own. An empty item leaves
 * its list (or, in an item's list, goes out to the list around it). */
export const newItem: Command = (state, dispatch) => {
  const { $from, empty } = state.selection
  if ($from.depth < 2 || $from.node(-1).type !== N.list_item) return false
  const boxed = $from.node(-1).attrs.checked !== null
  const atStart = empty && $from.parentOffset === 0 && $from.index(-1) === 0 && $from.parent.content.size > 0
  return splitListItem(N.list_item)(
    state,
    dispatch &&
      ((tr) => {
        const at = boxed ? itemAt(tr) : null
        if (at !== null) {
          let { item, pos } = at
          const before = tr.doc.resolve(pos).nodeBefore
          if (atStart && before?.type === N.list_item) {
            item = before
            pos -= before.nodeSize
          }
          if (item.attrs.checked !== false) tr.setNodeMarkup(pos, null, { ...item.attrs, checked: false })
        }
        dispatch(tr)
      }),
  )
}

/** Return after ``` and the code's language, alone on a line: code. */
export const codeFence: Command = (state, dispatch) => {
  const { $from, empty } = state.selection
  const block = $from.parent
  if (!empty || block.type !== N.paragraph || $from.parentOffset !== block.content.size) return false
  const fence = /^```([^\s`]*)$/.exec(block.textBetween(0, block.content.size, undefined, '\ufffc'))
  if (fence === null || !$from.node(-1).canReplaceWith($from.index(-1), $from.indexAfter(-1), N.code_block)) {
    return false
  }
  if (dispatch) {
    const start = $from.start()
    const tr = state.tr.delete(start, $from.pos).setBlockType(start, start, N.code_block, { params: fence[1]! })
    dispatch(tr.scrollIntoView())
  }
  return true
}

/** Shift-Return: a line break where a block can have one. */
export const lineBreak: Command = (state, dispatch) => {
  const { $from, $to } = state.selection
  if (!$from.sameParent($to) || !$from.parent.isTextblock || $from.parent.type.spec.code === true) return false
  if ($from.parent.type.contentMatch.matchType(N.hard_break) === null) return false
  if (dispatch) dispatch(state.tr.replaceSelectionWith(N.hard_break.create()).scrollIntoView())
  return true
}

/** The list item the selection starts in, unless it is in a table's cell inside that item. */
function inItem(state: EditorState): boolean {
  const { $from } = state.selection
  for (let d = $from.depth; d > 0; d--) {
    const type = $from.node(d).type
    if (type === N.list_item) return true
    if (type === N.table_cell || type === N.table_header) return false
  }
  return false
}

/** Tab in a list: the item goes in, under the one before it (the first stays). */
export const indent: Command = (state, dispatch) => {
  if (!inItem(state)) return false
  sinkListItem(N.list_item)(state, dispatch)
  return true
}

/** Shift-Tab in a list: an item in an item's list goes out to the list around it (a list's own
 * items stay). */
export const outdent: Command = (state, dispatch) => {
  if (!inItem(state)) return false
  const { $from, $to } = state.selection
  const range = $from.blockRange($to, (node) => node.firstChild?.type === N.list_item)
  if (range !== null && range.depth >= 2 && $from.node(range.depth - 1).type === N.list_item) {
    liftListItem(N.list_item)(state, dispatch)
  }
  return true
}

const ENTER = baseKeymap['Enter']!

/** Shift-Cmd-Up and Down: the block the caret is in moved up or down (staying put at the start or
 * end, rather than choosing text, as the keys would). */
function moveKey(by: -1 | 1): Command {
  return (state, dispatch) => {
    const block = chosenBlock(state)
    if (block === null) return false
    const tr = movedBlock(state, block.pos, by)
    if (tr !== null && dispatch) dispatch(tr)
    return true
  }
}

/** The page's own keys, before those of any text box (`baseKeymap`). */
export function pageKeys(mac: boolean): Record<string, Command> {
  const keys: Record<string, Command> = {
    'Mod-z': undo,
    'Shift-Mod-z': redo,
    'Mod-b': markKey('strong'),
    'Mod-i': markKey('em'),
    'Shift-Mod-s': markKey('strike'),
    'Mod-e': markKey('code'),
    // Markdown has no underline: the browser's own would come and go.
    'Mod-u': () => true,
    'Mod-Enter': chainCommands(rowBelow, tick),
    'Mod-d': duplicate,
    'Shift-Mod-ArrowUp': moveKey(-1),
    'Shift-Mod-ArrowDown': moveKey(1),
    Enter: chainCommands(cellDown(1), newItem, codeFence, ENTER),
    'Shift-Enter': chainCommands(exitCode, cellDown(-1), lineBreak, newItem, ENTER),
    Backspace: chainCommands(undoInputRule, deleteSelection, toText, joinBackward, selectNodeBackward),
    Tab: chainCommands(nextCell(1), indent),
    'Shift-Tab': chainCommands(nextCell(-1), outdent),
  }
  if (!mac) keys['Mod-y'] = redo
  return keys
}

/** The keys, as plugins: the page's, then those of any text box. */
export function keys(mac: boolean): Plugin[] {
  return [keymap(pageKeys(mac)), keymap(baseKeymap)]
}
