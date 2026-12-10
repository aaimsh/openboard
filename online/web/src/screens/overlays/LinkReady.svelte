<script lang="ts">
  import { copyText, COPIED, COPY_REFUSED } from '../../lib/clipboard'
  import { toasts } from '../../lib/toasts'
  import Icon from '../../parts/Icon.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    /** Whose password the reset link sets. */
    name: string
    link: string
    onclose: () => void
  }

  let { name, link, onclose }: Props = $props()

  async function copy() {
    toasts.show((await copyText(link)) ? COPIED : COPY_REFUSED)
  }
</script>

<!-- A new reset link (the prototype's reset-made, with M3's Done and last sentence): the server
     keeps only its hash, so this is the one time it is shown. -->
<Overlay {onclose}>
  {#snippet heading()}Reset link for <bdi>{name}</bdi>{/snippet}
  <div class="box mono link" dir="ltr">{link}</div>
  <p class="note">
    Works once, for 24 hours. Give it to <bdi>{name}</bdi> yourself. This is the only time the link is shown.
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
