// Every action of the signed-in page, once: its name, its menu, its shortcuts, whether Cmd-K offers
// it, where it makes sense, and what it does. The workspace menu, the work item's menu, the
// shortcuts and Cmd-K are all made from this table, so an action can't have one without the
// others (the Mac app's `actions.rs`, with M2's to M7's actions). Closing isn't an action here:
// whatever is open over the page closes with Esc and its × button.
import { canReorder } from './manage-projects'
import type { Overlay } from './overlay'
import { isStaff } from './people'
import { workspacePath } from './route'
import type { Layout } from './settings'
import { Level } from './state/access'
import { canEditChannel, canMakeChannels, channelById } from './state/chat'
import { canCreate, level as pageLevel, levelUnarchived, visibleDoc } from './state/docs'
import { standInPinId, type Op } from './state/ops'
import { canImport, level, myRole, pinOf, taskRef } from './state/query'
import type { ChannelRecord } from './types/ChannelRecord'
import type { DocRecord } from './types/DocRecord'
import type { ProjectRecord } from './types/ProjectRecord'
import type { Snapshot } from './types/Snapshot'
import type { TaskRecord } from './types/TaskRecord'
import { findProject, pathOf, staffOnly, type Place, type Tab, type View } from './view'

/** The Mac app's menus. */
export type MenuName = 'File' | 'Go' | 'View' | 'Project' | 'Work Item' | 'Channel' | 'Page' | 'Account'

/** The workspace menu, on the workspace's name in the sidebar, has these. */
export const PAGE_MENUS: readonly MenuName[] = ['File', 'Go', 'View', 'Project', 'Channel', 'Page', 'Account']
/** The open work item's menu, in its sheet, has these: the page under the sheet can't be used
 * while it is open, the workspace menu with it. */
export const ITEM_MENUS: readonly MenuName[] = ['Work Item']

export type ActionId =
  | 'new-task'
  | 'new-project'
  | 'new-page'
  | 'new-channel'
  | 'new-dm'
  | 'invite'
  | 'import'
  | 'search'
  | 'home'
  | 'assigned'
  | 'pinned'
  | 'members'
  | 'invites'
  | 'audit'
  | 'board'
  | 'overview'
  | 'docs'
  | 'archive'
  | 'labels'
  | 'access'
  | 'layout'
  | 'project-settings'
  | 'change-icon'
  | 'edit-theme'
  | 'manage-projects'
  | 'archive-project'
  | 'delete-project'
  | 'pin'
  | 'archive-task'
  | 'channel-members'
  | 'edit-channel'
  | 'edit-page'
  | 'page-history'
  | 'move-page'
  | 'archive-page'
  | 'settings'
  | 'account'
  | 'new-api-token'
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
  /** Who is editing the page on screen now (its lease, from the live session), if anyone. */
  pageHolder: string | null
  /** This person picked View on the page on screen: they read it rather than edit it. */
  reading: boolean
  /** How boards show in this browser (Settings, the Display menu). */
  layout: Layout
}

/** What actions act through: the signed-in page. */
export interface ActionHost {
  go(address: string): void
  open(overlay: Overlay): void
  /** Goes to the address, then opens what goes over it there. */
  openAt(address: string, overlay: Overlay): void
  change(op: Op): boolean
  /** Opens Cmd-K. */
  search(): void
  signOut(): void
  /** Makes an "Untitled" page last in a project's pages (`project`) or the workspace's (null), and
   * opens it to edit, its title chosen to type over. */
  newPage(project: string | null): void
  /** Shows the page on screen to read (true: what was typed in it is saved, and it is let go for
   * others) or to edit. */
  readPage(reading: boolean): void
  /** What was typed in a page is saved, then the page is let go. */
  stopEditing(doc: string): void
  /** Boards show so in this browser from now on. */
  setLayout(layout: Layout): void
  /** Asks for an export file to import (the browser's Open dialog), then what to do with it. */
  importFile(): void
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

/** The page on screen, if this person can see it. */
function onPage(c: ActionContext): DocRecord | undefined {
  return c.view.kind === 'doc' ? visibleDoc(c.snap, c.view.id) : undefined
}

/** The project on screen: one of its tabs, or one of its pages (the Mac app's). */
function shown(c: ActionContext): ProjectRecord | undefined {
  if (c.view.kind === 'project') return findProject(c.snap, c.view.key)
  const project = onPage(c)?.project_id ?? null
  return project !== null && Object.hasOwn(c.snap.projects, project) ? c.snap.projects[project] : undefined
}

/** Whether the page on screen can be edited here now: this person edits it, and nobody else holds
 * it. */
function pageEditable(c: ActionContext): DocRecord | undefined {
  const page = onPage(c)
  if (page === undefined || pageLevel(c.snap, page) < Level.Edit) return undefined
  return c.pageHolder === null || c.pageHolder === c.snap.me ? page : undefined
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

/** The project on screen, if this person manages it: they change its settings, icon and theme. */
function managed(c: ActionContext): ProjectRecord | undefined {
  const p = shown(c)
  return p !== undefined && level(c.snap, p.id) >= Level.Manage ? p : undefined
}

/** One of the Project menu's settings, for the project on screen's managers (M6's). Cmd-K names the
 * project, as the Mac app's does: "Project Settings for Website…". */
function projectLook(id: ActionId, name: string, keys: string, named: string, run: Action['run']): Action {
  return {
    id,
    name,
    menu: 'Project',
    keys: [keys],
    palette: true,
    changes: true,
    available: (c) => managed(c) !== undefined,
    paletteLabel: (c) => `${named} ${shown(c)?.name ?? 'the project'}…`,
    run,
  }
}

/** Edit or View, as it would act: View while the person edits the page, Edit while they read it. */
function editOrView(c: ActionContext): string {
  if (pageEditable(c) === undefined) return 'Edit or View Page'
  return c.reading ? 'Edit Page' : 'View Page'
}

/** Kanban or List, as it would act on the board. */
function otherLayout(c: ActionContext): string {
  return c.layout === 'kanban' ? 'Show as List' : 'Show as Kanban'
}

/** Archive or Restore, as it would act on the project on screen. */
function archiveOrRestoreProject(c: ActionContext): string {
  const p = managed(c)
  if (p === undefined) return 'Archive or Restore Project'
  return p.archived_at === null ? 'Archive Project' : 'Restore Project'
}

/** Archive or Restore, as it would act on the page on screen. */
function archiveOrRestore(c: ActionContext): string {
  const page = onPage(c)
  if (page === undefined) return 'Archive or Restore Page'
  return page.archived_at === null ? 'Archive Page' : 'Restore Page'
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
    id: 'new-page',
    name: 'New Page',
    menu: 'File',
    keys: ['n p'],
    palette: true,
    changes: true,
    // In the project on screen, else in the workspace.
    available: (c) => canCreate(c.snap, shown(c)?.id ?? null, null),
    paletteLabel: (c) => {
      const project = shown(c)
      return project === undefined ? 'New Workspace Page' : `New Page in ${project.name}`
    },
    run: (c, host) => host.newPage(shown(c)?.id ?? null),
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
    id: 'import',
    name: 'Import…',
    menu: 'File',
    keys: ['alt+shift+o'],
    palette: true,
    changes: true,
    // It reaches the whole workspace: the owner's and admins' (M6's).
    available: (c) => canImport(c.snap),
    run: (_, host) => host.importFile(),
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
  // M6's tabs, in their order on screen (Overview came in M6, so Docs moved from 2 to 3).
  tab('board', 'Board', '1', 'board'),
  tab('overview', 'Overview', '2', 'overview'),
  tab('docs', 'Docs', '3', 'docs'),
  tab('archive', 'Archive', '4', 'archive'),
  tab('labels', 'Labels and Modules', '5', 'labels'),
  tab('access', 'Members & Access', '6', 'access'),
  {
    id: 'layout',
    name: 'Kanban or List',
    menu: 'View',
    keys: ['shift+l'],
    palette: true,
    // A setting of this browser's, so it waits for nothing.
    changes: false,
    // Where a board is on screen, which shows the other way at once (Settings keeps it for every
    // board).
    available: (c) => c.view.kind === 'project' && c.view.tab === 'board' && shown(c) !== undefined,
    menuLabel: otherLayout,
    paletteLabel: otherLayout,
    run: (c, host) => host.setLayout(c.layout === 'kanban' ? 'list' : 'kanban'),
  },
  projectLook('project-settings', 'Project Settings…', 'shift+s', 'Project Settings for', (c, host) =>
    host.open({ kind: 'project-settings', project: managed(c)!.id }),
  ),
  // The picker opens under the project's icon in its header: from one of its pages, on its board
  // (as the Mac app brings the project forward).
  projectLook('change-icon', 'Change Icon…', 'shift+o', 'Change Icon of', (c, host) => {
    const p = managed(c)!
    const overlay: Overlay = { kind: 'change-icon', project: p.id }
    if (c.view.kind === 'project') host.open(overlay)
    else host.openAt(address(c, { kind: 'project', key: p.key, tab: 'board' }), overlay)
  }),
  // Beside the sidebar, over the project's tab or page, which shows the theme as it changes.
  projectLook('edit-theme', 'Edit Theme…', 'shift+t', 'Edit Theme of', (c, host) =>
    host.open({ kind: 'theme', project: managed(c)!.id }),
  ),
  {
    id: 'manage-projects',
    name: 'Manage Projects…',
    menu: 'Project',
    keys: ['shift+p'],
    palette: true,
    // The list opens offline too; moving, archiving and deleting wait.
    changes: false,
    // Everyone's but guests', from anywhere: the order is the workspace's, which guests don't share.
    available: (c) => canReorder(c.snap),
    run: (_, host) => host.open({ kind: 'manage-projects' }),
  },
  {
    id: 'archive-project',
    name: 'Archive or Restore Project',
    menu: 'Project',
    keys: ['alt+shift+a'],
    palette: true,
    changes: true,
    // Its managers keep their level on an archived project, to restore it.
    available: (c) => managed(c) !== undefined,
    menuLabel: archiveOrRestoreProject,
    paletteLabel: (c) => {
      const p = managed(c)
      return p === undefined ? 'Archive or Restore Project' : `${p.archived_at === null ? 'Archive' : 'Restore'} ${p.name}`
    },
    run: (c, host) => {
      const p = managed(c)!
      host.change({ type: p.archived_at === null ? 'ArchiveProject' : 'UnarchiveProject', id: p.id })
    },
  },
  {
    id: 'delete-project',
    name: 'Delete Project…',
    menu: 'Project',
    keys: ['alt+shift+d'],
    palette: true,
    changes: true,
    available: (c) => managed(c) !== undefined,
    paletteLabel: (c) => `Delete ${shown(c)?.name ?? 'the project'}…`,
    // Asked first.
    run: (c, host) => host.open({ kind: 'delete-project', project: managed(c)!.id, fromManage: false }),
  },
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
  {
    id: 'edit-page',
    name: 'Edit or View Page',
    menu: 'Page',
    keys: ['shift+e'],
    palette: true,
    // As the page's Edit and View: offline, its editor stays, and what was typed waits there.
    changes: false,
    // Not while someone else edits the page: the person can edit it when they stop.
    available: (c) => pageEditable(c) !== undefined,
    menuLabel: editOrView,
    paletteLabel: editOrView,
    run: (c, host) => host.readPage(!c.reading),
  },
  {
    id: 'page-history',
    name: 'Page History…',
    menu: 'Page',
    keys: ['shift+h'],
    palette: true,
    changes: false,
    available: (c) => onPage(c) !== undefined,
    run: (c, host) => host.open({ kind: 'page-history', doc: onPage(c)!.id }),
  },
  {
    id: 'move-page',
    name: 'Move Page…',
    menu: 'Page',
    keys: ['shift+m'],
    palette: true,
    changes: true,
    available: (c) => {
      const page = onPage(c)
      return page !== undefined && pageLevel(c.snap, page) >= Level.Edit
    },
    run: (c, host) => host.open({ kind: 'move-page', doc: onPage(c)!.id }),
  },
  {
    id: 'archive-page',
    name: 'Archive or Restore Page',
    menu: 'Page',
    keys: ['shift+a'],
    palette: true,
    changes: true,
    // An archived page is restored by those who could edit it if it weren't (not while its project
    // is archived). A page isn't archived while someone else edits it: it would turn read-only
    // under their typing.
    available: (c) => {
      const page = onPage(c)
      if (page === undefined) return false
      return page.archived_at === null ? pageEditable(c) !== undefined : levelUnarchived(c.snap, page) >= Level.Edit
    },
    menuLabel: archiveOrRestore,
    paletteLabel: archiveOrRestore,
    run: (c, host) => {
      const page = onPage(c)!
      if (page.archived_at !== null) {
        host.change({ type: 'RestoreDoc', id: page.id })
        return
      }
      // What was typed in it is saved first: changes go out in order, so the save lands before the
      // page turns read-only.
      host.stopEditing(page.id)
      host.change({ type: 'ArchiveDoc', id: page.id })
    },
  },
  goTo('settings', 'Settings…', 'g s', 'settings', 'Account'),
  goTo('account', 'Account…', 'g u', 'account', 'Account'),
  {
    id: 'new-api-token',
    name: 'New API Token…',
    menu: 'Account',
    // N for the new things, as New Page, New Channel and New Direct Message.
    keys: ['n t'],
    palette: true,
    // Making it is all the dialog does: it waits while offline, as Account's button.
    changes: true,
    // Everyone's: a guest's agent works on what the guest can (M7's).
    available: () => true,
    // Over Account, which lists the person's tokens (the Mac app's, M7).
    run: (c, host) => {
      if (c.view.kind === 'account') host.open({ kind: 'new-token' })
      else host.openAt(address(c, { kind: 'account' }), { kind: 'new-token' })
    },
  },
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
