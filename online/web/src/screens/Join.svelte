<script lang="ts">
  import { api } from '../lib/api'
  import { checkLink, joinTitle, type Back, type Checked, type InvitePreview } from '../lib/auth'
  import { deviceName } from '../lib/device'
  import type { Me } from '../lib/me'
  import type { AcceptBody } from '../lib/types/AcceptBody'
  import AuthCard from '../parts/AuthCard.svelte'
  import Avatar from '../parts/Avatar.svelte'

  interface Props {
    /** The invite's token, from the link (`/join#TOKEN`). The app makes a new screen for another. */
    token: string
    back: Back
    onSignedIn: (me: Me) => void
  }

  let { token, back, onSignedIn }: Props = $props()
  let checked = $state<Checked<InvitePreview> | null>(null)
  let name = $state('')
  let email = $state('')
  let password = $state('')
  let error = $state('')
  let busy = $state(false)

  let checking = $state(false)

  async function check() {
    checking = true
    checked = await checkLink<InvitePreview>(`/invites/${token}`)
    checking = false
  }

  async function join(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      const body: AcceptBody = { name, email, password, device: deviceName(navigator.userAgent), cookie: true }
      onSignedIn(await api<Me>('POST', `/invites/${token}/accept`, body))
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
    <h1>This invite link no longer works</h1>
    <p class="muted">It was used, revoked or has expired. Ask an admin for a new one.</p>
  </AuthCard>
{:else if checked?.state === 'problem'}
  <AuthCard {back}>
    <h1>Couldn't check this link</h1>
    <p class="muted">{checked.message}</p>
    <button class="btn" disabled={checking} onclick={check}>Try again</button>
  </AuthCard>
{:else if checked?.state === 'ready'}
  {@const invite = checked.preview}
  <AuthCard {back}>
    <div class="row">
      <Avatar name={invite.invited_by} color={invite.invited_by_color} large beside />
      <span class="muted"><bdi>{invite.invited_by}</bdi> invited you to <b><bdi>{invite.workspace_name}</bdi></b></span>
    </div>
    <h1>{joinTitle(invite.role)}</h1>
    {#if invite.projects.length > 0}
      <p class="muted">
        {invite.role === 'guest'
          ? 'You will see only these projects, their channels and the people on them:'
          : 'You are also added to:'}
      </p>
      <ul aria-label="Projects">
        {#each invite.projects as project, i (i)}
          <li><bdi>{project.name}</bdi> <span class="role">{project.role}</span></li>
        {/each}
      </ul>
    {/if}
    <form onsubmit={join}>
      <label class="f" for="join-name">Your name</label>
      <input class="in" id="join-name" dir="auto" autocomplete="name" placeholder="Name" required bind:value={name} />
      <label class="f" for="join-email">Email</label>
      <input class="in" id="join-email" type="email" dir="ltr" autocomplete="username" required bind:value={email} />
      <label class="f" for="join-password">Password (at least 10 characters)</label>
      <input
        class="in"
        id="join-password"
        type="password"
        minlength="10"
        autocomplete="new-password"
        required
        bind:value={password}
      />
      <div class="err" role="alert">{error}</div>
      <button class="btn p" disabled={busy}><span>Join <bdi>{invite.workspace_name}</bdi></span></button>
    </form>
  </AuthCard>
{/if}
