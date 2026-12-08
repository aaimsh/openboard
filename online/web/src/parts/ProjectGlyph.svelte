<script lang="ts">
  import { glyphColors } from '../lib/colors'
  import type { ProjectRecord } from '../lib/types/ProjectRecord'

  let { project, size = 18 }: { project: ProjectRecord; size?: number } = $props()
  const [from, to] = $derived(glyphColors(project))
</script>

<!-- The project's key's first letter on its colors (the prototype's pglyph). -->
<span
  class="glyph"
  aria-hidden="true"
  style:width="{size}px"
  style:height="{size}px"
  style:font-size="{size / 2}px"
  style:background="linear-gradient(135deg,{from},{to})">{project.key.charAt(0)}</span
>
