// Every action of the signed-in page, once: its name, its menu, its shortcuts, whether Cmd-K offers
// it, where it makes sense, and what it does. The workspace menu, the work item's menu, the
// shortcuts and Cmd-K are all made from this table, so an action can't have one without the
// others (the Mac app's `actions.rs`, with M2's to M4's actions). Closing isn't an action here:
// whatever is open over the page closes with Esc and its × button.
import type { Overlay } from './overlay'
import { isStaff } from './people'
import { workspacePath } from './route'
import { Level } from './state/access'
import { canEditChannel, canMakeChannels, channelById } from './state/chat'
import { standInPinId, type Op } from './state/ops'
import { level, myRole, pinOf, taskRef } from './state/query'
import type { ChannelRecord } from './types/ChannelRecord'
import type { ProjectRecord } from './types/ProjectRecord'
import type { Snapshot } from './types/Snapshot'
import type { TaskRecord } from './types/TaskRecord'
import { findProject, pathOf, staffOnly, type Place, type Tab, type View } from './view'

/** The Mac app's menus. */
export type MenuName = 'File' | 'Go' | 'View' | 'Work Item' | 'Channel' | 'Account'

/** The workspace menu, on the workspace's name in the sidebar, has these. */
export const PAGE_MENUS: readonly MenuName[] = ['File', 'Go', 'View', 'Channel', 'Account']
/** The open work item's menu, in its sheet, has these: the page under the sheet can't be used
 * while it is open, the workspace menu with it. */
export const ITEM_MENUS: readonly MenuName[] = ['Work Item']

export type ActionId =
  | 'new-task'
  | 'new-project'
  | 'new-channel'
  | 'new-dm'
  | 'invite'
  | 'search'
  | 'home'
  | 'assigned'
  | 'pinned'
  | 'members'
  | 'invites'
  | 'audit'
  | 'board'
  | 'docs'
  | 'archive'
  | 'labels'
  | 'access'
  | 'pin'
  | 'archive-task'
  | 'channel-members'
  | 'edit-channel'
  | 'account'
  | 'sign-out'

/** Where the page is, and who is looking. */
export interface ActionContext {
  snap: Snapshot
  slug: string
  view: View
  /** The work item open over the page, if one is. */
  task: TaskRecord | undefined
  /** Changes can be made: the page is live. */
  live: boolean
}

/** What actions act through: the signed-in page. */
export interface ActionHost {
  go(address: string): void
  open(overlay: Overlay): void
  change(op: Op): boolean
  /** Opens Cmd-K. */
  search(): void
  signOut(): void
}

export interface Action {
  id: ActionId
  /** Its name, the Mac app's: in menus and Cmd-K unless they say more. */
  name: string
  menu: MenuName
  /** Its shortcuts, in `keys.ts`'s notation; menus show the first. */
  keys: readonly string[]
  /** Cmd-K offers it. Search is Cmd-K itself. */
  palette: boolean
  /** It changes something, so it waits while the page is offline. */
  changes: boolean
  /** Whether it makes sense where the page is, for this person. */
  available(c: ActionContext): boolean
  /** What its menu item says where that tells more: Pin or Unpin, Archive or Restore. */
  menuLabel?(c: ActionContext): string
  /** What Cmd-K says, where the page behind it can't be seen: the project, the work item. */
  paletteLabel?(c: ActionContext): string
  run(c: ActionContext, host: ActionHost): void
}

/** The project on screen. */
function shown(c: ActionContext): ProjectRecord | undefined {
  return c.view.kind === 'project' ? findProject(c.snap, c.view.key) : undefined
}

/** The channel on screen. */
function inChannel(c: ActionContext): ChannelRecord | undefined {
  return c.view.kind === 'channel' ? channelById(c.snap, c.view.id) : undefined
}

function address(c: ActionContext, place: Place): string {
  return workspacePath(c.slug, ...pathOf(place))
}

/** The workspace's screens, which aren't a project's, a channel or a page. */
type Screen = Exclude<Place['kind'], 'project' | 'channel' | 'doc'>

/** A screen of the workspace. The owner's and admins' are theirs only, as the screens are. */
function goTo(id: ActionId, name: string, keys: string, kind: Screen, menu: MenuName = 'Go'): Action {
  return {
    id,
    name,
    menu,
    keys: [keys],
    palette: true,
    changes: false,
    available: (c) => !staffOnly({ kind }) || isStaff(c.snap),
    run: (c, host) => host.go(address(c, { kind })),
  }
}

/** One of the project's tabs, by its number among them (M2's order). */
function tab(id: ActionId, name: string, keys: string, to: Tab): Action {
  return {
    id,
    name,
    menu: 'View',
    keys: [keys],
    palette: true,
    changes: false,
    available: (c) => shown(c) !== undefined,
    run: (c, host) => host.go(address(c, { kind: 'project', key: shown(c)!.key, tab: to })),
  }
}

function pinned(c: ActionContext) {
  return c.task === undefined ? undefined : pinOf(c.snap, c.task.id)
}

export const ACTIONS: readonly Action[] = [
  {
    id: 'new-task',
    name: 'New Work Item…',
    menu: 'File',
    keys: ['c'],
    palette: true,
    changes: true,
    available: (c) => {
      const p = shown(c)
      return p !== undefined && level(c.snap, p.id) >= Level.Edit
    },
    paletteLabel: (c) => `New Work Item in ${shown(c)?.name ?? 'the project'}…`,
    run: (c, host) => host.open({ kind: 'new-task', project: shown(c)!.id, lane: null }),
  },
  {
    id: 'new-project',
    name: 'New Project…',
    menu: 'File',
    keys: ['shift+c'],
    palette: true,
    changes: true,
    available: (c) => {
      const role = myRole(c.snap)
      return role !== undefined && role !== 'guest'
    },
    run: (_, host) => host.open({ kind: 'new-project' }),
  },
  {
    id: 'new-channel',
    name: 'New Channel…',
    menu: 'File',
    keys: ['n c'],
    palette: true,
    changes: true,
    available: (c) => canMakeChannels(c.snap),
    run: (_, host) => host.open({ kind: 'new-channel' }),
  },
  {
    id: 'new-dm',
    name: 'New Direct Message…',
    menu: 'File',
    keys: ['n m'],
    palette: true,
    // The dialog opens offline too: a direct message there already opens; only starting one waits.
    changes: false,
    available: () => true,
    run: (_, host) => host.open({ kind: 'new-dm' }),
  },
  {
    id: 'invite',
    name: 'Invite People…',
    menu: 'File',
    keys: ['shift+i'],
    palette: true,
    // The dialog opens offline too, as from Members and Invites; only making the link waits.
    changes: false,
    available: (c) => isStaff(c.snap),
    run: (_, host) => host.open({ kind: 'invite' }),
  },
  {
    id: 'search',
    name: 'Search…',
    menu: 'File',
    keys: ['mod+k', '/'],
    palette: false,
    changes: false,
    available: () => true,
    run: (_, host) => host.search(),
  },
  goTo('home', 'Go to Home', 'g h', 'home'),
  goTo('assigned', 'Show Work Assigned to Me', 'g a', 'assigned'),
  goTo('pinned', 'Show Pinned', 'g p', 'pinned'),
  goTo('members', 'Members', 'g m', 'members'),
  goTo('invites', 'Invites', 'g i', 'invites'),
  goTo('audit', 'Audit Log', 'g l', 'audit'),
  tab('board', 'Board', '1', 'board'),
  tab('docs', 'Docs', '2', 'docs'),
  tab('archive', 'Archive', '3', 'archive'),
  tab('labels', 'Labels and Modules', '4', 'labels'),
  tab('access', 'Members & Access', '5', 'access'),
  {
    id: 'pin',
    name: 'Pin or Unpin Work Item',
    menu: 'Work Item',
    keys: ['p'],
    palette: true,
    changes: true,
    // Archived work items aren't pinned (their sheet has no Pin), and a pin the server hasn't made
    // yet has no id there to take away.
    available: (c) =>
      c.task !== undefined && c.task.archived_at === null && pinned(c)?.id !== standInPinId(c.task.id),
    menuLabel: (c) => (c.task === undefined ? 'Pin or Unpin Work Item' : pinned(c) === undefined ? 'Pin' : 'Unpin'),
    paletteLabel: (c) =>
      c.task === undefined
        ? 'Pin or Unpin Work Item'
        : `${pinned(c) === undefined ? 'Pin' : 'Unpin'} ${taskRef(c.snap, c.task)}`,
    run: (c, host) => {
      const t = c.task!
      const pin = pinned(c)
      host.change(
        pin === undefined
          ? { type: 'Pin', project_id: t.project_id, kind: 'task', item_id: t.id }
          : { type: 'Unpin', pin_id: pin.id },
      )
    },
  },
  {
    id: 'archive-task',
    name: 'Archive or Restore Work Item',
    menu: 'Work Item',
    keys: ['e'],
    palette: true,
    changes: true,
    available: (c) => c.task !== undefined && level(c.snap, c.task.project_id) >= Level.Edit,
    menuLabel: (c) =>
      c.task === undefined ? 'Archive or Restore Work Item' : c.task.archived_at === null ? 'Archive' : 'Restore',
    paletteLabel: (c) =>
      c.task === undefined
        ? 'Archive or Restore Work Item'
        : `${c.task.archived_at === null ? 'Archive' : 'Restore'} ${taskRef(c.snap, c.task)}`,
    run: (c, host) => {
      const t = c.task!
      host.change({ type: t.archived_at === null ? 'ArchiveTask' : 'RestoreTask', id: t.id })
    },
  },
  {
    id: 'channel-members',
    name: 'Channel Members…',
    menu: 'Channel',
    keys: ['shift+u'],
    palette: true,
    // The list opens offline too; adding people and taking them out wait.
    changes: false,
    // Only a private channel has a list: the others follow roles and project access.
    available: (c) => inChannel(c)?.kind === 'private',
    paletteLabel: (c) => `Members of #${inChannel(c)?.name ?? ''}…`,
    run: (c, host) => host.open({ kind: 'channel-members', channel: inChannel(c)!.id }),
  },
  {
    id: 'edit-channel',
    name: 'Edit Channel…',
    menu: 'Channel',
    keys: ['shift+r'],
    palette: true,
    changes: true,
    available: (c) => {
      const channel = inChannel(c)
      return channel !== undefined && canEditChannel(c.snap, channel.id)
    },
    paletteLabel: (c) => `Edit #${inChannel(c)?.name ?? ''}…`,
    run: (c, host) => host.open({ kind: 'edit-channel', channel: inChannel(c)!.id }),
  },
  goTo('account', 'Account…', 'g u', 'account', 'Account'),
  {
    id: 'sign-out',
    name: 'Sign Out',
    menu: 'Account',
    keys: ['alt+shift+q'],
    palette: true,
    changes: false,
    available: () => true,
    run: (_, host) => host.signOut(),
  },
]

export function action(id: ActionId): Action {
  const found = ACTIONS.find((a) => a.id === id)
  if (found === undefined) throw new Error(`No action ${id}`)
  return found
}

/** Whether an action can run: `offline` when it would change something and the page is offline. */
export type Readiness = 'ready' | 'offline' | 'unavailable'

export function readiness(a: Action, c: ActionContext): Readiness {
  if (!a.available(c)) return 'unavailable'
  return a.changes && !c.live ? 'offline' : 'ready'
}

export interface MenuEntry {
  action: Action
  text: string
  state: Readiness
}

export interface MenuGroup {
  menu: MenuName
  items: MenuEntry[]
}

/** These menus' items, as the page is. Unavailable ones stay in the menu, off, as a Mac's do. */
export function menu(c: ActionContext, menus: readonly MenuName[]): MenuGroup[] {
  return menus.map((m) => ({
    menu: m,
    items: ACTIONS.filter((a) => a.menu === m).map((a) => ({
      action: a,
      text: a.menuLabel?.(c) ?? a.name,
      state: readiness(a, c),
    })),
  }))
}
