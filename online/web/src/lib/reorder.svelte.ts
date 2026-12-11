// Dragging a row of a list to a new place with the pointer (a project's pins on Pinned, the active
// projects in Manage Projects), as the desktop app did: the row stays where it is, a copy of it with
// its name follows the pointer, and a line shows where it would land; on release it moves there at
// once. (A board's cards open a slot instead: drag.svelte.ts.) A mouse or pen drags once it moves a
// few pixels, a finger once it holds still a moment, as on the board. Escape, the browser taking
// the pointer back or the window losing focus cancel. The rules are in reorder.ts.
import { edgeStep, wheelStep } from './board'
import { swallowClick, TOUCH_HOLD } from './drag.svelte'
import { dropAnchors, type Anchors } from './reorder'

/** How far a mouse or pen moves with its button down before a press becomes a drag. */
const MOUSE_SLOP = 4
/** How far a finger may move while it holds a row; further, and the page scrolls instead. */
const TOUCH_SLOP = 8
/** How wide the copy that follows the pointer is at most (the desktop app's), so the line beside it
 * shows. */
const LIFTED_WIDTH = 240

/** What a list gives the drag. Its rows are its element's children with `data-row` (their id). */
export interface RowDragHost {
  /** The rows of `list` that can move, in their order, as they are now. */
  ids(list: string): readonly string[]
  /** Moves the row there: shown at once and sent. */
  move(list: string, id: string, anchors: Anchors): void
  /** The lifted copy, once drawn. */
  lifted(): HTMLElement | null
}

interface Press {
  pointer: number
  touch: boolean
  list: string
  id: string
  title: string
  row: HTMLElement
  x0: number
  y0: number
  x: number
  y: number
  /** Where the pointer holds the row, from its corner. */
  dx: number
  dy: number
  hold: ReturnType<typeof setTimeout> | null
}

/** The row being dragged: its list, its id, what the copy that follows the pointer says, and how
 * wide that is. */
export interface Lifted {
  list: string
  id: string
  title: string
  width: number
}

export class RowDrag {
  lifted = $state.raw<Lifted | null>(null)
  /** Where the row would land: null over its own place, beside its list, or before the pointer
   * has been over one of its rows. */
  hint = $state.raw<Anchors | null>(null)

  #host: RowDragHost
  #press: Press | null = null
  #dragging = false
  #frame = 0
  /** What scrolls the list, found as the drag starts. */
  #scroller: HTMLElement | null = null

  constructor(host: RowDragHost) {
    this.#host = host
  }

  /** A press on row `id` of `list` (the element listening, a child of the list's element): it may
   * become a drag. A press on a button in the row is the button's. */
  down(e: PointerEvent, list: string, id: string, title: string): void {
    if (this.#press !== null || !e.isPrimary) return
    const touch = e.pointerType === 'touch'
    if (!touch && (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey)) return
    if (e.target instanceof Element && e.target.closest('button') !== null) return
    if (!this.#host.ids(list).includes(id)) return
    this.#press = {
      pointer: e.pointerId,
      touch,
      list,
      id,
      title,
      row: e.currentTarget as HTMLElement,
      x0: e.clientX,
      y0: e.clientY,
      x: e.clientX,
      y: e.clientY,
      dx: 0,
      dy: 0,
      hold: touch ? setTimeout(() => this.#lift(), TOUCH_HOLD) : null,
    }
    this.#listen(true)
  }

  /** Ends a drag now, nothing moved: when changes can't be made any more, or the row goes. */
  cancel(): void {
    this.#end()
  }

  /** For the list's `touchmove`, which must be listening (not passively) before the touch starts:
   * keeps the page from scrolling under a finger that drags a row. */
  touchMove = (e: TouchEvent): void => {
    if (this.#dragging && e.cancelable) e.preventDefault()
  }

  /** The list is going: stop listening, and leave nothing behind. */
  destroy(): void {
    this.#end()
  }

  #listen(on: boolean): void {
    if (on) {
      addEventListener('pointermove', this.#onMove)
      addEventListener('pointerup', this.#onUp)
      addEventListener('pointercancel', this.#onCancel)
      addEventListener('keydown', this.#onKey, true)
      addEventListener('blur', this.#onBlur)
      addEventListener('contextmenu', this.#onContextMenu)
      addEventListener('wheel', this.#onWheel, { passive: false })
    } else {
      removeEventListener('pointermove', this.#onMove)
      removeEventListener('pointerup', this.#onUp)
      removeEventListener('pointercancel', this.#onCancel)
      removeEventListener('keydown', this.#onKey, true)
      removeEventListener('blur', this.#onBlur)
      removeEventListener('contextmenu', this.#onContextMenu)
      removeEventListener('wheel', this.#onWheel)
    }
  }

  #onMove = (e: PointerEvent): void => {
    const p = this.#press
    if (p === null || e.pointerId !== p.pointer) return
    p.x = e.clientX
    p.y = e.clientY
    if (!this.#dragging) {
      const moved = Math.hypot(p.x - p.x0, p.y - p.y0)
      if (p.touch && moved > TOUCH_SLOP) this.#end()
      else if (!p.touch && moved >= MOUSE_SLOP) this.#lift()
    } else {
      this.#schedule()
    }
  }

  #onUp = (e: PointerEvent): void => {
    const p = this.#press
    if (p === null || e.pointerId !== p.pointer) return
    if (!this.#dragging) {
      this.#end()
      return
    }
    p.x = e.clientX
    p.y = e.clientY
    this.#track()
    swallowClick()
    const hint = this.hint
    this.#end()
    if (hint !== null) this.#host.move(p.list, p.id, hint)
  }

  #onCancel = (e: PointerEvent): void => {
    if (this.#press !== null && e.pointerId === this.#press.pointer) this.#end()
  }

  // Escape ends the drag and nothing else: not a dialog the list is in.
  #onKey = (e: KeyboardEvent): void => {
    if (e.key !== 'Escape' || !this.#dragging) return
    e.preventDefault()
    e.stopPropagation()
    this.#end()
  }

  #onBlur = (): void => this.#end()

  #onContextMenu = (e: Event): void => {
    // A long press on a touch screen asks for the menu, which would end the drag.
    if (this.#press?.touch || this.#dragging) e.preventDefault()
  }

  /** The copy is under the pointer, so the wheel turns over it: it scrolls the list as it would
   * with no row lifted, and the line follows. */
  #onWheel = (e: WheelEvent): void => {
    if (!this.#dragging || this.#scroller === null) return
    e.preventDefault()
    const scroller = this.#scroller
    const step = wheelStep(e, scroller.clientWidth, scroller.clientHeight)
    const before = scroller.scrollTop
    scroller.scrollTop = before + step.y
    if (scroller.scrollTop !== before) this.#schedule()
  }

  /** The press becomes a drag. */
  #lift(): void {
    const p = this.#press
    if (p === null || this.#dragging) return
    if (p.hold !== null) clearTimeout(p.hold)
    p.hold = null
    if (!p.row.isConnected || !this.#host.ids(p.list).includes(p.id)) {
      this.#end()
      return
    }
    const box = p.row.getBoundingClientRect()
    const width = Math.min(box.width, LIFTED_WIDTH)
    // The copy stays under the pointer where it held the row, as near that place as its width
    // allows.
    p.dx = Math.min(Math.max(p.x0 - box.left, 12), width - 12)
    p.dy = p.y0 - box.top
    this.#dragging = true
    this.#scroller = scrollerOf(p.row)
    this.lifted = { list: p.list, id: p.id, title: p.title, width }
    this.hint = null
    getSelection()?.removeAllRanges()
    this.#schedule()
  }

  #schedule(): void {
    if (this.#frame === 0) this.#frame = requestAnimationFrame(this.#step)
  }

  /** One frame of a drag: the copy under the pointer, the line, and scrolling near the ends. */
  #step = (): void => {
    this.#frame = 0
    const p = this.#press
    if (p === null || !this.#dragging) return
    // The row went meanwhile (someone took it away): nothing to drag.
    if (!this.#host.ids(p.list).includes(p.id)) {
      this.#end()
      return
    }
    const lifted = this.#host.lifted()
    if (lifted !== null) lifted.style.transform = `translate(${p.x - p.dx}px, ${p.y - p.dy}px)`
    this.#track()
    const scroller = this.#scroller
    if (scroller !== null) {
      const box = scroller.getBoundingClientRect()
      const step = edgeStep(p.y, box.top, box.bottom)
      const before = scroller.scrollTop
      scroller.scrollTop = before + step
      if (scroller.scrollTop !== before) this.#schedule()
    }
  }

  /** Where the row would land for the pointer where it is: above or below the middle of the row of
   * its list under it; nowhere beside the list; as before between two rows. */
  #track(): void {
    const p = this.#press
    const list = p?.row.parentElement
    if (p === null || list == null) return
    const box = list.getBoundingClientRect()
    if (p.x < box.left || p.x > box.right || p.y < box.top || p.y > box.bottom) {
      this.#hint(null)
      return
    }
    for (const row of list.children) {
      if (!(row instanceof HTMLElement) || row.dataset.row === undefined) continue
      const r = row.getBoundingClientRect()
      if (p.y < r.top || p.y >= r.bottom) continue
      const below = p.y >= r.top + r.height / 2
      this.#hint(dropAnchors(this.#host.ids(p.list), p.id, row.dataset.row, below))
      return
    }
  }

  #hint(next: Anchors | null): void {
    const now = this.hint
    if (now?.after !== next?.after || now?.before !== next?.before) this.hint = next
  }

  /** Back to waiting for a press: the copy and the line go. */
  #end(): void {
    if (this.#press?.hold != null) clearTimeout(this.#press.hold)
    if (this.#press !== null) this.#listen(false)
    this.#press = null
    this.#dragging = false
    this.#scroller = null
    cancelAnimationFrame(this.#frame)
    this.#frame = 0
    this.lifted = null
    this.hint = null
  }
}

/** The nearest box around `element` that scrolls up and down. */
function scrollerOf(element: HTMLElement): HTMLElement | null {
  for (let e = element.parentElement; e !== null; e = e.parentElement) {
    const overflow = getComputedStyle(e).overflowY
    if (overflow === 'auto' || overflow === 'scroll') return e
  }
  return null
}
