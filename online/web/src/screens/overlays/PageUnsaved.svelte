<script lang="ts">
  import { copyText, COPIED, COPY_REFUSED } from '../../lib/clipboard'
  import type { PageUnsaved } from '../../lib/overlay'
  import { toasts } from '../../lib/toasts'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    unsaved: PageUnsaved
    onclose: () => void
  }

  let { unsaved, onclose }: Props = $props()

  async function copy() {
    toasts.show((await copyText(unsaved.mine)) ? COPIED : COPY_REFUSED)
  }
</script>

<!-- Text typed in a page that couldn't be saved (M5's dialog), and why, so the person can copy it:
     nothing they typed is lost without them knowing. -->
<Overlay {onclose}>
  {#snippet heading()}Your change wasn't saved{/snippet}
  <p dir="auto">{unsaved.why}</p>
  <p class="note">Here is what you typed, so nothing is lost. Copy it before you close this.</p>
  <div class="box mine">{unsaved.mine}</div>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Done</button>
    <button type="button" class="btn p" onclick={copy}>Copy my text</button>
  {/snippet}
</Overlay>

<style>
  /* As typed: each line in its own direction, long ones wrapped, a long text scrolled. */
  .mine {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    unicode-bidi: plaintext;
    max-height: 360px;
    overflow: auto;
    font-size: 13px;
  }
</style>
