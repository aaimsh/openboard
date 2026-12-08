<script lang="ts">
  import { untrack } from 'svelte'
  import { api, ApiError } from '../lib/api'
  import type { Me, WorkspaceRef } from '../lib/me'
  import { Session } from '../lib/session'
  import { projects } from '../lib/state/query'
  import { Store, type Conn } from '../lib/state/store'

  interface Props {
    me: Me
    /** The workspace the address names. The app makes a new screen for another. */
    workspace: WorkspaceRef
    /** Signed out: `ended` when the server ended the session, not the person. */
    onSignedOut: (ended: boolean) => void
  }

  let { me, workspace, onSignedOut }: Props = $props()
  const store = new Store()
  // The store is plain TypeScript; the page reads it again after every change.
  let revision = $state(0)
  let session: Session | null = null
  let leaving = false
  let error = $state('')
  const conn = $derived.by((): Conn => {
    void revision
    return store.conn
  })
  const active = $derived.by(() => {
    void revision
    return store.shown === null ? [] : projects(store.shown)[0]
  })

  const LABELS: Record<Conn, string> = {
    connecting: 'Connecting…',
    live: 'Live',
    offline: 'Offline, trying again',
    'signed-out': 'Signed out',
  }

  $effect(() => {
    const id = workspace.id
    // Only the workspace starts a session again: what the store says while it starts (read by
    // `revision++`) must not.
    return untrack(() => {
      const stopListening = store.listen(() => {
        revision++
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

  async function signOut() {
    error = ''
    // The server ends the live connection too, maybe before it answers: that is no news.
    leaving = true
    try {
      await api('POST', '/auth/logout')
    } catch (e) {
      // Not signed out while the server can't be told: the browser keeps the sign-in.
      if (e instanceof ApiError && e.status === 0) {
        leaving = false
        error = e.message
        return
      }
    }
    session?.stop()
    onSignedOut(false)
  }
</script>

<main class="gate">
  <div class="auth">
    <div class="ws brand"><span class="logo">O</span><b dir="auto">{workspace.name}</b></div>
    <h1>Signed in</h1>
    <p class="row"><span dir="auto">{me.user.name}</span><span class="muted" dir="ltr">{me.user.email}</span></p>
    <p class="row" data-live={conn}><span class="dot {conn}"></span>{LABELS[conn]}</p>
    {#if active.length > 0}
      <ul class="projects" aria-label="Projects">
        {#each active as project (project.id)}
          <li dir="auto">{project.name}</li>
        {/each}
      </ul>
    {/if}
    <p class="note">The web app is being built: the boards, chat and pages come next.</p>
    <div class="err" role="alert">{error}</div>
    <button class="btn" onclick={signOut}>Sign out</button>
  </div>
</main>

<style>
  .brand {
    padding: 0;
  }
  .dot.live {
    background: var(--ok);
  }
  .dot.connecting {
    background: var(--faint);
  }
  .dot.offline,
  .dot.signed-out {
    background: var(--warn);
  }
  .projects {
    margin: 0;
    padding-inline-start: 18px;
  }
</style>
