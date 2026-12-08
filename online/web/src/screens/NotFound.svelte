<script lang="ts">
  import type { Back } from '../lib/auth'
  import AuthCard from '../parts/AuthCard.svelte'

  interface Props {
    back: Back
  }

  let { back }: Props = $props()
</script>

<AuthCard {back}>
  <h1>Not found</h1>
  <p class="muted">This doesn't exist, or you don't have access.</p>
</AuthCard>
