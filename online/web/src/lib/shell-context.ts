// What the signed-in page offers the screens inside it.
import { createContext } from 'svelte'
import type { Overlay } from './overlay'
import type { Call } from './state/calls'
import type { ShownMessage, Thread } from './state/chat'
import type { LiveText } from './state/docs'
import type { Op } from './state/ops'
import type { DocLease } from './types/DocLease'

export interface ShellContext {
  /** Shows the change at once and sends it. False when it can't be made; the person is told why. */
  change(op: Op): boolean
  /** Opens something over the page, in place of what was open. When it closes, the keyboard goes
   * back to what had it, or to `fallback` if that is gone (a row it deleted). */
  open(overlay: Overlay, fallback?: HTMLElement | null): void
  /** Asks the server for something that isn't a change shown at once (a link, the audit log), after
   * the changes made before it. Fails with the server's reason (an `ApiError`); once the page signs
   * out or leaves the workspace, it never answers. */
  call<T>(call: Call): Promise<T>
  /** Chat beside the snapshot. What its readers return follows the live session: a screen that
   * reads them shows their changes. */
  chat: ChatContext
  /** Pages beside the snapshot: who is editing which, and what they type. */
  pages: PagesContext
}

export interface ChatContext {
  /** Keeps a channel's messages coming while it is open: its newest page is asked for now, and
   * again after the workspace is loaded again. Returns what stops it. */
  follow(channel: string): () => void
  /** Asks for the page before the first message here. */
  loadOlder(channel: string): void
  /** A channel's messages as shown, with this person's on their way; null until the first page. */
  messages(channel: string): readonly ShownMessage[] | null
  /** How a channel's pages are coming, if any was asked for. */
  thread(channel: string): Readonly<Thread> | undefined
  /** Whether someone is online now (not known while offline). */
  online(user: string): boolean
  /** The people typing in a channel now, not this person. */
  typing(channel: string): readonly string[]
  /** This person is typing in a channel: others are told, at most every few seconds. */
  typed(channel: string): void
  /** Counts message events in any channel, and reloads: what is read from the server about messages
   * (a work item's "Mentioned in") is read again when it moves. */
  messageEvents(): number
}

export interface PagesContext {
  /** Who is editing a page now, and until when; null while nobody is. It changes with what the
   * live session hears (no new snapshot shows), so it is read here, never from the snapshot. */
  lease(doc: string): DocLease | null
  /** The text someone else is typing in a page now, while they are editing it. */
  liveText(doc: string): LiveText | undefined
}

export const [shellContext, setShellContext] = createContext<ShellContext>()
