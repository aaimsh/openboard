// Dragging cards on the board with the pointer (mouse, pen or a finger), as the Mac app does it
// (BoardDrag.swift). The card lifts and follows the pointer; its lane closes up and the lane under
// the pointer opens a slot where it would go. On release the move is made at once and the lifted
// card glides into the slot, where the real card waits out of sight and takes its place in the
// same frame. The browser's own drag and drop drops its picture on release, which reads as a jump.
//
// A mouse or pen drags once it moves a few pixels; a finger holds still for a moment first, so a
// swipe still scrolls. Escape, the browser taking the pointer back, or the window losing focus
// cancel: the card glides home. The rules (which slot, what the server is told, how fast lists
// scroll near their ends) are in board.ts; this file measures the page and moves things.
import { tick } from 'svelte'
import { edgeStep, indexAt, laneAt, moveFor, wheelStep, type Slot } from './board'
import { reducedMotion } from './motion'
import type { Op } from './state/ops'
import type { TaskRecord } from './types/TaskRecord'

/** How far a mouse or pen moves with its button down before a press becomes a drag. */
const MOUSE_SLOP = 4
/** How long a finger holds a card before it lifts... */
export const TOUCH_HOLD = 350
/** ...and how far it may move meanwhile; further, and the page scrolls instead. */
const TOUCH_SLOP = 8
/** How long the lifted card glides into its slot: a timing curve, not a spring, so it ends on
 * time (the Mac app's 0.17 s). */
const GLIDE_MS = 170

/** What the board gives the drag. */
export interface DragHost {
  /** The board: its children are the lanes (`[data-lane]`), holding their list of cards
   * (`.cards`, positioned), whose items are the cards (`[data-task]`, the dragged one `.away`)
   * and the slot. */
  board(): HTMLElement | null
  /** The lifted card, once drawn. */
  lifted(): HTMLElement | null
  /** The cards a lane shows now, in order. */
  cards(lane: string): readonly TaskRecord[]
  /** Shows the change at once and sends it; false when it can't be made (the person is told). */
  change(op: Op): boolean
}

interface Press {
  pointer: number
  touch: boolean
  task: TaskRecord
  /** Where the card was: its lane, and its place among the cards the lane shows. */
  from: Slot
  card: HTMLElement
  /** Where the pointer went down, and where it is now. */
  x0: number
  y0: number
  x: number
  y: number
  /** Where the pointer holds the card, from the card's corner. */
  dx: number
  dy: number
  hold: ReturnType<typeof setTimeout> | null
}

type Phase = 'idle' | 'pressed' | 'dragging' | 'landing'

export class CardDrag {
  /** The card being dragged: kept in its lane, out of sight. */
  dragged = $state<string | null>(null)
  /** Where it would go now. */
  slot = $state<Slot | null>(null)
  /** How tall the slot is: the card's height. */
  height = $state(0)
  /** The lifted card under the pointer, and its width. */
  lifted = $state.raw<{ task: TaskRecord; width: number } | null>(null)
  /** The card waiting out of sight in its new place while the lifted one glides to it. */
  landing = $state<string | null>(null)

  #host: DragHost
  #phase: Phase = 'idle'
  #press: Press | null = null
  #frame = 0

  constructor(host: DragHost) {
    this.#host = host
  }

  /** A press on a card in `lane`: it may become a drag. */
  down(e: PointerEvent, task: TaskRecord, lane: string): void {
    if (this.#phase !== 'idle' || !e.isPrimary) return
    const touch = e.pointerType === 'touch'
    if (!touch && (e.button !== 0 || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey)) return
    const index = this.#host.cards(lane).findIndex((t) => t.id === task.id)
    if (index < 0) return
    this.#press = {
      pointer: e.pointerId,
      touch,
      task,
      from: { lane, index },
      card: e.currentTarget as HTMLElement,
      x0: e.clientX,
      y0: e.clientY,
      x: e.clientX,
      y: e.clientY,
      dx: 0,
      dy: 0,
      hold: touch ? setTimeout(() => this.#lift(), TOUCH_HOLD) : null,
    }
    this.#phase = 'pressed'
    this.#listen(true)
  }

  /** Ends a drag now, the card going home: when editing stops being possible, or the card goes. */
  cancel(): void {
    if (this.#phase === 'pressed') this.#reset()
    else if (this.#phase === 'dragging') void this.#land(null)
  }

  /** For the board's `touchmove`, which must be listening (not passively) before the touch starts:
   * keeps the page from scrolling under a finger that drags a card. */
  touchMove = (e: TouchEvent): void => {
    if (this.#phase === 'dragging' && e.cancelable) e.preventDefault()
  }

  /** The board is going: stop listening, and leave nothing behind. */
  destroy(): void {
    this.#reset()
    cancelAnimationFrame(this.#frame)
    this.#frame = 0
    this.#phase = 'idle'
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
    if (this.#phase === 'pressed') {
      const moved = Math.hypot(p.x - p.x0, p.y - p.y0)
      if (p.touch && moved > TOUCH_SLOP) this.#reset()
      else if (!p.touch && moved >= MOUSE_SLOP) this.#lift()
    } else if (this.#phase === 'dragging') {
      this.#schedule()
    }
  }

  #onUp = (e: PointerEvent): void => {
    const p = this.#press
    if (p === null || e.pointerId !== p.pointer) return
    if (this.#phase === 'pressed') {
      this.#reset()
    } else if (this.#phase === 'dragging') {
      p.x = e.clientX
      p.y = e.clientY
      swallowClick()
      void this.#land(this.#find(p.x, p.y).slot)
    }
  }

  #onCancel = (e: PointerEvent): void => {
    if (this.#press !== null && e.pointerId === this.#press.pointer) this.cancel()
  }

  #onKey = (e: KeyboardEvent): void => {
    if (e.key !== 'Escape') return
    e.preventDefault()
    e.stopPropagation()
    this.cancel()
  }

  #onBlur = (): void => this.cancel()

  #onContextMenu = (e: Event): void => {
    // A long press on a touch screen asks for the menu, which would end the drag.
    if (this.#press?.touch || this.#phase === 'dragging') e.preventDefault()
  }

  /** The lifted card is under the pointer, so the wheel turns over it: it scrolls the lane the
   * pointer is over, and the board sideways, as it would with no card lifted; the slot follows. */
  #onWheel = (e: WheelEvent): void => {
    if (this.#phase !== 'dragging') return
    e.preventDefault()
    const { list } = this.#find(e.clientX, e.clientY)
    const board = this.#host.board()
    const step = wheelStep(e, board?.clientWidth ?? 0, list?.clientHeight ?? 0)
    let scrolled = list !== null && scroll(list, 'scrollTop', step.y)
    if (board !== null) scrolled = scroll(board, 'scrollLeft', step.x) || scrolled
    if (scrolled) this.#schedule()
  }

  /** The press becomes a drag. */
  #lift(): void {
    const p = this.#press
    if (p === null || this.#phase !== 'pressed') return
    if (p.hold !== null) clearTimeout(p.hold)
    p.hold = null
    const box = p.card.getBoundingClientRect()
    p.dx = p.x0 - box.left
    p.dy = p.y0 - box.top
    this.#phase = 'dragging'
    this.height = box.height
    this.lifted = { task: p.task, width: box.width }
    this.dragged = p.task.id
    this.slot = p.from
    getSelection()?.removeAllRanges()
    this.#schedule()
  }

  #schedule(): void {
    if (this.#frame === 0) this.#frame = requestAnimationFrame(this.#step)
  }

  /** One frame of a drag: the lifted card under the pointer, the slot, and scrolling near edges. */
  #step = (): void => {
    this.#frame = 0
    const p = this.#press
    if (p === null || this.#phase !== 'dragging') return
    const lifted = this.#host.lifted()
    if (lifted !== null) lifted.style.transform = `translate(${p.x - p.dx}px, ${p.y - p.dy}px) rotate(2deg)`
    const { slot, list } = this.#find(p.x, p.y)
    if (slot?.lane !== this.slot?.lane || slot?.index !== this.slot?.index) this.slot = slot
    // Near an end of the lane's list or of the board, they scroll, and go on while the pointer
    // stays there.
    let scrolled = false
    if (list !== null) {
      const box = list.getBoundingClientRect()
      scrolled = scroll(list, 'scrollTop', edgeStep(p.y, box.top, box.bottom))
    }
    const board = this.#host.board()
    if (board !== null) {
      const box = board.getBoundingClientRect()
      scrolled = scroll(board, 'scrollLeft', edgeStep(p.x, box.left, box.right)) || scrolled
    }
    if (scrolled) this.#schedule()
  }

  /** The slot under the pointer, and the list of cards it is in. */
  #find(x: number, y: number): { slot: Slot | null; list: HTMLElement | null } {
    const board = this.#host.board()
    if (board === null) return { slot: null, list: null }
    const lanes = [...board.children].filter(
      (lane): lane is HTMLElement => lane instanceof HTMLElement && lane.dataset.lane !== undefined,
    )
    const i = laneAt(
      x,
      y,
      board.getBoundingClientRect(),
      lanes.map((lane) => lane.getBoundingClientRect()),
    )
    const lane = i === null ? undefined : lanes[i]
    const list = lane?.querySelector<HTMLElement>('.cards')
    if (lane === undefined || list == null) return { slot: null, list: null }
    const top = list.getBoundingClientRect().top + list.clientTop - list.scrollTop
    return { slot: { lane: lane.dataset.lane!, index: slotIn(list, y - top) }, list }
  }

  /** The drag ends: the move is made at once (none for `null`, or where the card was) and the
   * lifted card glides to wherever the card is then. */
  async #land(slot: Slot | null): Promise<void> {
    const p = this.#press
    if (p === null) return
    this.#phase = 'landing'
    this.#listen(false)
    cancelAnimationFrame(this.#frame)
    this.#frame = 0
    const others = slot === null ? [] : this.#host.cards(slot.lane).flatMap((t) => (t.id === p.task.id ? [] : [t.id]))
    const op = moveFor(p.task.id, p.from, slot, others)
    this.landing = p.task.id
    this.dragged = null
    this.slot = null
    // Refused here, the card stays where it was and the person is told; it glides back there.
    if (op !== null) this.#host.change(op)
    await tick()
    const lifted = this.#host.lifted()
    const card = this.#host.board()?.querySelector<HTMLElement>(`[data-task="${p.task.id}"]`)
    if (lifted !== null && card != null && !reducedMotion()) {
      const to = card.getBoundingClientRect()
      const glide = lifted.animate(
        [{ transform: lifted.style.transform }, { transform: `translate(${to.left}px, ${to.top}px)` }],
        { duration: GLIDE_MS, easing: 'cubic-bezier(0.2, 0, 0, 1)', fill: 'forwards' },
      )
      await glide.finished.catch(() => undefined)
    }
    // The real card shows as the lifted one goes, in the same frame.
    this.lifted = null
    this.landing = null
    this.#press = null
    this.#phase = 'idle'
  }

  /** A press that didn't become a drag. */
  #reset(): void {
    if (this.#press?.hold != null) clearTimeout(this.#press.hold)
    this.#press = null
    if (this.#phase === 'pressed') this.#phase = 'idle'
    this.#listen(false)
  }
}

/** The slot for a pointer `y` px below the top of a list's content (indexAt). Each card's middle is
 * taken as if the dragged card and the slot weren't there, so what the pointer is measured against
 * stays put while the slot moves, and from layout positions, so cards sliding into place don't
 * throw it off. */
export function slotIn(list: HTMLElement, y: number): number {
  const items = list.children as HTMLCollectionOf<HTMLElement>
  const holes: number[] = []
  for (let i = 0; i < items.length; i++) {
    const item = items[i]!
    if (item.dataset.task === undefined || item.classList.contains('away')) holes.push(i)
  }
  const gap = parseFloat(getComputedStyle(list).rowGap) || 0
  const shifts = holes.map((i) => {
    const height = items[i]!.offsetHeight
    return { after: i, by: height > 0 ? height + gap : 0 }
  })
  const middle = (i: number) => {
    const item = items[i]!
    let at = item.offsetTop + item.offsetHeight / 2
    for (const shift of shifts) if (shift.after < i) at -= shift.by
    return at
  }
  return indexAt(items.length, holes, middle, y)
}

/** Scrolls `element` by `step`; true when it moved. */
function scroll(element: HTMLElement, side: 'scrollTop' | 'scrollLeft', step: number): boolean {
  if (step === 0) return false
  const before = element[side]
  element[side] = before + step
  return element[side] !== before
}

/** The click that follows the release of a drag isn't one. */
export function swallowClick(): void {
  const swallow = (e: Event) => {
    e.stopPropagation()
    e.preventDefault()
  }
  addEventListener('click', swallow, { capture: true, once: true })
  setTimeout(() => removeEventListener('click', swallow, { capture: true }), 0)
}
