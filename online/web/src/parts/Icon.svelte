<script lang="ts">
  import { PATHS, type IconName } from '../lib/icons'

  /** One of the app's icons by name, or a drawing of a screen's own (its path, on the same grid). */
  let { name, path }: { name: IconName; path?: undefined } | { name?: undefined; path: string } = $props()
</script>

<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d={path ?? PATHS[name!]} /></svg>
