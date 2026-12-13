<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { MediaQuery } from 'svelte/reactivity'
  import { ACTIONS, action, readiness, type ActionContext, type ActionHost, type ActionId } from '../lib/actions'
  import { api, ApiError } from '../lib/api'
  import { chatDialogStays, dmOpening, followDm, type OpeningDm } from '../lib/channel-forms'
  import { filters } from '../lib/filters.svelte'
  import { grain } from '../lib/grain.svelte'
  import { newId } from '../lib/id'
  import { IS_MAC, matches, parseShortcut, Shortcuts, writing } from '../lib/keys'
  import { Lazy } from '../lib/lazy.svelte'
  import {
    askAt,
    followLeaving,
    leaveAnyway,
    refusedWhileLeaving,
    startLeaving,
    type Leaving as LeavingState,
    type Saving,
  } from '../lib/leaving'
  import { pageTint, tintOf } from '../lib/look'
  import type { Me, WorkspaceRef } from '../lib/me'
  import type { Overlay, PageConflict as Crossed } from '../lib/overlay'
  import { canReorder, manageDialogStays } from '../lib/manage-projects'
  import { leaseEndedText, pageDialogStays } from '../lib/page'
  import { isStaff } from '../lib/people'
  import { prefs } from '../lib/prefs.svelte'
  import { projectDialogStays } from '../lib/project-settings'
  import { workspacePath } from '../lib/route'
  import { closeItem, go } from '../lib/router.svelte'
  import { Session } from '../lib/session'
  import type { PaletteItem } from '../lib/palette'
  import { keptByDialog } from '../lib/shell'
  import { isDark } from '../lib/settings'
  import { setShellContext, type ChatContext, type CommentsContext, type PagesContext } from '../lib/shell-context'
  import type { Call } from '../lib/state/calls'
  import { channelById, channelTitle } from '../lib/state/chat'
  import { canEdit, visibleDoc, type Settle } from '../lib/state/docs'
  import type { Op } from '../lib/state/ops'
  import { canImport, taskRef } from '../lib/state/query'
  import { REFUSALS, Store, type Conn } from '../lib/state/store'
  import { localDate } from '../lib/state/time'
  import { themePreview } from '../lib/theme-preview.svelte'
  import { toasts } from '../lib/toasts'
  import { Tokens } from '../lib/token-list.svelte'
  import type { Snapshot } from '../lib/types/Snapshot'
  import {
    findProject,
    findTask,
    FormerKeys,
    itemHref,
    itemOf,
    launchPlace,
    pathOf,
    rekeyed,
    staffOnly,
    viewOf,
  } from '../lib/view'
  import Banner from '../parts/Banner.svelte'
  import OverlayFrame from '../parts/Overlay.svelte'
  import Sidebar from '../parts/Sidebar.svelte'
  import ConfirmDelete from './overlays/ConfirmDelete.svelte'
  import Invite from './overlays/Invite.svelte'
  import Leaving from './overlays/Leaving.svelte'
  import LinkReady from './overlays/LinkReady.svelte'
  import NewProject from './overlays/NewProject.svelte'
  import NewTask from './overlays/NewTask.svelte'
  import NotesConflict from './overlays/NotesConflict.svelte'
  import PageConflict from './overlays/PageConflict.svelte'
  import PageUnsaved from './overlays/PageUnsaved.svelte'
  import Palette from './overlays/Palette.svelte'
  import TaskSheet from './overlays/TaskSheet.svelte'
  import Assigned from './shell/Assigned.svelte'
  import Audit from './shell/Audit.svelte'
  import Home from './shell/Home.svelte'
  import Invites from './shell/Invites.svelte'
  import Members from './shell/Members.svelte'
  import NotFound from './shell/NotFound.svelte'
  import Project from './shell/Project.svelte'

  interface Props {
    me: Me
    /** The workspace the address names. The app makes a new shell for another. */
    workspace: WorkspaceRef
    /** The rest of the address, after `/w/<workspace>`. */
    path: string[]
    /** The address's query: `?item=WEB-12` opens that work item over the screen. */
    search: string
    /** Signed out: `ended` when the server ended the session, not the person. */
    onSignedOut: (ended: boolean) => void
  }

  let { me, workspace, path, search, onSignedOut }: Props = $props()
  const store = new Store()
  // The store is plain TypeScript, and what it shows is a new snapshot after each change.
  let snap = $state.raw<Snapshot | null>(null)
  // What else it keeps (chat's messages, who is online) is read through `chat`, which follows this.
  let revision = $state(0)
  let conn = $state<Conn>('connecting')
  let retryAt = $state<number | null>(null)
  let session: Session | null = null
  // Signing out saves first (M7's, `leaving.ts`): where that stands while its dialog shows, and
  // whether the last changes have all reached the server. `signingOut` while the server is told
  // (it ends the live connection too, maybe before it answers: that is no news).
  let leaving = $state.raw<LeavingState | null>(null)
  let allSaved = $state(true)
  let signingOut = $state(false)
  // The shell is going (signed out, another workspace): what closes with it saves nothing.
  let ending = false
  // Home's greeting and what is overdue follow the clock.
  let now = $state(new Date())
  // A project's key can change while the page is open (Project Settings, here or in someone else's
  // page): what the address names by a key it had is still found, until the address says the key
  // it has now.
  const formerKeys = new FormerKeys()

  const view = $derived(viewOf(path))
  const project = $derived(
    snap !== null && view.kind === 'project'
      ? (findProject(snap, view.key) ?? formerKeys.project(snap, view.key))
      : undefined,
  )
  const channel = $derived(snap !== null && view.kind === 'channel' ? channelById(snap, view.id) : undefined)
  const page = $derived(snap !== null && view.kind === 'doc' ? visibleDoc(snap, view.id) : undefined)
  const today = $derived(localDate(now))
  const slug = $derived(workspace.slug)
  const live = $derived(conn === 'live')
  const item = $derived(itemOf(search))
  const task = $derived(
    snap !== null && item !== null ? (findTask(snap, item) ?? formerKeys.task(snap, item)) : undefined,
  )
  /** The address names a work item that isn't there, or that this person can't see. */
  const lost = $derived(snap !== null && item !== null && task === undefined)
  /** The owner's and admins' screens are Not found for everyone else (and stop showing for someone
   * who stops being one). */
  const hidden = $derived(snap !== null && staffOnly(view) && !isStaff(snap))
  const pageId = $derived(page?.id ?? null)
  // The project whose theme the page shows (Settings' "Project themes"): the one on screen, on its
  // tabs or one of its pages; while the theme editor is open, its draft.
  const tinting = $derived.by(() => {
    if (lost || hidden) return undefined
    if (project !== undefined) return project
    const id = page?.project_id ?? null
    return snap !== null && id !== null && Object.hasOwn(snap.projects, id) ? snap.projects[id] : undefined
  })
  const systemDark = new MediaQuery('(prefers-color-scheme: dark)')
  const appDark = $derived(isDark(prefs.now.appearance, systemDark.current))
  const tint = $derived(
    pageTint(
      tinting === undefined ? null : tintOf(tinting, themePreview.themeOf(tinting)),
      prefs.now.project_themes,
      appDark,
    ),
  )
  const washGrain = $derived(tint.wash !== null && tint.wash.grain > 0 ? grain.url(appDark) : null)
  /** The page on screen that the person picked View on: they read it until they pick Edit, or it
   * goes from the screen. */
  let readingPage = $state<string | null>(null)
  const reading = $derived(pageId !== null && readingPage === pageId)
  $effect(() => {
    void pageId
    untrack(() => (readingPage = null))
  })

  // One thing open over the page at a time. The keyboard goes back to where it was when it closes.
  // A work item's sheet shows when nothing else is open.
  let overlay = $state<Overlay | null>(null)
  /** Chat's dialogs, which come in a chunk of their own. */
  const CHAT_DIALOGS: readonly Overlay['kind'][] = ['new-channel', 'new-dm', 'channel-members', 'edit-channel']
  let opener: Element | null = null
  let fallback: HTMLElement | null = null
  const covered = $derived(overlay !== null || task !== undefined)
  // Dialogs that show the person their own words (a save that crossed someone else's, a page's text
  // that couldn't be saved) wait until nothing else is open.
  let waiting = $state<Overlay[]>([])
  // A work item just made shows where it went for a moment (the prototype's flash).
  let reveal = $state<string | null>(null)
  let revealing: ReturnType<typeof setTimeout> | undefined

  function open(next: Overlay, instead: HTMLElement | null = null) {
    if (overlay === null) {
      // Nothing may have the keyboard: what had it was turned off meanwhile, such as a button waiting
      // for the server's answer. `instead` gets it back then.
      opener = document.activeElement === document.body ? null : document.activeElement
      fallback = instead
    }
    overlay = next
  }

  /** Closes what is open over the page. The keyboard goes back to what had it, unless what closed
   * it puts it somewhere else (`restore` false). */
  function close(restore = true) {
    if (overlay === null) return
    overlay = null
    const back = [opener, fallback]
    opener = null
    fallback = null
    if (!restore) return
    // Without moving the page: what closing showed (a new work item at the bottom of a long list)
    // stays in sight.
    void tick().then(() =>
      back.find((e): e is HTMLElement => e instanceof HTMLElement && e.isConnected)?.focus({ preventScroll: true }),
    )
  }

  /** Closes what is open over the page; a project's Delete question asked from Manage Projects
   * goes back there. */
  function dismiss() {
    const now = overlay
    if (now?.kind === 'delete-project' && now.fromManage && snap !== null && canReorder(snap)) {
      open({ kind: 'manage-projects', back: now.project })
    } else close()
  }

  /** Shows the change at once and sends it, or tells the person why it can't be made. */
  function change(op: Op): boolean {
    if (ending) return false
    const refused = session === null ? 'not-loaded' : session.change(op)
    if (refused === null) return true
    toasts.show(REFUSALS[refused])
    return false
  }

  /** Asks the server something; nothing comes back once the shell is going. */
  function call<T>(request: Call): Promise<T> {
    if (ending || session === null) return new Promise<T>(() => {})
    return session.call<T>(request).catch((e: unknown) => (ending ? new Promise<T>(() => {}) : Promise.reject(e)))
  }

  /** A new project opens at its board. */
  function projectMade(key: string) {
    go(workspacePath(slug, ...pathOf({ kind: 'project', key, tab: 'board' })))
    close()
  }

  /** The server refused a new project: from its board, which shows nothing now, the person goes
   * back to where they made it. The toast says why. */
  function unmade(key: string) {
    const board = workspacePath(slug, ...pathOf({ kind: 'project', key, tab: 'board' }))
    if (location.pathname === board && (history.state as { from?: string } | null)?.from !== undefined) history.back()
  }

  /** Deletes a project once asked. Its tab or one of its pages on screen, or a work item of it open,
   * gives way to Home; asked from Manage Projects, the page goes back there. */
  function deleteProject(id: string, fromManage: boolean) {
    const here = tinting?.id === id || task?.project_id === id
    if (!change({ type: 'DeleteProject', id })) return
    const back: Overlay | null =
      fromManage && snap !== null && canReorder(snap) ? { kind: 'manage-projects', back: id } : null
    if (here) {
      go(workspacePath(slug))
      // Once Home shows, so that going there doesn't close it.
      if (back !== null) {
        void tick().then(() => {
          if (!ending) open(back)
        })
      }
    } else if (back !== null) open(back)
    else close()
  }

  // Import's file picker, the browser's own: Import… opens it, from a menu, its shortcut, Cmd-K or
  // Settings.
  let importInput: HTMLInputElement | null = null

  /** A file picked to import is read, and its dialog opens; or the person is told why not. */
  async function importPicked(input: HTMLInputElement) {
    const file = input.files?.[0]
    // The same file can be picked again.
    input.value = ''
    if (file === undefined) return
    // What reads it comes with Import's dialog.
    let reader: typeof import('./overlays/manage-dialogs')
    try {
      reader = await import('./overlays/manage-dialogs')
    } catch {
      if (!ending) toasts.show("Can't reach the server. Check the connection and try again.")
      return
    }
    if (ending) return
    const { ImportJob, readExport, sizeRefusal, unreadable } = reader
    const refusal = sizeRefusal(file.name, file.size)
    if (refusal !== null) {
      toasts.show(refusal)
      return
    }
    let text: string
    try {
      text = await file.text()
    } catch {
      if (!ending) toasts.show(unreadable(file.name))
      return
    }
    if (ending || snap === null) return
    if (!canImport(snap)) {
      toasts.show("Only the workspace's owner and admins can import.")
      return
    }
    const read = readExport(file.name, text)
    if ('refusal' in read) {
      toasts.show(read.refusal)
      return
    }
    const job = new ImportJob(file.name, read.file, (c) => call(c), (t) => toasts.show(t))
    open({ kind: 'import', job })
  }

  // --- Chat's dialogs ---

  // A direct message started here and not in the server's copy yet (one at a time, as in the Mac
  // app): the page follows it to where it ends up.
  let openingDm: OpeningDm | null = null

  function channelAddress(id: string): string {
    return workspacePath(slug, ...pathOf({ kind: 'channel', id }))
  }

  /** A channel made or chosen in a dialog opens, and the dialog closes. The keyboard goes to the
   * channel's composer, not back to what opened the dialog (as when a channel opens from the
   * sidebar). */
  function openChannel(id: string) {
    close(false)
    go(channelAddress(id))
  }

  /** Opens the direct message with `user`, starting it if there is none. */
  function openDm(user: string) {
    if (snap === null) return
    const opening = dmOpening(snap, user, newId())
    if (opening.op !== null) {
      // Refused here (offline), the dialog stays open; the toast says why.
      if (!change(opening.op)) return
      openingDm = { user, made: opening.channel }
    }
    openChannel(opening.channel)
  }

  /** The server didn't make a channel or direct message: from its page, which shows nothing now,
   * the person goes back to where they were, or Home. The toast says why. */
  function unmadeChannel(id: string) {
    if (location.pathname !== channelAddress(id)) return
    if ((history.state as { from?: string } | null)?.from !== undefined) history.back()
    else go(workspacePath(slug), { replace: true })
  }

  /** After a change: a direct message on its way that ended up elsewhere takes the page with it. */
  function followOpeningDm(shown: Snapshot) {
    if (openingDm === null) return
    const made = openingDm.made
    const now = followDm(openingDm, shown, store.replica)
    if (now.kind === 'wait') return
    openingDm = null
    if (now.kind === 'gone') unmadeChannel(made)
    else if (now.kind === 'moved' && location.pathname === channelAddress(made)) {
      go(channelAddress(now.channel), { replace: true })
    }
  }

  /** This person left a private channel: it is gone from what they see, and the page goes Home. */
  function leftChannel() {
    close(false)
    go(workspacePath(slug))
  }

  function made(id: string) {
    reveal = id
    clearTimeout(revealing)
    revealing = setTimeout(() => (reveal = null), 1700)
  }

  /** A choice was made in a notes conflict: the item's sheet opens, to see or merge the notes. */
  function picked(id: string) {
    close()
    const t = snap?.tasks[id]
    if (snap !== null && t !== undefined) go(itemHref(taskRef(snap, t)))
  }

  // Chat beside the snapshot, read from the store. Reading `revision` makes what reads these follow
  // the store's changes.
  const chat: ChatContext = {
    follow: (channel) => session?.follow(channel) ?? (() => {}),
    loadOlder: (channel) => session?.loadOlder(channel),
    messages: (channel) => {
      void revision
      return store.messages(channel)
    },
    thread: (channel) => {
      void revision
      return store.thread(channel)
    },
    online: (user) => {
      void revision
      return store.isOnline(user)
    },
    typing: (channel) => {
      void revision
      return store.typingIn(channel, Date.now())
    },
    typed: (channel) => session?.typing(channel),
    messageEvents: () => {
      void revision
      return store.messageEvents
    },
  }

  const comments: CommentsContext = {
    follow: (task) => store.followComments(task),
    list: (task) => {
      void revision
      return store.comments(task)
    },
    loaded: (task) => {
      void revision
      return store.commentsLoaded(task)
    },
    events: () => {
      void revision
      return store.commentEvents
    },
    read: (task, list) => store.readComments(task, list),
    answered: (c) => store.commentAnswered(c),
    sending: (c) => store.commentSending(c),
    unsent: (task, id) => store.commentUnsent(task, id),
    onTheWay: (task, id) => {
      void revision
      return store.commentOnTheWay(task, id)
    },
  }

  /** A page made here, which opens with its title chosen to type over. */
  let madePage: string | null = null

  function pageAddress(id: string): string {
    return workspacePath(slug, ...pathOf({ kind: 'doc', id }))
  }

  /** Makes an "Untitled" page last in a project's pages or the workspace's, and opens it to edit.
   * Cmd-K closes without giving the keyboard back: the page's title takes it. */
  function newPage(project: string | null) {
    const id = newId()
    const doc = { id, project_id: project, parent_id: null, title: 'Untitled', content: '' }
    if (!change({ type: 'CreateDoc', doc })) return
    madePage = id
    close(false)
    go(pageAddress(id))
  }

  /** The server didn't make a page: from its screen, which shows nothing now, the person goes back
   * to where they made it, or Home. The toast says why. */
  function unmadePage(id: string) {
    if (location.pathname !== pageAddress(id)) return
    if ((history.state as { from?: string } | null)?.from !== undefined) history.back()
    else go(workspacePath(slug), { replace: true })
  }

  /** The page on screen is read (what was typed in it is saved, and it is let go for others) or
   * edited. */
  function readPage(on: boolean) {
    if (page === undefined) return
    readingPage = on ? page.id : null
    if (on) pages.stop(page.id)
  }

  // Pages beside the snapshot, read from the store as chat is, at the time they are read.
  const pages: PagesContext = {
    lease: (doc) => {
      void revision
      return store.lease(doc, Date.now())
    },
    liveText: (doc) => {
      void revision
      return store.liveText(doc, Date.now())
    },
    editing: (doc) => {
      void revision
      return store.docEditing(doc)
    },
    start: (doc) => !ending && session !== null && session.startEditing(doc),
    type: (doc, text) => {
      if (!ending) session?.typeDoc(doc, text)
    },
    stop: (doc) => {
      if (!ending) session?.stopEditing(doc)
    },
    made: (doc) => {
      if (madePage !== doc) return false
      madePage = null
      return true
    },
    newPage,
  }

  /** Who is editing the page on screen now, for the page's actions. */
  const pageHolder = $derived(pageId === null ? null : (pages.lease(pageId)?.user_id ?? null))
  /** What the menus, the shortcuts and Cmd-K act on. */
  const context = $derived<ActionContext | null>(
    snap === null ? null : { snap, slug, view, task, live, pageHolder, reading, layout: prefs.now.layout },
  )

  /** The person chose what to keep of a page's save that crossed someone else's: their text, or both
   * (closing the dialog keeps both). */
  function settle(crossed: Crossed, how: Settle) {
    if (ending) return
    session?.settleConflict(crossed.doc, how, crossed.mine, crossed.theirs, crossed.theirsVersion)
  }

  /** A lease on the page in view ended: the person is told, if they can edit it now. */
  function leaseEnded(doc: string, mine: boolean) {
    const shown = store.shown
    if (view.kind !== 'doc' || view.id !== doc || shown === null) return
    const text = leaseEndedText(mine, canEdit(shown, doc))
    if (text !== null) toasts.show(text)
  }

  // The person's API tokens, as Account lists them (read each time it opens) and its dialogs change
  // them.
  const tokens = new Tokens(call)

  setShellContext({ change, open, call, chat, pages, comments, tokens })

  // A channel's page is its own chunk, with the Markdown renderer and the list that draws only the
  // messages in sight: most visits never open one.
  const channelScreen = new Lazy(() => import('./shell/Channel.svelte').then((m) => m.default))
  // So is a page's screen, with the renderer too.
  const pageScreen = new Lazy(() => import('./shell/Page.svelte').then((m) => m.default))
  // So is Settings, seldom opened, and Account, with its API tokens, and Pinned, with dragging its rows.
  const settingsScreen = new Lazy(() => import('./shell/Settings.svelte').then((m) => m.default))
  const accountScreen = new Lazy(() => import('./shell/Account.svelte').then((m) => m.default))
  const pinnedScreen = new Lazy(() => import('./shell/Pinned.svelte').then((m) => m.default))
  // So are chat's dialogs, and a page's.
  const chatDialogs = new Lazy(() => import('./overlays/chat-dialogs'))
  const pageDialogs = new Lazy(() => import('./overlays/page-dialogs'))
  // And a project's settings, and its theme editor.
  const projectDialogs = new Lazy(() => import('./overlays/project-dialogs'))
  const themeEditor = new Lazy(() => import('./overlays/ThemeEditor.svelte').then((m) => m.default))
  // And Manage Projects, a project's Delete question and Import.
  const manageDialogs = new Lazy(() => import('./overlays/manage-dialogs'))
  // And API tokens': New API Token, the new token shown once, and Revoke's question.
  const tokenDialogs = new Lazy(() => import('./overlays/token-dialogs'))

  // The table of actions (lib/actions.ts) gives the menus, the shortcuts and Cmd-K; this runs them.
  const host: ActionHost = {
    go: (address) => go(address),
    open: (next) => open(next),
    // Once the new address shows, so that going there doesn't close it.
    openAt: (address, next) => {
      go(address)
      void tick().then(() => {
        if (!ending) open(next)
      })
    },
    change,
    search: () => open({ kind: 'palette' }),
    signOut: () => void signOut(),
    newPage,
    readPage,
    stopEditing: (doc) => pages.stop(doc),
    setLayout: (layout) => prefs.set({ layout }),
    importFile: () => importInput?.click(),
  }

  /** Runs an action from a menu, a shortcut or Cmd-K, if it makes sense where the page is. One that
   * would change something while the page is offline says so instead. */
  function act(id: ActionId): boolean {
    if (context === null) return false
    const a = action(id)
    const state = readiness(a, context)
    if (state === 'unavailable') return false
    if (state === 'offline') toasts.show(REFUSALS.offline)
    else a.run(context, host)
    return true
  }

  /** Cmd-K's row chosen: a command runs, the rest open. Cmd-K closes unless what was chosen opened
   * something in its place. A channel, a person (their direct message) or a message opens as from
   * the sidebar, its composer taking the keyboard; a direct message that can't be started yet
   * leaves Cmd-K open, and the toast says why. */
  function choose(chosen: PaletteItem) {
    const place = (key: string, tab: 'board' | 'labels') =>
      workspacePath(slug, ...pathOf({ kind: 'project', key, tab }))
    if (chosen.kind === 'channel') return openChannel(chosen.channel.id)
    if (chosen.kind === 'person') return openDm(chosen.person.id)
    if (chosen.kind === 'message') return openChannel(chosen.message.channel_id)
    if (chosen.kind === 'command') act(chosen.action.id)
    else if (chosen.kind === 'page') go(pageAddress(chosen.page.id))
    else if (chosen.kind === 'project') go(place(chosen.project.key, 'board'))
    else if (chosen.kind === 'task') go(itemHref(chosen.ref))
    else go(place(chosen.project.key, 'labels'))
    if (overlay?.kind === 'palette') close()
  }

  const shortcuts = new Shortcuts(
    ACTIONS.flatMap((a) => a.keys.map((k) => [a.id, k] as const)),
    IS_MAC,
  )
  const [searchKey] = parseShortcut(action('search').keys[0]!)

  function keydown(e: KeyboardEvent) {
    if (snap === null || e.defaultPrevented || e.isComposing || e.repeat) return
    // Cmd-K opens search from anywhere, a field too, and closes it again. Over a dialog it does
    // nothing: what was typed there would be lost.
    if (matches(searchKey!, e, IS_MAC)) {
      e.preventDefault()
      if (overlay?.kind === 'palette') close()
      else if (overlay === null) open({ kind: 'palette' })
      return
    }
    // Single keys wait while the keyboard writes, while a menu has it, and while something other
    // than a work item is open over the page.
    const target = e.target
    if (overlay !== null || writing(target) || (target instanceof Element && target.closest('[role="menu"]'))) {
      shortcuts.reset()
      return
    }
    const id = shortcuts.feed(e, e.timeStamp)
    if (id !== null && id !== 'pending' && act(id)) e.preventDefault()
  }

  // Another address closes what was open over the screen, and so does its project going. A key that
  // changed doesn't: the screen is the same.
  const where = $derived(`${path.join('/')}${search}`)
  let rekeying = false
  $effect(() => {
    void where
    if (rekeying) rekeying = false
    else untrack(close)
  })
  $effect(() => {
    if (snap === null) return
    const moved = rekeyed(snap, view, item, formerKeys)
    if (moved === null) return
    const at = moved.view.kind === 'not-found' ? location.pathname : workspacePath(slug, ...pathOf(moved.view))
    rekeying = true
    untrack(() => go(`${at}${moved.item === null ? '' : itemHref(moved.item)}`, { replace: true }))
  })
  $effect(() => {
    if (overlay?.kind === 'new-task' && snap !== null && !(overlay.project in snap.projects)) untrack(close)
  })
  // A chat dialog goes with what it is about: the channel, or the right to make or edit one. A
  // page's goes with the page, or the right to move it; a project's with the project, or the right
  // to manage it; Manage Projects and Import with the right to use them.
  $effect(() => {
    if (overlay === null || snap === null) return
    if (
      !chatDialogStays(snap, overlay) ||
      !pageDialogStays(snap, overlay) ||
      !projectDialogStays(snap, overlay) ||
      !manageDialogStays(snap, overlay)
    ) {
      untrack(dismiss)
    }
  })
  // Nothing to delete any more: someone else did.
  $effect(() => {
    if (overlay?.kind !== 'delete' || snap === null) return
    const table = overlay.what === 'label' ? snap.labels : snap.modules
    if (!(overlay.id in table)) untrack(close)
  })
  $effect(() => {
    if (overlay !== null || waiting.length === 0) return
    const [next, ...rest] = waiting
    untrack(() => {
      waiting = rest
      open(next!)
    })
  })

  /** The dialogs open or waiting, the open one first. */
  function dialogs(): Overlay['kind'][] {
    return [...(overlay === null ? [] : [overlay.kind]), ...waiting.map((o) => o.kind)]
  }

  // A work item's sheet gives the keyboard back to what opened it, or else to the item's card or
  // row: the link the browser didn't focus when it was clicked, or that the page has drawn again.
  let sheetFrom: { element: Element | null; ref: string } | null = null
  $effect.pre(() => {
    const ref = snap !== null && task !== undefined ? taskRef(snap, task) : null
    untrack(() => {
      if (ref !== null) {
        if (sheetFrom === null) sheetFrom = { element: document.activeElement, ref }
        else sheetFrom.ref = ref
      } else if (sheetFrom !== null) {
        const from = sheetFrom
        sheetFrom = null
        void tick().then(() => {
          const back = from.element
          const usable = back instanceof HTMLElement && back.isConnected && back.closest('[inert]') === null
          ;(usable ? back : document.querySelector<HTMLElement>(`main a[href="${itemHref(from.ref)}"]`))?.focus()
        })
      }
    })
  })

  $effect(() => {
    const id = workspace.id
    // Only the workspace starts a session again: what the store says while it starts must not.
    return untrack(() => {
      const stopListening = store.listen(() => {
        if (store.shown !== null) formerKeys.see(store.shown)
        snap = store.shown
        revision = store.revision
        conn = store.conn
        retryAt = store.retryAt
        for (const notice of store.takeNotices()) {
          if (notice.type === 'refused') {
            // While signing out waits, the question says it instead.
            if (leaving !== null && !signingOut) leaving = refusedWhileLeaving(leaving, notice.message)
            else toasts.show(notice.message)
            if (notice.op.type === 'CreateProject') unmade(notice.op.project.key)
            else if (notice.op.type === 'CreateChannel') unmadeChannel(notice.op.channel.id)
            else if (notice.op.type === 'CreateDoc') unmadePage(notice.op.doc.id)
          } else if (notice.type === 'notes-conflict') {
            const { task, mine, theirs, theirsVersion } = notice
            waiting = [...waiting, { kind: 'notes-conflict', task, mine, theirs, theirsVersion }]
            stopLeaving()
          } else if (notice.type === 'doc-conflict') {
            const { doc, mine, theirs, theirsVersion, by } = notice
            waiting = [...waiting, { kind: 'page-conflict', doc, mine, theirs, theirsVersion, by }]
            stopLeaving()
          } else if (notice.type === 'doc-unsaved') {
            const { doc, mine, why } = notice
            waiting = [...waiting, { kind: 'page-unsaved', doc, mine, why }]
            stopLeaving()
          } else if (notice.type === 'lease-ended') {
            leaseEnded(notice.doc, notice.mine)
          } else if (notice.type === 'restored') {
            toasts.show('Restored as a new version. Nothing is lost: the current text stays in history.')
          }
        }
        if (store.shown !== null) followOpeningDm(store.shown)
        allSaved = store.allSaved
        if (store.conn === 'signed-out' && !signingOut) onSignedOut(true)
        else keepLeaving()
      })
      const started = new Session({ workspace: id, store })
      session = started
      started.start()
      // The browser knows when the network goes and comes back before the connection does.
      const online = () => started.retryNow()
      const offline = () => started.networkLost()
      // Closing the tab asks first while typed text isn't saved, or a dialog shows the person words
      // of theirs that would be lost, and sends typed text as the tab goes.
      const closing = (event: BeforeUnloadEvent) => {
        if (store.allSaved && keptByDialog(dialogs()) === null) return
        event.preventDefault()
        // Chrome before 119 asks only so.
        event.returnValue = true
      }
      const gone = () => started.saveAllNow()
      addEventListener('online', online)
      addEventListener('offline', offline)
      addEventListener('beforeunload', closing)
      addEventListener('pagehide', gone)
      return () => {
        ending = true
        removeEventListener('online', online)
        removeEventListener('offline', offline)
        removeEventListener('beforeunload', closing)
        removeEventListener('pagehide', gone)
        started.stop()
        session = null
        stopListening()
        clearTimeout(revealing)
        // The next person to sign in on this page starts with clean boards.
        filters.clear()
      }
    })
  })

  $effect(() => {
    const ticking = setInterval(() => (now = new Date()), 60_000)
    return () => clearInterval(ticking)
  })

  // Settings' "Open at launch": the app opened at Home goes on to the project viewed last, once the
  // workspace has loaded (and only then: Home chosen later stays Home).
  let launched = false
  $effect(() => {
    if (snap === null || launched) return
    launched = true
    const shown = snap
    untrack(() => {
      if (view.kind !== 'home' || item !== null) return
      const place = launchPlace(shown, prefs.now.launch, prefs.now.last_project)
      if (place !== null) go(workspacePath(slug, ...pathOf(place)), { replace: true })
    })
  })
  // The project on screen is the one viewed last.
  $effect(() => {
    const id = project?.id
    if (id !== undefined && id !== untrack(() => prefs.now.last_project)) prefs.set({ last_project: id })
  })

  // The tab says where it is.
  $effect(() => {
    const name = snap?.workspace.name ?? workspace.name
    const titles = {
      home: 'Home',
      assigned: 'Assigned to me',
      pinned: 'Pinned',
      members: 'Members',
      invites: 'Invites',
      audit: 'Audit log',
      account: 'Account',
      settings: 'Settings',
      'not-found': 'Not found',
    }
    const tabs = {
      board: '',
      overview: 'Overview · ',
      docs: 'Docs · ',
      archive: 'Archive · ',
      labels: 'Labels and modules · ',
      access: 'Members & access · ',
    }
    const place = (): string => {
      if (snap === null) return ''
      switch (view.kind) {
        case 'project':
          return project === undefined ? titles['not-found'] : `${tabs[view.tab]}${project.name}`
        case 'channel':
          if (channel === undefined) return titles['not-found']
          return channel.kind === 'dm' ? channelTitle(snap, channel) : `#${channel.name}`
        case 'doc':
          return page === undefined ? titles['not-found'] : page.title
        default:
          return titles[view.kind]
      }
    }
    const here =
      snap === null
        ? null
        : task !== undefined
          ? `${taskRef(snap, task)} ${task.title}`
          : lost || hidden
            ? titles['not-found']
            : place()
    document.title = here === null ? name : `${here} · ${name}`
    return () => {
      document.title = 'OpenBoard Online'
    }
  })

  /** Sign Out: what is typed in pages is saved now, and the person is signed out once every change
   * has reached the server; "Saving…" shows meanwhile, and once they can't arrive, the question
   * whether to sign out anyway (M7's). A dialog showing the person words of theirs that weren't
   * saved keeps them here, saying why. */
  function signOut() {
    if (leaving !== null || signingOut) return
    session?.saveAllNow()
    const kept = keptByDialog(dialogs())
    if (kept !== null) {
      toasts.show(kept)
      return
    }
    const at = Date.now()
    const next = followLeaving(startLeaving(at), saving(), at)
    if (next === 'go') {
      void goOut()
      return
    }
    leaving = next
    open({ kind: 'leaving' })
  }

  function saving(): Saving {
    return { saved: store.allSaved, live: store.conn === 'live' }
  }

  /** Signing out follows the changes on their way, the connection and the clock. Another dialog
   * opened in its place (a save that crossed someone else's) means the person stays. */
  function keepLeaving() {
    if (leaving === null || signingOut) return
    if (overlay?.kind !== 'leaving') {
      leaving = null
      return
    }
    const next = followLeaving(leaving, saving(), Date.now())
    if (next === 'go') void goOut()
    else leaving = next
  }

  // "Saving…" turns into the question after a while without news from the server.
  $effect(() => {
    const at = leaving === null ? null : askAt(leaving)
    if (at === null) return
    const asking = setTimeout(() => untrack(keepLeaving), Math.max(0, at - Date.now()))
    return () => clearTimeout(asking)
  })

  /** Sign Out Anyway: what is on its way is given up; offline, signing out still waits for the
   * connection. */
  function goAnyway() {
    if (leaving === null || signingOut) return
    leaving = leaveAnyway(leaving)
    keepLeaving()
  }

  /** Cancel or Stay: still signed in, nothing lost. */
  function stayIn() {
    leaving = null
    if (overlay?.kind === 'leaving') close()
  }

  /** A dialog that shows the person their own words came while signing out waited: they stay, to
   * settle it first, and are told why. */
  function stopLeaving() {
    if (leaving === null || signingOut) return
    const kept = keptByDialog(waiting.map((o) => o.kind))
    stayIn()
    if (kept !== null) toasts.show(kept)
  }

  /** Signs out now: the server ends the sign-in (a cookie the page can't touch). If it can't be
   * reached, signing out waits for the connection, which the session tries again. */
  async function goOut() {
    signingOut = true
    try {
      await api('POST', '/auth/logout')
    } catch (e) {
      if (e instanceof ApiError && e.status === 0) {
        signingOut = false
        leaving ??= startLeaving(Date.now())
        if (overlay?.kind !== 'leaving') open({ kind: 'leaving' })
        session?.networkLost()
        keepLeaving()
        return
      }
    }
    leaving = null
    session?.stop()
    onSignedOut(false)
  }
</script>

<svelte:window onkeydown={keydown} />

<Sidebar
  {snap}
  user={me.user}
  {workspace}
  {conn}
  {view}
  project={project?.id ?? null}
  channel={channel?.id ?? null}
  page={page?.id ?? null}
  online={chat.online}
  {now}
  inert={covered}
  {context}
  tint={tint.side}
  onaction={act}
  onNewProject={() => open({ kind: 'new-project' })}
  onNewPage={() => newPage(null)}
  onSignOut={signOut}
/>
<main
  class="main"
  inert={covered}
  style:--wash={tint.wash?.background}
  style:--grain={washGrain === null ? undefined : `url(${washGrain})`}
  style:--grain-o={tint.wash?.grain}
>
  <Banner {conn} loaded={snap !== null} {retryAt} />
  {#if snap === null}
    <div class="body"><div class="pad"><p class="note">Loading the workspace…</p></div></div>
  {:else if lost || hidden}
    <NotFound {slug} />
  {:else if view.kind === 'home'}
    <Home {snap} {today} hour={now.getHours()} {slug} />
  {:else if view.kind === 'assigned'}
    <Assigned {snap} {today} />
  {:else if view.kind === 'pinned'}
    {@const Pinned = pinnedScreen.get()}
    {#if Pinned === null}
      <div class="body"><div class="pad"><p class="note">Loading…</p></div></div>
    {:else}
      <Pinned {snap} {today} {slug} {live} />
    {/if}
  {:else if view.kind === 'members'}
    <Members {snap} {live} />
  {:else if view.kind === 'invites'}
    <Invites {snap} {live} {now} />
  {:else if view.kind === 'audit'}
    <Audit {snap} {now} />
  {:else if view.kind === 'account'}
    {@const Account = accountScreen.get()}
    {#if Account === null}
      <div class="body"><div class="pad"><p class="note">Loading…</p></div></div>
    {:else}
      <Account {snap} {live} {now} />
    {/if}
  {:else if view.kind === 'settings'}
    {@const Settings = settingsScreen.get()}
    {#if Settings === null}
      <div class="body"><div class="pad"><p class="note">Loading…</p></div></div>
    {:else}
      <Settings onimport={snap !== null && canImport(snap) ? () => act('import') : undefined} />
    {/if}
  {:else if view.kind === 'project' && project !== undefined}
    <Project {snap} {project} tab={view.tab} {slug} {today} {live} {reveal} />
  {:else if view.kind === 'channel' && channel !== undefined}
    {@const Channel = channelScreen.get()}
    {#if Channel === null}
      <div class="body"><div class="pad"><p class="note">Loading…</p></div></div>
    {:else}
      {#key channel.id}
        <Channel {snap} {channel} {live} {covered} {now} onaction={act} />
      {/key}
    {/if}
  {:else if view.kind === 'doc' && page !== undefined}
    {@const Page = pageScreen.get()}
    {#if Page === null}
      <div class="body"><div class="pad"><p class="note">Loading…</p></div></div>
    {:else}
      {#key page.id}
        <Page {snap} doc={page} {now} {live} {reading} onread={readPage} onaction={act} />
      {/key}
    {/if}
  {:else}
    <NotFound {slug} />
  {/if}
</main>
<!-- Import's file picker (the browser's own). -->
<input
  type="file"
  accept=".json,application/json"
  hidden
  bind:this={importInput}
  onchange={(e) => void importPicked(e.currentTarget)}
/>
{#if overlay?.kind === 'leaving' && leaving !== null}
  <!-- Signing out, before the page has loaded too. -->
  <Leaving {leaving} saved={allSaved} going={signingOut} onanyway={goAnyway} onclose={stayIn} />
{:else if snap === null}
  <!-- Nothing else opens over the page before it has loaded. -->
{:else if overlay?.kind === 'new-task'}
  {#if snap.projects[overlay.project] !== undefined}
    <NewTask
      {snap}
      project={snap.projects[overlay.project]!}
      lane={overlay.lane}
      {change}
      onclose={close}
      onmade={made}
    />
  {/if}
{:else if overlay?.kind === 'notes-conflict'}
  {@const conflict = overlay}
  <NotesConflict {snap} {conflict} {change} onpicked={() => picked(conflict.task)} onclose={close} />
{:else if overlay?.kind === 'page-conflict'}
  {@const crossed = overlay}
  <PageConflict {snap} conflict={crossed} onsettle={(how) => settle(crossed, how)} onclose={close} />
{:else if overlay?.kind === 'page-unsaved'}
  <PageUnsaved unsaved={overlay} onclose={close} />
{:else if overlay?.kind === 'new-project'}
  <NewProject {snap} {change} onclose={close} onmade={projectMade} />
{:else if overlay?.kind === 'delete'}
  <ConfirmDelete {snap} what={overlay.what} id={overlay.id} {change} onclose={close} />
{:else if overlay?.kind === 'palette'}
  {#if context !== null}<Palette {context} onchoose={choose} onclose={close} />{/if}
{:else if overlay?.kind === 'invite'}
  <Invite {snap} {live} onclose={close} />
{:else if overlay?.kind === 'invite-made'}
  <LinkReady link={overlay.link} onclose={close} />
{:else if overlay?.kind === 'reset-made'}
  <LinkReady name={overlay.name} link={overlay.link} onclose={close} />
{:else if overlay !== null && CHAT_DIALOGS.includes(overlay.kind)}
  {@const dialogs = chatDialogs.get()}
  {@const about = 'channel' in overlay ? channelById(snap, overlay.channel) : undefined}
  {#if dialogs === null}
    <OverlayFrame name="Loading" late onclose={close}><p class="note">Loading…</p></OverlayFrame>
  {:else if overlay.kind === 'new-channel'}
    <dialogs.NewChannel {snap} {change} onclose={close} onmade={openChannel} />
  {:else if overlay.kind === 'new-dm'}
    <dialogs.NewDm {snap} onclose={close} onpick={openDm} />
  {:else if about !== undefined && overlay.kind === 'channel-members'}
    <dialogs.ChannelMembers {snap} channel={about} {live} {change} onclose={close} onleft={leftChannel} />
  {:else if about !== undefined}
    <dialogs.EditChannel channel={about} {change} onclose={close} />
  {/if}
{:else if overlay?.kind === 'page-history' || overlay?.kind === 'move-page'}
  {@const dialogs = pageDialogs.get()}
  {@const about = visibleDoc(snap, overlay.doc)}
  {#if dialogs === null}
    <OverlayFrame name="Loading" late onclose={close}><p class="note">Loading…</p></OverlayFrame>
  {:else if about !== undefined && overlay.kind === 'page-history'}
    <dialogs.PageHistory {snap} doc={about} {live} {now} onclose={close} />
  {:else if about !== undefined}
    <dialogs.MovePage {snap} doc={about} {change} onclose={close} />
  {/if}
{:else if overlay?.kind === 'project-settings' || overlay?.kind === 'change-icon'}
  {@const dialogs = projectDialogs.get()}
  {@const about = snap.projects[overlay.project]}
  {#if dialogs === null}
    <OverlayFrame name="Loading" late onclose={close}><p class="note">Loading…</p></OverlayFrame>
  {:else if about !== undefined && overlay.kind === 'project-settings'}
    <dialogs.ProjectSettings
      {snap}
      project={about}
      {change}
      onclose={close}
      ontheme={() => open({ kind: 'theme', project: about.id })}
    />
  {:else if about !== undefined}
    <dialogs.ChangeIcon project={about} {change} onclose={close} />
  {/if}
{:else if overlay?.kind === 'theme'}
  {@const Editor = themeEditor.get()}
  {@const about = snap.projects[overlay.project]}
  {#if Editor === null}
    <OverlayFrame name="Loading" late onclose={close}><p class="note">Loading…</p></OverlayFrame>
  {:else if about !== undefined}
    <!-- Made again for another project, so it starts from that project's theme. -->
    {#key about.id}<Editor project={about} {change} onclose={close} />{/key}
  {/if}
{:else if overlay?.kind === 'manage-projects' || overlay?.kind === 'delete-project' || overlay?.kind === 'import'}
  {@const dialogs = manageDialogs.get()}
  {#if dialogs === null}
    <OverlayFrame name="Loading" late onclose={dismiss}><p class="note">Loading…</p></OverlayFrame>
  {:else if overlay.kind === 'manage-projects'}
    <dialogs.ManageProjects
      {snap}
      {live}
      back={overlay.back}
      {change}
      ondelete={(project) => open({ kind: 'delete-project', project, fromManage: true })}
      onclose={close}
    />
  {:else if overlay.kind === 'delete-project'}
    {@const about = snap.projects[overlay.project]}
    {@const fromManage = overlay.fromManage}
    {#if about !== undefined}
      <dialogs.DeleteProject
        project={about}
        {live}
        ondelete={() => deleteProject(about.id, fromManage)}
        onclose={dismiss}
      />
    {/if}
  {:else}
    <!-- Made again for another file. -->
    {#key overlay.job}
      <dialogs.Import job={overlay.job} workspace={snap.workspace.name} {live} onclose={close} />
    {/key}
  {/if}
{:else if overlay?.kind === 'new-token' || overlay?.kind === 'token-made' || overlay?.kind === 'revoke-token'}
  {@const dialogs = tokenDialogs.get()}
  {#if dialogs === null}
    <OverlayFrame name="Loading" late onclose={close}><p class="note">Loading…</p></OverlayFrame>
  {:else if overlay.kind === 'new-token'}
    <dialogs.NewToken {live} onclose={close} />
  {:else if overlay.kind === 'token-made'}
    <dialogs.TokenReady made={overlay.made} {now} onclose={close} />
  {:else}
    <dialogs.RevokeToken token={overlay.token} {live} onclose={close} />
  {/if}
{:else if task !== undefined && context !== null}
  {#key task.id}
    <TaskSheet {snap} {task} {live} {now} {change} {context} onaction={act} onclose={closeItem} />
  {/key}
{/if}
