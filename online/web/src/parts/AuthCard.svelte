<script lang="ts">
  import type { Snippet } from 'svelte'
  import type { Back } from '../lib/auth'

  interface Props {
    /** The link under the card: back to sign in, or to the workspace when signed in. */
    back?: Back
    children: Snippet
  }

  let { back, children }: Props = $props()
</script>

<!-- As the prototype: a card in the middle of the page, which scrolls when it is taller. -->
<main class="gate">
  <div class="auth">
    {@render children()}
    {#if back}
      <p class="note"><a href={back.href}>{back.label}</a></p>
    {/if}
  </div>
</main>
