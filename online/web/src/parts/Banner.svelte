<script lang="ts">
  import { banner, secondsLeft } from '../lib/shell'
  import type { Conn } from '../lib/state/store'
  import Icon from './Icon.svelte'

  interface Props {
    conn: Conn
    /** Something is shown, which may be old now. */
    loaded: boolean
    /** When the session tries again, while offline. */
    retryAt: number | null
  }

  let { conn, loaded, retryAt }: Props = $props()
  let now = $state(Date.now())
  const text = $derived(banner(conn, loaded, retryAt === null ? null : secondsLeft(retryAt, now)))

  // The countdown: the clock moves only while it shows.
  $effect(() => {
    if (retryAt === null) return
    now = Date.now()
    const ticking = setInterval(() => (now = Date.now()), 250)
    return () => clearInterval(ticking)
  })
</script>

{#if text !== null}
  <div class="banner"><Icon name="off" />{text}</div>
{/if}
