// Toasts: short notes at the bottom corner, such as why a change was refused. Each stays five
// seconds (M2's TOAST_FOR) or until clicked; at most four show, newest last.

export const TOAST_MS = 5000
export const MAX_TOASTS = 4

export interface Toast {
  id: number
  text: string
}

export class Toasts {
  #list: readonly Toast[] = []
  #next = 0
  #listeners = new Set<() => void>()

  /** The toasts showing, oldest first. A new list after each change. */
  get list(): readonly Toast[] {
    return this.#list
  }

  show(text: string): number {
    const id = ++this.#next
    this.#set([...this.#list, { id, text }].slice(-MAX_TOASTS))
    setTimeout(() => this.dismiss(id), TOAST_MS)
    return id
  }

  dismiss(id: number): void {
    if (this.#list.some((t) => t.id === id)) this.#set(this.#list.filter((t) => t.id !== id))
  }

  /** Calls `listener` after every change; returns what stops it. */
  listen(listener: () => void): () => void {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  #set(list: readonly Toast[]): void {
    this.#list = list
    for (const listener of this.#listeners) listener()
  }
}

/** The page's toasts. */
export const toasts = new Toasts()
