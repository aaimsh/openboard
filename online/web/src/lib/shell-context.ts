// What the signed-in page offers the screens inside it.
import { createContext } from 'svelte'
import type { Overlay } from './overlay'
import type { Call } from './state/calls'
import type { ShownMessage, Thread } from './state/chat'
import type { Editing, LiveText } from './state/docs'
import type { Op } from './state/ops'
import type { Tokens } from './token-list.svelte'
import type { CommentRecord } from './types/CommentRecord'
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
  /** Work items' comments beside the snapshot, while their sheets are open. */
  comments: CommentsContext
  /** The person's API tokens in this workspace, as Account lists them and its dialogs change them. */
  tokens: Tokens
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

export interface CommentsContext {
  /** Keeps a work item's comments current while its sheet is open; returns what stops it. */
  follow(task: string): () => void
  /** A work item's comments as shown (this person's on their way last); null until first read. */
  list(task: string): readonly CommentRecord[] | null
  /** Whether they were read since the workspace last loaded (else they are asked for again). */
  loaded(task: string): boolean
  /** Counts comment events anywhere, and reloads: "Mentioned in" lists are read again when it moves. */
  events(): number
  /** The server's list of a work item's comments. */
  read(task: string, list: readonly CommentRecord[]): void
  /** A comment as the server answered it. */
  answered(comment: CommentRecord): void
  /** A comment this person posts, shown at once until the server answers. */
  sending(comment: CommentRecord): void
  /** A comment on its way that never got there. */
  unsent(task: string, id: string): void
  /** Whether a comment shown is this person's, still on its way. */
  onTheWay(task: string, id: string): boolean
}

export interface PagesContext {
  /** Who is editing a page now, and until when; null while nobody is. It changes with what the
   * live session hears (no new snapshot shows), so it is read here, never from the snapshot. */
  lease(doc: string): DocLease | null
  /** The text someone else is typing in a page now, while they are editing it. */
  liveText(doc: string): LiveText | undefined
  /** This person's editing of a page here, while they edit it. It changes in place: what reads it
   * reads its parts again after each change. */
  editing(doc: string): Readonly<Editing> | undefined
  /** This person starts editing a page, from its text as shown: false when they can't (they only
   * read it, someone else is editing it, the connection is down). */
  start(doc: string): boolean
  /** This person typed in a page: the editor's whole text, as stored. */
  type(doc: string, text: string): void
  /** This person leaves a page, or views it: what they typed is saved, then the page let go. */
  stop(doc: string): void
  /** Whether this page was just made here, once: it opens with its title chosen, to type over. */
  made(doc: string): boolean
  /** Makes an "Untitled" page last in a project's pages (`project`) or the workspace's (null), and
   * opens it to edit. */
  newPage(project: string | null): void
}

export const [shellContext, setShellContext] = createContext<ShellContext>()
