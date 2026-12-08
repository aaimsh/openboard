<script lang="ts">
  import { untrack } from 'svelte'
  import { api, ApiError } from '../lib/api'
  import type { Me, WorkspaceRef } from '../lib/me'
  import { Session } from '../lib/session'
  import { Store, type Conn } from '../lib/state/store'
  import { localDate } from '../lib/state/time'
  import { toasts } from '../lib/toasts'
  import type { Snapshot } from '../lib/types/Snapshot'
  import { findProject, viewOf } from '../lib/view'
  import Banner from '../parts/Banner.svelte'
  import Sidebar from '../parts/Sidebar.svelte'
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
      const live = new Session({ workspace: id, store })
      session = live
      live.start()
      // The browser knows when the network goes and comes back before the connection does.
      const online = () => live.retryNow()
      const offline = () => live.networkLost()
      addEventListener('online', online)
      addEventListener('offline', offline)
      return () => {
        removeEventListener('online', online)
        removeEventListener('offline', offline)
        live.stop()
        session = null
        stopListening()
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

<Sidebar {snap} user={me.user} {workspace} {conn} {view} project={project?.id ?? null} onSignOut={signOut} />
<main class="main">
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
    <Project {snap} {project} tab={view.tab} {slug} />
  {:else}
    <NotFound {slug} />
  {/if}
</main>
