<script lang="ts">
  import { IS_MAC, shortcutText } from '../lib/keys'

  /** A shortcut in `keys.ts`'s notation. */
  let { keys }: { keys: string } = $props()
</script>

<!-- Each press a key cap: ⌘K on a Mac, Ctrl+K elsewhere; G, H for two presses in a row. -->
<span class="keys">{#each shortcutText(keys, IS_MAC) as press, i (i)}<kbd class="kbd">{press}</kbd>{/each}</span>
