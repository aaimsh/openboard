<script lang="ts">
  import { linkAddress, type Back } from '../lib/auth'
  import { go } from '../lib/router.svelte'
  import AuthCard from '../parts/AuthCard.svelte'

  interface Props {
    back: Back
  }

  let { back }: Props = $props()
  let text = $state('')
  let error = $state('')

  function open(event: SubmitEvent) {
    event.preventDefault()
    const address = linkAddress(text, location.origin)
    if (address === null) {
      error = "That isn't an invite or reset link."
    } else if (address.startsWith('/')) {
      go(address)
    } else {
      // Another server's link opens there.
      location.assign(address)
    }
  }
</script>

<AuthCard {back}>
  <h1>Use a link</h1>
  <p class="muted">Paste the invite link or password reset link someone gave you.</p>
  <form onsubmit={open}>
    <label class="f" for="link">Link</label>
    <input
      class="in"
      id="link"
      dir="ltr"
      autocomplete="off"
      spellcheck="false"
      placeholder={`${location.origin}/join#…`}
      required
      bind:value={text}
    />
    <div class="err" role="alert">{error}</div>
    <button class="btn p">Continue</button>
  </form>
</AuthCard>
