// A work item's "Mentioned in" messages, read from the server (M4's task mentions): asked for when
// its sheet opens, and again whenever messages changed anywhere since the last ask (a message
// posted, edited or deleted, or the workspace loaded again), one request at a time, so the list
// follows what is said without a request for every message.
import type { MessageRecord } from './types/MessageRecord'

export class MentionedIn {
  /** The messages that mention the item, newest first, once read. */
  messages: readonly MessageRecord[] | null = null
  #read: () => Promise<readonly MessageRecord[]>
  #events: () => number
  #shown: (messages: readonly MessageRecord[]) => void
  #asking = false
  #askedAt: number | null = null
  #stopped = false

  /** `read` asks the server; `events` counts the message events so far; `shown` gets each list. */
  constructor(
    read: () => Promise<readonly MessageRecord[]>,
    events: () => number,
    shown: (messages: readonly MessageRecord[]) => void,
  ) {
    this.#read = read
    this.#events = events
    this.#shown = shown
  }

  /** Asks, unless the last ask saw the same messages; while an answer is on its way, it asks again
   * after it if messages changed meanwhile. */
  follow(): void {
    if (this.#stopped || this.#asking || this.#askedAt === this.#events()) return
    this.#askedAt = this.#events()
    this.#asking = true
    // Out of reach or offline, the last list stays (none: an empty one); the next change asks again.
    this.#read().then(
      (list) => this.#answered(list),
      () => this.#answered(this.messages ?? []),
    )
  }

  /** The sheet closed: answers on their way are dropped, and nothing more is asked. */
  stop(): void {
    this.#stopped = true
  }

  #answered(list: readonly MessageRecord[]): void {
    this.#asking = false
    if (this.#stopped) return
    this.messages = list
    this.#shown(list)
    this.follow()
  }
}
