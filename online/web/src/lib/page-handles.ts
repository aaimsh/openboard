// The handle beside each block of a page's editor (W7), as in Notion: it shows by the block the
// mouse is over, on the side the block reads from; `+` adds a line after the block (Alt: before
// it) with `/` typed, which opens the block menu; the grip drags the block to another place, and a
// click on it opens the block's menu. A block is a list's item, or a block of the page
// (`page-commands.ts`). While its menu is open, the block shows as chosen and keeps the handle (a
// table's cell its menu is for shows as chosen too).
// A block dragged by its grip goes beside a block of its level (`dropBeside`), where a line shows
// while it is dragged; the editor's own dragging (of chosen text) is left as it is.
import type { Node, Slice } from 'prosemirror-model'
import { NodeSelection, Plugin, PluginKey, type EditorState, type Transaction } from 'prosemirror-state'
import { TableMap } from 'prosemirror-tables'
import { Decoration, DecorationSet, type EditorView } from 'prosemirror-view'
import { PATHS } from './icons'
import { added, blockAround, blockAt, dropBeside, dropped, menuCell, type Block } from './page-commands'
import { schema } from './page-doc'

const N = schema.nodes

export interface HandleOptions {
  /** A Mac's words (Option, not Alt). */
  mac: boolean
  /** The grip was clicked: the menu of the block at `pos`. */
  onmenu(pos: number): void
  /** What a dragged block carries as text (Markdown). */
  text(slice: Slice): string
}

/** The block whose menu is open, if one is: it shows as chosen. */
interface Picked {
  pos: number | null
}

const key = new PluginKey<Picked>('page-handles')

/** The block whose menu is open set (or, with null, none). */
export function picking(tr: Transaction, pos: number | null): Transaction {
  return tr.setMeta(key, pos)
}

/** Where the block whose menu is open starts, if one is (where it is now, after changes). */
export function pickedAt(state: EditorState): number | null {
  return key.getState(state)?.pos ?? null
}

/** Where the grip is drawn, while the handle shows (not where nothing hovers: a phone). */
export function gripBox(view: EditorView): DOMRect | null {
  const grip = view.dom.parentElement?.querySelector(':scope > .handle.show > .grip')
  const box = grip?.getBoundingClientRect()
  return box === undefined || box.width === 0 ? null : box
}

/** The block the mouse is over, from what `posAtCoords` found there. */
function blockUnder(doc: Node, hit: { pos: number; inside: number }): Block | null {
  const inner = hit.inside >= 0 ? doc.nodeAt(hit.inside) : null
  const found =
    inner === null
      ? blockAround(doc.resolve(hit.pos))
      : blockAround(doc.resolve(inner.isLeaf || inner.isInline ? hit.inside : hit.inside + 1))
  // Over a list but none of its items: the item by the place found.
  if (found === null || blockAt(doc, found.pos) !== null) return found
  const near = blockAround(doc.resolve(hit.pos))
  return near !== null && blockAt(doc, near.pos) !== null ? near : null
}

function svg(path: string): SVGSVGElement {
  const drawing = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  drawing.setAttribute('class', 'i')
  drawing.setAttribute('viewBox', '0 0 24 24')
  drawing.setAttribute('aria-hidden', 'true')
  const line = document.createElementNS('http://www.w3.org/2000/svg', 'path')
  line.setAttribute('d', path)
  drawing.append(line)
  return drawing
}

/** Six dots, two by three. */
const GRIP = 'M9 6h.01M15 6h.01M9 12h.01M15 12h.01M9 18h.01M15 18h.01'

export function handles(options: HandleOptions): Plugin<Picked> {
  return new Plugin<Picked>({
    key,
    state: {
      init: () => ({ pos: null }),
      apply(tr, value, _old, state) {
        const meta = tr.getMeta(key) as number | null | undefined
        if (meta !== undefined) return { pos: meta }
        if (value.pos === null || !tr.docChanged) return value
        const mapped = tr.mapping.mapResult(value.pos, 1)
        return { pos: mapped.deleted || blockAt(state.doc, mapped.pos) === null ? null : mapped.pos }
      },
    },
    props: {
      decorations(state: EditorState) {
        const { pos } = key.getState(state)!
        const node = pos === null ? null : state.doc.nodeAt(pos)
        if (node === null || pos === null) return null
        const shown = [Decoration.node(pos, pos + node.nodeSize, { class: 'picked' })]
        // A table's menu is for one of its cells, which shows as chosen too.
        if (node.type === N.table) {
          const { row, column } = menuCell(state, pos)
          const map = TableMap.get(node)
          const cell = pos + 1 + map.map[row * map.width + column]!
          shown.push(Decoration.node(cell, cell + state.doc.nodeAt(cell)!.nodeSize, { class: 'picked-cell' }))
        }
        return DecorationSet.create(state.doc, shown)
      },
    },
    view(view) {
      const bar = document.createElement('div')
      bar.className = 'handle'
      const add = document.createElement('button')
      add.type = 'button'
      add.className = 'add'
      add.tabIndex = -1
      add.setAttribute('aria-label', 'Add a block')
      add.title = `Click to add below\n${options.mac ? 'Option' : 'Alt'}-click to add above`
      add.append(svg(PATHS.plus))
      const grip = document.createElement('button')
      grip.type = 'button'
      grip.className = 'grip'
      grip.tabIndex = -1
      grip.draggable = true
      grip.setAttribute('aria-label', 'Block menu')
      grip.title = 'Drag to move\nClick to open menu'
      grip.append(svg(GRIP))
      bar.append(add, grip)
      // Where a block dragged by the grip would go.
      const line = document.createElement('div')
      line.className = 'drop-line'
      const host = view.dom.parentElement!
      host.append(bar, line)

      /** The block the handle is beside, while it shows. */
      let at: Block | null = null
      let frame = 0
      let moved: MouseEvent | null = null
      /** The block being dragged by the grip, in the page as it was then. */
      let carried: { block: Block; doc: Node } | null = null

      const hide = () => {
        at = null
        bar.classList.remove('show')
      }

      /** The handle by the block at `pos`: beside its first line, on the side it reads from. */
      const place = (block: Block) => {
        const dom = view.nodeDOM(block.pos)
        if (!(dom instanceof HTMLElement) || bar.offsetParent === null) return hide()
        const box = dom.getBoundingClientRect()
        const base = bar.offsetParent.getBoundingClientRect()
        const line = dom.matches('p,h1,h2,h3,h4,h5,h6,pre') ? dom : dom.querySelector('p,h1,h2,h3,h4,h5,h6,pre')
        const style = getComputedStyle(line ?? dom)
        const height = parseFloat(style.lineHeight)
        const top = line === null ? box.top : line.getBoundingClientRect().top + parseFloat(style.paddingTop)
        const middle = line === null || Number.isNaN(height) ? box.top + box.height / 2 : top + height / 2
        // A list's item: beside its bullet, at the list's edge.
        const edge = block.node.type === N.list_item ? (dom.parentElement?.getBoundingClientRect() ?? box) : box
        const rtl = getComputedStyle(dom).direction === 'rtl'
        bar.classList.toggle('rtl', rtl)
        bar.classList.add('show')
        const width = bar.offsetWidth
        const left = rtl ? edge.right : edge.left - width
        bar.style.left = `${Math.round(left - base.left)}px`
        bar.style.top = `${Math.round(middle - bar.offsetHeight / 2 - base.top)}px`
        at = block
      }

      /** The block under the mouse at `e`: over the margins beside the text too, as if over it. */
      const under = (e: MouseEvent, margins = false): Block | null => {
        const box = view.dom.getBoundingClientRect()
        const x = Math.min(Math.max(e.clientX, box.left + 1), box.right - 1)
        const y = margins ? Math.min(Math.max(e.clientY, box.top + 1), box.bottom - 1) : e.clientY
        const hit = view.posAtCoords({ left: x, top: y })
        return hit === null ? null : blockUnder(view.state.doc, hit)
      }

      const follow = () => {
        frame = 0
        const e = moved
        moved = null
        if (e === null || !view.editable || carried !== null || key.getState(view.state)!.pos !== null) return
        const block = under(e)
        if (block === null) hide()
        else if (at?.pos !== block.pos || at.node !== block.node || !bar.classList.contains('show')) place(block)
      }
      const mousemove = (e: MouseEvent) => {
        moved = e
        if (frame === 0) frame = requestAnimationFrame(follow)
      }
      const mouseleave = () => {
        if (key.getState(view.state)!.pos === null && carried === null) hide()
      }
      host.addEventListener('mousemove', mousemove)
      host.addEventListener('mouseleave', mouseleave)
      // Typing hides it until the mouse moves again.
      view.dom.addEventListener('keydown', hide)

      // --- Dragging a block by the grip ---

      /** Where the block being dragged goes with the mouse at `e`: beside which block, and whether
       * after it (the mouse past its middle). Null where it would stay, or the page changed. */
      const target = (e: DragEvent): { beside: Block; after: boolean } | null => {
        if (carried === null || carried.doc !== view.state.doc) return null
        const over = under(e, true)
        const beside = over === null ? null : dropBeside(view.state.doc, carried.block, over)
        const dom = beside === null ? null : view.nodeDOM(beside.pos)
        if (beside === null || !(dom instanceof HTMLElement)) return null
        const box = dom.getBoundingClientRect()
        return { beside, after: e.clientY > box.top + box.height / 2 }
      }

      /** The line where the block would go: between the block it goes beside and the one on that
       * side of it, as wide as they are. */
      const showLine = (to: { beside: Block; after: boolean } | null) => {
        const dom = to === null ? null : view.nodeDOM(to.beside.pos)
        // Shown first: hidden, it is drawn nowhere, so it has nothing to be placed in.
        if (to !== null && dom instanceof HTMLElement) line.classList.add('show')
        if (to === null || !(dom instanceof HTMLElement) || line.offsetParent === null) {
          line.classList.remove('show')
          return
        }
        const box = dom.getBoundingClientRect()
        const next = to.after ? dom.nextElementSibling : dom.previousElementSibling
        const edge = to.after ? box.bottom : box.top
        const other =
          next === null ? edge : to.after ? next.getBoundingClientRect().top : next.getBoundingClientRect().bottom
        const base = line.offsetParent.getBoundingClientRect()
        line.style.left = `${Math.round(box.left - base.left)}px`
        line.style.width = `${Math.round(box.width)}px`
        line.style.top = `${Math.round((edge + other) / 2 - base.top - 1)}px`
      }

      // Before the editor's own handling (which would place it as dragged text), and not shown by
      // its drop cursor: a block dragged by the grip is the handle's alone.
      const dragover = (e: DragEvent) => {
        if (carried === null) return
        e.preventDefault()
        e.stopPropagation()
        if (e.dataTransfer !== null) e.dataTransfer.dropEffect = 'move'
        showLine(target(e))
      }
      const drop = (e: DragEvent) => {
        if (carried === null) return
        e.preventDefault()
        e.stopPropagation()
        const to = target(e)
        const block = carried.block
        carried = null
        showLine(null)
        const tr = to === null ? null : dropped(view.state, block, to.beside, to.after)
        if (tr === null) return
        view.dispatch(tr)
        view.focus()
      }
      const dragleave = (e: DragEvent) => {
        if (carried !== null && !(e.relatedTarget instanceof globalThis.Node && host.contains(e.relatedTarget))) {
          showLine(null)
        }
      }
      host.addEventListener('dragover', dragover, true)
      host.addEventListener('drop', drop, true)
      host.addEventListener('dragleave', dragleave)

      add.addEventListener('mousedown', (e) => e.preventDefault())
      add.addEventListener('click', (e) => {
        if (at === null || !view.editable) return
        const tr = added(view.state, at.pos, e.altKey)
        if (tr === null) return
        view.dispatch(tr)
        view.focus()
        hide()
      })
      grip.addEventListener('click', () => {
        if (at !== null && view.editable) options.onmenu(at.pos)
      })
      grip.addEventListener('dragstart', (e) => {
        if (at === null || e.dataTransfer === null || !view.editable) {
          e.preventDefault()
          return
        }
        carried = { block: at, doc: view.state.doc }
        // Elsewhere (another app, a field), it is its text, as copied.
        e.dataTransfer.clearData()
        e.dataTransfer.setData('text/plain', options.text(NodeSelection.create(view.state.doc, at.pos).content()))
        e.dataTransfer.effectAllowed = 'copyMove'
        const dom = view.nodeDOM(at.pos)
        if (dom instanceof HTMLElement) e.dataTransfer.setDragImage(dom, 0, 0)
        bar.classList.remove('show')
      })
      grip.addEventListener('dragend', () => {
        carried = null
        showLine(null)
        hide()
      })

      return {
        update(view, before) {
          const picked = key.getState(view.state)!.pos
          if (picked !== null) {
            const node = view.state.doc.nodeAt(picked)
            if (node !== null && (at?.pos !== picked || at.node !== node)) place({ pos: picked, node })
          } else if (view.state.doc !== before.doc || !view.editable) {
            hide()
          }
        },
        destroy() {
          if (frame !== 0) cancelAnimationFrame(frame)
          host.removeEventListener('mousemove', mousemove)
          host.removeEventListener('mouseleave', mouseleave)
          host.removeEventListener('dragover', dragover, true)
          host.removeEventListener('drop', drop, true)
          host.removeEventListener('dragleave', dragleave)
          view.dom.removeEventListener('keydown', hide)
          bar.remove()
          line.remove()
        },
      }
    },
  })
}
