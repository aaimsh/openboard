<script lang="ts">
  import { api } from '../lib/api'
  import { deviceName } from '../lib/device'
  import type { Me } from '../lib/me'
  import type { LoginBody } from '../lib/types/LoginBody'
  import AuthCard from '../parts/AuthCard.svelte'

  interface Props {
    /** Why the app couldn't tell who is signed in, if it couldn't. */
    problem?: string
    /** Why this screen came back: the server ended the session. */
    notice?: string
    /** Whether the server is set up; First-time setup shows only when it isn't. */
    setUp: boolean | null
    onSignedIn: (me: Me) => void
  }

  let { problem = '', notice = '', setUp, onSignedIn }: Props = $props()
  let email = $state('')
  let password = $state('')
  let error = $state('')
  let busy = $state(false)

  async function signIn(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      const body: LoginBody = { email, password, device: deviceName(navigator.userAgent), cookie: true }
      onSignedIn(await api<Me>('POST', '/auth/login', body))
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
</script>

<AuthCard>
  {#if notice}
    <div class="banner" role="status">{notice}</div>
  {/if}
  <div class="ws brand"><span class="logo">O</span><b>OpenBoard Online</b></div>
  <h1>Sign in</h1>
  <form onsubmit={signIn}>
    <label class="f" for="email">Email</label>
    <input class="in" id="email" type="email" autocomplete="username" dir="ltr" required bind:value={email} />
    <label class="f" for="password">Password</label>
    <input class="in" id="password" type="password" autocomplete="current-password" required bind:value={password} />
    <div class="err" role="alert">{error || problem}</div>
    <button class="btn p" disabled={busy}>Sign in</button>
  </form>
  <p class="note">Forgot your password? An admin creates a one-time reset link for you; there is no email.</p>
  <p class="note">
    <a href="/join">I have an invite or reset link</a>
    {#if setUp === false}
      · <a href="/setup">First-time setup</a>
    {/if}
  </p>
</AuthCard>

<style>
  .brand {
    padding: 0;
  }
</style>
