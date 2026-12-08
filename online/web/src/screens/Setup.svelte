<script lang="ts">
  import { api } from '../lib/api'
  import type { Back } from '../lib/auth'
  import { deviceName } from '../lib/device'
  import type { Me } from '../lib/me'
  import type { SetupBody } from '../lib/types/SetupBody'
  import AuthCard from '../parts/AuthCard.svelte'

  interface Props {
    /** Whether the server is set up, when the app could ask it. */
    setUp: boolean | null
    back: Back
    onSignedIn: (me: Me) => void
  }

  let { setUp, back, onSignedIn }: Props = $props()
  let token = $state('')
  let workspace = $state('')
  let name = $state('')
  let email = $state('')
  let password = $state('')
  let error = $state('')
  let busy = $state(false)

  async function create(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      const body: SetupBody = {
        setup_token: token.trim(),
        workspace_name: workspace,
        name,
        email,
        password,
        device: deviceName(navigator.userAgent),
        cookie: true,
      }
      onSignedIn(await api<Me>('POST', '/setup', body))
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
</script>

<AuthCard {back}>
  {#if setUp}
    <h1>This server is already set up</h1>
    <p class="muted">Setup runs once. This server already has an owner.</p>
  {:else}
    <h1>Set up OpenBoard Online</h1>
    <p class="muted">Runs once on a new server. The first account becomes the workspace owner.</p>
    <form onsubmit={create}>
      <label class="f" for="setup-token">Setup token (from the server log)</label>
      <input class="in" id="setup-token" dir="ltr" autocomplete="off" spellcheck="false" required bind:value={token} />
      <label class="f" for="setup-workspace">Workspace name</label>
      <input class="in" id="setup-workspace" dir="auto" autocomplete="organization" required bind:value={workspace} />
      <label class="f" for="setup-name">Your name</label>
      <input class="in" id="setup-name" dir="auto" autocomplete="name" required bind:value={name} />
      <label class="f" for="setup-email">Email</label>
      <input class="in" id="setup-email" type="email" dir="ltr" autocomplete="username" required bind:value={email} />
      <label class="f" for="setup-password">Password (at least 10 characters)</label>
      <input
        class="in"
        id="setup-password"
        type="password"
        minlength="10"
        autocomplete="new-password"
        required
        bind:value={password}
      />
      <div class="err" role="alert">{error}</div>
      <button class="btn p" disabled={busy}>Create workspace</button>
    </form>
  {/if}
</AuthCard>
