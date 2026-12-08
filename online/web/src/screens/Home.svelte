<script lang="ts">
  import { untrack } from 'svelte'
  import { api } from '../lib/api'
  import type { Me } from '../lib/me'
  import { Session } from '../lib/session'
  import { projects } from '../lib/state/query'
  import { Store, type Conn } from '../lib/state/store'

  interface Props {
    me: Me
    onSignedOut: () => void
  }

  let { me, onSignedOut }: Props = $props()
  const workspace = $derived(me.workspaces[0])
  const store = new Store()
  // The store is plain TypeScript; the page reads it again after every change.
  let revision = $state(0)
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
    const id = workspace?.id
    if (id === undefined) return
    // Only the workspace starts a session again: what the store says while it starts (read by
    // `revision++`) must not.
    return untrack(() => {
      const stopListening = store.listen(() => {
        revision++
        if (store.conn === 'signed-out') onSignedOut()
      })
      const session = new Session({ workspace: id, store })
      session.start()
      // The browser knows when the network goes and comes back before the connection does.
      const online = () => session.retryNow()
      const offline = () => session.networkLost()
      addEventListener('online', online)
      addEventListener('offline', offline)
      return () => {
        removeEventListener('online', online)
        removeEventListener('offline', offline)
        session.stop()
        stopListening()
      }
    })
  })

  async function signOut() {
    try {
      await api('POST', '/auth/logout')
    } finally {
      onSignedOut()
    }
  }
</script>

<main class="auth">
  <div class="ws brand"><span class="logo">O</span><b dir="auto">{workspace?.name ?? 'OpenBoard Online'}</b></div>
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
  <button class="btn" onclick={signOut}>Sign out</button>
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
