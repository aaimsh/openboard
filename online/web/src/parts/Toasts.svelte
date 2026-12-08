<script lang="ts">
  import { toasts } from '../lib/toasts'

  let list = $state.raw(toasts.list)
  $effect(() => toasts.listen(() => (list = toasts.list)))
</script>

<!-- At the bottom corner, read out as they come; a click puts one away. -->
<div id="toasts" aria-live="polite">
  {#each list as toast (toast.id)}
    <button type="button" class="toast" title="Dismiss" onclick={() => toasts.dismiss(toast.id)}>{toast.text}</button>
  {/each}
</div>
