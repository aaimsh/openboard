<script lang="ts">
  import { named } from '../lib/colors'
  import { initials } from '../lib/state/query'

  interface Props {
    name: string
    /** As the server stores it: a name (`blue`) or `#RRGGBB`. */
    color: string
    /** The bigger one (prototype `.av.l`), as on the invite. */
    large?: boolean
    /** A deactivated person, in gray. */
    off?: boolean
    /** The name is written next to it, so a screen reader skips it. Alone, it says the name. */
    beside?: boolean
  }

  let { name, color, large = false, off = false, beside = false }: Props = $props()
  const label = $derived(off ? `${name} (deactivated)` : name)
</script>

<span
  class={['av', large && 'l', off && 'off']}
  style:background={named(color)}
  title={label}
  role={beside ? undefined : 'img'}
  aria-label={beside ? undefined : label}
  aria-hidden={beside ? 'true' : undefined}
  dir="auto">{initials(name)}</span
>
