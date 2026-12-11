<script lang="ts">
  import { copyText, COPIED, COPY_REFUSED } from '../../lib/clipboard'
  import { toasts } from '../../lib/toasts'
  import { commands, readyNote, SIGN_IN_NOTE, WHERE_OB } from '../../lib/tokens'
  import type { MadeApiToken } from '../../lib/types/MadeApiToken'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    made: MadeApiToken
    now: Date
    onclose: () => void
  }

  let { made, now, onclose }: Props = $props()
  // `ob login` signs in to the server this page came from.
  const lines = commands(location.origin)

  async function copy(text: string) {
    toasts.show((await copyText(text)) ? COPIED : COPY_REFUSED)
  }
</script>

<!-- M7's new token, shown once (the server keeps only its hash), with the lines that sign `ob` in
     on the agent's computer and add it to Claude Code, and where `ob` comes from. -->
<Overlay {onclose}>
  {#snippet heading()}“<bdi>{made.token.name}</bdi>” is ready{/snippet}
  <p>{readyNote(made.token.scope, made.token.expires_at, now)}</p>
  <div class="box mono secret" dir="ltr">{made.secret}</div>
  <p>{SIGN_IN_NOTE}</p>
  <div class="box mono lines" dir="ltr">{lines}</div>
  <p class="note">{WHERE_OB}</p>
  {#snippet footer()}
    <button type="button" class="btn" onclick={() => copy(lines)}>Copy Commands</button>
    <button type="button" class="btn" onclick={onclose}>Done</button>
    <button type="button" class="btn p" onclick={() => copy(made.secret)}>Copy Token</button>
  {/snippet}
</Overlay>

<style>
  /* One click takes all of it, to copy by hand. */
  .secret {
    overflow-wrap: anywhere;
    user-select: all;
  }
  /* A line each; a long address wraps. */
  .lines {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
