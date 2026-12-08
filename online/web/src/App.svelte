<script lang="ts">
  import { api, ApiError } from './lib/api'
  import type { Me } from './lib/session'
  import Home from './screens/Home.svelte'
  import SignIn from './screens/SignIn.svelte'

  let me = $state<Me | null>(null)
  let checking = $state(true)
  let problem = $state('')

  async function load() {
    try {
      me = await api<Me>('GET', '/me')
    } catch (e) {
      me = null
      if (!(e instanceof ApiError && e.signedOut)) problem = e instanceof Error ? e.message : String(e)
    } finally {
      checking = false
    }
  }

  load()
</script>

{#if checking}
  <!-- Asking the server who is signed in takes a moment; nothing flashes meanwhile. -->
{:else if me}
  <Home {me} onSignedOut={() => (me = null)} />
{:else}
  <SignIn {problem} onSignedIn={(signed) => (me = signed)} />
{/if}
