// What can be open over the page. One thing at a time: opening one closes the other, and the
// page under it can't be used until it closes. (A work item's sheet has an address of its own,
// `?item=WEB-12`, and shows when nothing else is open.)
import type { ImportJob } from './import.svelte'
import type { ApiTokenRecord } from './types/ApiTokenRecord'
import type { MadeApiToken } from './types/MadeApiToken'

/** Someone saved a work item's notes while this person's save was on its way. */
export interface NotesConflict {
  task: string
  /** What this person typed. */
  mine: string
  /** What is saved now, and its version. */
  theirs: string
  theirsVersion: number
}

/** Someone (`by`) saved a page while this person's save was on its way. Their page's editing waits
 * until they choose what to keep; closing the dialog keeps both texts. */
export interface PageConflict {
  doc: string
  mine: string
  theirs: string
  theirsVersion: number
  by: string | null
}

/** Text typed in a page that couldn't be saved, and why, for the person to copy. */
export interface PageUnsaved {
  doc: string
  mine: string
  why: string
}

export type Overlay =
  /** New work item, in `lane` or the project's first To Do lane. */
  | { kind: 'new-task'; project: string; lane: string | null }
  | ({ kind: 'notes-conflict' } & NotesConflict)
  | ({ kind: 'page-conflict' } & PageConflict)
  | ({ kind: 'page-unsaved' } & PageUnsaved)
  | { kind: 'new-project' }
  /** Deleting a label or module that work items use asks first. */
  | { kind: 'delete'; what: 'label' | 'module'; id: string }
  /** Cmd-K. */
  | { kind: 'palette' }
  /** Inviting people: a link with a role, projects and a number of uses. */
  | { kind: 'invite' }
  /** A link just made, shown this once: the server keeps only its hash. An invite link, or a
   * password reset link for `name`. */
  | { kind: 'invite-made'; link: string }
  | { kind: 'reset-made'; name: string; link: string }
  /** Chat's dialogs: a new channel; a new direct message (choosing whom); a private channel's
   * members; a channel's name and topic. */
  | { kind: 'new-channel' }
  | { kind: 'new-dm' }
  | { kind: 'channel-members'; channel: string }
  | { kind: 'edit-channel'; channel: string }
  /** A page's versions, newest first, to restore one; where a page goes. */
  | { kind: 'page-history'; doc: string }
  | { kind: 'move-page'; doc: string }
  /** A project's settings, for its managers: its name, key, notes and icon; its icon alone, in the
   * picker under its icon in its header; its theme, in the editor beside the sidebar. */
  | { kind: 'project-settings'; project: string }
  | { kind: 'change-icon'; project: string }
  | { kind: 'theme'; project: string }
  /** Every project the person can see: the workspace's order by dragging, and for their managers
   * Archive or Restore and Delete. `back` names the project whose Delete question it came back
   * from. */
  | { kind: 'manage-projects'; back?: string }
  /** Deleting a project asks first; from Manage Projects, closing goes back there. */
  | { kind: 'delete-project'; project: string; fromManage: boolean }
  /** An export file picked to import: Merge or Replace All, then what came in. */
  | { kind: 'import'; job: ImportJob }
  /** API tokens, Account's: a new one (its name, what it may do, when it expires); the new token,
   * shown this once (the server keeps only its hash), with how to sign `ob` in; revoking one,
   * asked first. */
  | { kind: 'new-token' }
  | { kind: 'token-made'; made: MadeApiToken }
  | { kind: 'revoke-token'; token: ApiTokenRecord }
  /** Signing out while the last changes are on their way: "Saving…", then, if they can't arrive,
   * whether to sign out anyway (the shell keeps where that stands, `leaving.ts`). */
  | { kind: 'leaving' }
