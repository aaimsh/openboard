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
  }

  let { name, color, large = false, off = false }: Props = $props()
</script>

<span
  class={['av', large && 'l', off && 'off']}
  style:background={named(color)}
  title={off ? `${name} (deactivated)` : name}
  dir="auto">{initials(name)}</span
>
