<script lang="ts">
  import { leavingWords, type Leaving } from '../../lib/leaving'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    leaving: Leaving
    /** Every change has reached the server: only signing out waits. */
    saved: boolean
    /** The server is being told: it can't be stopped now. */
    going: boolean
    /** Sign Out Anyway. */
    onanyway: () => void
    /** Cancel, Stay or Escape: still signed in, nothing lost. */
    onclose: () => void
  }

  let { leaving, saved, going, onanyway, onclose }: Props = $props()
  const words = $derived(leavingWords(leaving, saved))
</script>

<!-- M7's: signing out waits while the last changes are on their way, and asks once they can't
     arrive. In the main bundle: it must show offline, when a chunk can't load. -->
<Overlay onclose={() => (going ? undefined : onclose())}>
  {#snippet heading()}{going ? 'Signing out…' : words.title}{/snippet}
  <p aria-live="polite">{words.text}</p>
  {#snippet footer()}
    <button type="button" class="btn" disabled={going} onclick={onclose}>{words.stay}</button>
    {#if words.anyway}
      <button type="button" class="btn d" disabled={going} onclick={onanyway}>Sign Out Anyway</button>
    {/if}
  {/snippet}
</Overlay>
