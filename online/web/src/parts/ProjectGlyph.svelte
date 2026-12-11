<script lang="ts" module>
  import { Lazy } from '../lib/lazy.svelte'

  // The symbols' drawings come, as a chunk of their own, the first time a project whose icon is a
  // symbol shows: many have none, or an emoji.
  const drawings = new Lazy(() => import('../lib/drawings').then((m) => m.SYMBOL_DRAWINGS))
</script>

<script lang="ts">
  import { glyph, glyphColors } from '../lib/look'
  import { themePreview } from '../lib/theme-preview.svelte'
  import type { ProjectRecord } from '../lib/types/ProjectRecord'

  let { project, size = 18 }: { project: ProjectRecord; size?: number } = $props()
  // While the theme editor is open, its colors.
  const [from, to] = $derived(glyphColors(project, themePreview.themeOf(project)))
  const shown = $derived.by(() => {
    const first = glyph(project.icon, project.key, null)
    return first.kind === 'waiting' ? glyph(project.icon, project.key, drawings.get()) : first
  })
</script>

<!-- A project's tile on its colors (the prototype's pglyph): its icon as M6 draws it, a dot when it
     has none, or its key's first letter for a symbol with no drawing here. -->
<span
  class="glyph"
  aria-hidden="true"
  style:width="{size}px"
  style:height="{size}px"
  style:border-radius="{size * 0.28}px"
  style:font-size="{size * (shown.kind === 'emoji' ? 0.62 : 0.5)}px"
  style:background="linear-gradient(135deg,{from},{to})"
>
  {#if shown.kind === 'dot'}
    <i class="dot" style:width="{Math.max(size * 0.28, 4)}px" style:height="{Math.max(size * 0.28, 4)}px"></i>
  {:else if shown.kind === 'drawing'}
    <svg viewBox="0 0 24 24" style:width="{size * 0.62}px" style:height="{size * 0.62}px"><path d={shown.path} /></svg>
  {:else if shown.kind !== 'waiting'}
    {shown.text}
  {/if}
</span>

<style>
  .dot {
    border-radius: 50%;
    background: #fff;
  }
  svg {
    stroke: #fff;
    fill: none;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
