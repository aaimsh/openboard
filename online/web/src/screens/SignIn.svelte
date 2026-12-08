<script lang="ts">
  import { api } from '../lib/api'
  import { deviceName } from '../lib/device'
  import type { Me } from '../lib/session'
  import type { LoginBody } from '../lib/types/LoginBody'

  interface Props {
    /** Why the app couldn't tell who is signed in, if it couldn't. */
    problem?: string
    onSignedIn: (me: Me) => void
  }

  let { problem = '', onSignedIn }: Props = $props()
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

<main class="auth">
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
</main>

<style>
  .brand {
    padding: 0;
  }
</style>
