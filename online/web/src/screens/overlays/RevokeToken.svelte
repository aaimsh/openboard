<script lang="ts">
  import { ApiError } from '../../lib/api'
  import { shellContext } from '../../lib/shell-context'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import { REVOKE_NOTE, TOKEN_REVOKED } from '../../lib/tokens'
  import type { ApiTokenRecord } from '../../lib/types/ApiTokenRecord'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    token: ApiTokenRecord
    /** Changes can be made now. */
    live: boolean
    onclose: () => void
  }

  let { token, live, onclose }: Props = $props()
  const shell = shellContext()
  let error = $state('')
  const revoking = $derived(shell.tokens.revoking.includes(token.id))
  // Closed before the server answered: the token is revoked all the same, and a refusal comes as a
  // toast.
  let closed = false
  $effect(() => () => (closed = true))

  /** The dialog closes once the server has revoked it; a token already gone closes it too. */
  async function revoke() {
    if (revoking || !live) return
    error = ''
    try {
      if (await shell.tokens.revoke(token.id)) toasts.show(TOKEN_REVOKED)
      if (!closed) onclose()
    } catch (e) {
      const why = e instanceof ApiError ? e.message : String(e)
      if (closed) toasts.show(why)
      else error = why
    }
  }
</script>

<!-- Asked before a token stops working: an agent using it stops at once (M7 revoked without
     asking). -->
<Overlay {onclose}>
  {#snippet heading()}Revoke “<bdi>{token.name}</bdi>”?{/snippet}
  <p>{REVOKE_NOTE}</p>
  <div class="err" role="alert">{error}</div>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button
      type="button"
      class="btn d"
      disabled={revoking || !live}
      title={live ? undefined : REFUSALS.offline}
      onclick={revoke}>{revoking ? 'Revoking…' : 'Revoke Token'}</button
    >
  {/snippet}
</Overlay>
