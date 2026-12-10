<script lang="ts">
  import { copyText, COPIED, COPY_REFUSED } from '../../lib/clipboard'
  import { toasts } from '../../lib/toasts'
  import Icon from '../../parts/Icon.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    link: string
    /** Whose password a reset link sets; an invite link has none. */
    name?: string
    onclose: () => void
  }

  let { link, name, onclose }: Props = $props()

  async function copy() {
    toasts.show((await copyText(link)) ? COPIED : COPY_REFUSED)
  }
</script>

<!-- A new invite or reset link (the prototype's invite-made and reset-made, with M3's Done and last
     sentence): the server keeps only its hash, so this is the one time it is shown. -->
<Overlay {onclose}>
  {#snippet heading()}
    {#if name === undefined}Invite link ready{:else}Reset link for <bdi>{name}</bdi>{/if}
  {/snippet}
  {#if name === undefined}<p>Send this link yourself; OpenBoard Online sends no email.</p>{/if}
  <div class="box mono link" dir="ltr">{link}</div>
  <p class="note">
    {#if name === undefined}
      Accepting creates the account, the workspace membership and the project rows in one step. This is the only
      time the link is shown.
    {:else}
      Works once, for 24 hours. Give it to <bdi>{name}</bdi> yourself. This is the only time the link is shown.
    {/if}
  </p>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Done</button>
    <button type="button" class="btn p" onclick={copy}><Icon name="link" /> Copy</button>
  {/snippet}
</Overlay>

<style>
  /* One click takes all of it, to copy by hand. */
  .link {
    overflow-wrap: anywhere;
    user-select: all;
  }
</style>
