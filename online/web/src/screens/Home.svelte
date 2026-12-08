<script lang="ts">
  import { api } from '../lib/api'
  import { connectLive, type LiveState } from '../lib/live'
  import type { Me } from '../lib/session'

  interface Props {
    me: Me
    onSignedOut: () => void
  }

  let { me, onSignedOut }: Props = $props()
  const workspace = $derived(me.workspaces[0])
  let live = $state<LiveState>('connecting')

  const LABELS: Record<LiveState, string> = {
    connecting: 'Connecting…',
    live: 'Live',
    offline: 'Offline, trying again',
    'signed-out': 'Signed out',
  }

  $effect(() => {
    if (!workspace) return
    return connectLive({
      workspace: workspace.id,
      cursor: () => null,
      onState: (state) => {
        live = state
        if (state === 'signed-out') onSignedOut()
      },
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
  <p class="row" data-live={live}><span class="dot {live}"></span>{LABELS[live]}</p>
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
</style>
