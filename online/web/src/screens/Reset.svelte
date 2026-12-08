<script lang="ts">
  import { api } from '../lib/api'
  import { checkLink, type Back, type Checked, type ResetPreview } from '../lib/auth'
  import { deviceName } from '../lib/device'
  import type { Me } from '../lib/me'
  import { toasts } from '../lib/toasts'
  import type { ResetBody } from '../lib/types/ResetBody'
  import AuthCard from '../parts/AuthCard.svelte'

  interface Props {
    /** The reset link's token (`/join#reset-TOKEN`). The app makes a new screen for another. */
    token: string
    back: Back
    onSignedIn: (me: Me) => void
  }

  let { token, back, onSignedIn }: Props = $props()
  let checked = $state<Checked<ResetPreview> | null>(null)
  let password = $state('')
  let error = $state('')
  let busy = $state(false)

  let checking = $state(false)

  async function check() {
    checking = true
    checked = await checkLink<ResetPreview>(`/password-resets/${token}`)
    checking = false
  }

  async function save(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      const body: ResetBody = { password, device: deviceName(navigator.userAgent), cookie: true }
      const me = await api<Me>('POST', `/password-resets/${token}`, body)
      toasts.show('Password saved. The reset link no longer works.')
      onSignedIn(me)
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }

  check()
</script>

<!-- Nothing shows while the link is checked, as while the app asks who is signed in. -->
{#if checked?.state === 'gone'}
  <AuthCard {back}>
    <h1>This reset link no longer works</h1>
    <p class="muted">It was used or has expired. Ask an admin for a new one.</p>
  </AuthCard>
{:else if checked?.state === 'problem'}
  <AuthCard {back}>
    <h1>Couldn't check this link</h1>
    <p class="muted">{checked.message}</p>
    <button class="btn" disabled={checking} onclick={check}>Try again</button>
  </AuthCard>
{:else if checked?.state === 'ready'}
  <AuthCard {back}>
    <h1>Choose a new password</h1>
    <p class="muted">
      For <bdi>{checked.preview.name}</bdi>. This link works once and for 24 hours. Your other sessions are signed out.
    </p>
    <form onsubmit={save}>
      <label class="f" for="reset-password">New password (at least 10 characters)</label>
      <input
        class="in"
        id="reset-password"
        type="password"
        minlength="10"
        autocomplete="new-password"
        required
        bind:value={password}
      />
      <div class="err" role="alert">{error}</div>
      <button class="btn p" disabled={busy}>Save and sign in</button>
    </form>
  </AuthCard>
{/if}
