<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { api, ApiError } from '../lib/api'
  import { filters } from '../lib/filters.svelte'
  import type { Me, WorkspaceRef } from '../lib/me'
  import type { Overlay } from '../lib/overlay'
  import { Session } from '../lib/session'
  import { setShellContext } from '../lib/shell-context'
  import type { Op } from '../lib/state/ops'
  import { REFUSALS, Store, type Conn } from '../lib/state/store'
  import { localDate } from '../lib/state/time'
  import { toasts } from '../lib/toasts'
  import type { Snapshot } from '../lib/types/Snapshot'
  import { findProject, viewOf } from '../lib/view'
  import Banner from '../parts/Banner.svelte'
  import Sidebar from '../parts/Sidebar.svelte'
  import NewTask from './overlays/NewTask.svelte'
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
    /** Signed out: `ended` when the server ended the session, not the person. */
    onSignedOut: (ended: boolean) => void
  }

  let { me, workspace, path, onSignedOut }: Props = $props()
  const store = new Store()
  // The store is plain TypeScript, and what it shows is a new snapshot after each change.
  let snap = $state.raw<Snapshot | null>(null)
  let conn = $state<Conn>('connecting')
  let retryAt = $state<number | null>(null)
  let session: Session | null = null
  let leaving = false
  // Home's greeting and what is overdue follow the clock.
  let now = $state(new Date())

  const view = $derived(viewOf(path))
  const project = $derived(snap !== null && view.kind === 'project' ? findProject(snap, view.key) : undefined)
  const today = $derived(localDate(now))
  const slug = $derived(workspace.slug)
  const live = $derived(conn === 'live')

  // One thing open over the page at a time. The keyboard goes back to where it was when it closes.
  let overlay = $state<Overlay | null>(null)
  let opener: Element | null = null
  // A work item just made shows where it went for a moment (the prototype's flash).
  let reveal = $state<string | null>(null)
  let revealing: ReturnType<typeof setTimeout> | undefined

  function open(next: Overlay) {
    if (overlay === null) opener = document.activeElement
    overlay = next
  }

  function close() {
    if (overlay === null) return
    overlay = null
    const back = opener
    opener = null
    void tick().then(() => {
      if (back instanceof HTMLElement && back.isConnected) back.focus()
    })
  }

  /** Shows the change at once and sends it, or tells the person why it can't be made. */
  function change(op: Op): boolean {
    const refused = session === null ? 'not-loaded' : session.change(op)
    if (refused === null) return true
    toasts.show(REFUSALS[refused])
    return false
  }

  function made(id: string) {
    reveal = id
    clearTimeout(revealing)
    revealing = setTimeout(() => (reveal = null), 1700)
  }

  setShellContext({ change, open })

  // Another screen closes what was open over this one, and so does its project going.
  const where = $derived(path.join('/'))
  $effect(() => {
    void where
    untrack(close)
  })
  $effect(() => {
    if (overlay !== null && snap !== null && !(overlay.project in snap.projects)) untrack(close)
  })

  $effect(() => {
    const id = workspace.id
    // Only the workspace starts a session again: what the store says while it starts must not.
    return untrack(() => {
      const stopListening = store.listen(() => {
        snap = store.shown
        conn = store.conn
        retryAt = store.retryAt
        for (const notice of store.takeNotices()) if (notice.type === 'refused') toasts.show(notice.message)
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
  inert={overlay !== null}
  onSignOut={signOut}
/>
<main class="main" inert={overlay !== null}>
  <Banner {conn} loaded={snap !== null} {retryAt} />
  {#if snap === null}
    <div class="body"><div class="pad"><p class="note">Loading the workspace…</p></div></div>
  {:else if view.kind === 'home'}
    <Home {snap} {today} hour={now.getHours()} {slug} />
  {:else if view.kind === 'assigned'}
    <Assigned {snap} {today} {slug} />
  {:else if view.kind === 'pinned'}
    <Pinned {snap} {today} {slug} />
  {:else if view.kind === 'project' && project !== undefined}
    <Project {snap} {project} tab={view.tab} {slug} {today} {live} {reveal} />
  {:else}
    <NotFound {slug} />
  {/if}
</main>
{#if overlay !== null && snap !== null && snap.projects[overlay.project] !== undefined}
  <NewTask
    {snap}
    project={snap.projects[overlay.project]!}
    lane={overlay.lane}
    {change}
    onclose={close}
    onmade={made}
  />
{/if}
