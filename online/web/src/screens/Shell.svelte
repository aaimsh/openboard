<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api, ApiError } from '../lib/api'
  import { filters } from '../lib/filters.svelte'
  import type { Me, WorkspaceRef } from '../lib/me'
  import type { NotesConflict as Conflict, Overlay } from '../lib/overlay'
  import { workspacePath } from '../lib/route'
  import { closeItem, go } from '../lib/router.svelte'
  import { Session } from '../lib/session'
  import { setShellContext } from '../lib/shell-context'
  import type { Op } from '../lib/state/ops'
  import { taskRef } from '../lib/state/query'
  import { REFUSALS, Store, type Conn } from '../lib/state/store'
  import { localDate } from '../lib/state/time'
  import { toasts } from '../lib/toasts'
  import type { Snapshot } from '../lib/types/Snapshot'
  import { findProject, findTask, itemHref, itemOf, pathOf, viewOf } from '../lib/view'
  import Banner from '../parts/Banner.svelte'
  import Sidebar from '../parts/Sidebar.svelte'
  import ConfirmDelete from './overlays/ConfirmDelete.svelte'
  import NewProject from './overlays/NewProject.svelte'
  import NewTask from './overlays/NewTask.svelte'
  import NotesConflict from './overlays/NotesConflict.svelte'
  import TaskSheet from './overlays/TaskSheet.svelte'
  import Assigned from './shell/Assigned.svelte'
  import Home from './shell/Home.svelte'
  import NotFound from './shell/NotFound.svelte'
  import Pinned from './shell/Pinned.svelte'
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
  let conn = $state<Conn>('connecting')
  let retryAt = $state<number | null>(null)
  let session: Session | null = null
  let leaving = false
  // The shell is going (signed out, another workspace): what closes with it saves nothing.
  let ending = false
  // Home's greeting and what is overdue follow the clock.
  let now = $state(new Date())

  const view = $derived(viewOf(path))
  const project = $derived(snap !== null && view.kind === 'project' ? findProject(snap, view.key) : undefined)
  const today = $derived(localDate(now))
  const slug = $derived(workspace.slug)
  const live = $derived(conn === 'live')
  const item = $derived(itemOf(search))
  const task = $derived(snap !== null && item !== null ? findTask(snap, item) : undefined)
  /** The address names a work item that isn't there, or that this person can't see. */
  const lost = $derived(snap !== null && item !== null && task === undefined)

  // One thing open over the page at a time. The keyboard goes back to where it was when it closes.
  // A work item's sheet shows when nothing else is open.
  let overlay = $state<Overlay | null>(null)
  let opener: Element | null = null
  let fallback: HTMLElement | null = null
  const covered = $derived(overlay !== null || task !== undefined)
  // Notes conflicts wait until nothing else is open.
  let conflicts = $state<Conflict[]>([])
  // A work item just made shows where it went for a moment (the prototype's flash).
  let reveal = $state<string | null>(null)
  let revealing: ReturnType<typeof setTimeout> | undefined

  function open(next: Overlay, instead: HTMLElement | null = null) {
    if (overlay === null) {
      opener = document.activeElement
      fallback = instead
    }
    overlay = next
  }

  function close() {
    if (overlay === null) return
    overlay = null
    const back = [opener, fallback]
    opener = null
    fallback = null
    void tick().then(() => back.find((e): e is HTMLElement => e instanceof HTMLElement && e.isConnected)?.focus())
  }

  /** Shows the change at once and sends it, or tells the person why it can't be made. */
  function change(op: Op): boolean {
    if (ending) return false
    const refused = session === null ? 'not-loaded' : session.change(op)
    if (refused === null) return true
    toasts.show(REFUSALS[refused])
    return false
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

  setShellContext({ change, open })

  // Another address closes what was open over the screen, and so does its project going.
  const where = $derived(`${path.join('/')}${search}`)
  $effect(() => {
    void where
    untrack(close)
  })
  $effect(() => {
    if (overlay?.kind === 'new-task' && snap !== null && !(overlay.project in snap.projects)) untrack(close)
  })
  // Nothing to delete any more: someone else did.
  $effect(() => {
    if (overlay?.kind !== 'delete' || snap === null) return
    const table = overlay.what === 'label' ? snap.labels : snap.modules
    if (!(overlay.id in table)) untrack(close)
  })
  $effect(() => {
    if (overlay !== null || conflicts.length === 0) return
    const [next, ...rest] = conflicts
    untrack(() => {
      conflicts = rest
      open({ kind: 'notes-conflict', ...next! })
    })
  })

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
        snap = store.shown
        conn = store.conn
        retryAt = store.retryAt
        for (const notice of store.takeNotices()) {
          if (notice.type === 'refused') {
            toasts.show(notice.message)
            if (notice.op.type === 'CreateProject') unmade(notice.op.project.key)
          } else {
            const { task, mine, theirs, theirsVersion } = notice
            conflicts = [...conflicts, { task, mine, theirs, theirsVersion }]
          }
        }
        if (store.conn === 'signed-out' && !leaving) onSignedOut(true)
      })
      const started = new Session({ workspace: id, store })
      session = started
      started.start()
      // The browser knows when the network goes and comes back before the connection does.
      const online = () => started.retryNow()
      const offline = () => started.networkLost()
      addEventListener('online', online)
      addEventListener('offline', offline)
      return () => {
        ending = true
        removeEventListener('online', online)
        removeEventListener('offline', offline)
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

  // The tab says where it is.
  $effect(() => {
    const name = snap?.workspace.name ?? workspace.name
    const titles = { home: 'Home', assigned: 'Assigned to me', pinned: 'Pinned', 'not-found': 'Not found' }
    const tabs = { board: '', archive: 'Archive · ', labels: 'Labels and modules · ' }
    const here =
      snap === null
        ? null
        : task !== undefined
          ? `${taskRef(snap, task)} ${task.title}`
          : lost
            ? titles['not-found']
            : view.kind !== 'project'
              ? titles[view.kind]
              : project === undefined
                ? titles['not-found']
                : `${tabs[view.tab]}${project.name}`
    document.title = here === null ? name : `${here} · ${name}`
    return () => {
      document.title = 'OpenBoard Online'
    }
  })

  async function signOut() {
    // The server ends the live connection too, maybe before it answers: that is no news.
    leaving = true
    try {
      await api('POST', '/auth/logout')
    } catch (e) {
      // Not signed out while the server can't be told: the browser keeps the sign-in.
      if (e instanceof ApiError && e.status === 0) {
        leaving = false
        toasts.show(e.message)
        return
      }
    }
    session?.stop()
    onSignedOut(false)
  }
</script>

<Sidebar
  {snap}
  user={me.user}
  {workspace}
  {conn}
  {view}
  project={project?.id ?? null}
  inert={covered}
  onNewProject={() => open({ kind: 'new-project' })}
  onSignOut={signOut}
/>
<main class="main" inert={covered}>
  <Banner {conn} loaded={snap !== null} {retryAt} />
  {#if snap === null}
    <div class="body"><div class="pad"><p class="note">Loading the workspace…</p></div></div>
  {:else if lost}
    <NotFound {slug} />
  {:else if view.kind === 'home'}
    <Home {snap} {today} hour={now.getHours()} {slug} />
  {:else if view.kind === 'assigned'}
    <Assigned {snap} {today} />
  {:else if view.kind === 'pinned'}
    <Pinned {snap} {today} {slug} />
  {:else if view.kind === 'project' && project !== undefined}
    <Project {snap} {project} tab={view.tab} {slug} {today} {live} {reveal} />
  {:else}
    <NotFound {slug} />
  {/if}
</main>
{#if snap === null}
  <!-- Nothing opens over the page before it has loaded. -->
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
{:else if overlay?.kind === 'new-project'}
  <NewProject {snap} {change} onclose={close} onmade={projectMade} />
{:else if overlay?.kind === 'delete'}
  <ConfirmDelete {snap} what={overlay.what} id={overlay.id} {change} onclose={close} />
{:else if task !== undefined}
  {#key task.id}
    <TaskSheet {snap} {task} {live} {now} {change} onclose={closeItem} />
  {/key}
{/if}
