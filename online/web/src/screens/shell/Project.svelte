<script lang="ts">
  import { glyphColors } from '../../lib/colors'
  import { workspacePath } from '../../lib/route'
  import { levelName } from '../../lib/state/access'
  import { level } from '../../lib/state/query'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import { pathOf, type Tab } from '../../lib/view'
  import Icon from '../../parts/Icon.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    tab: Tab
    slug: string
  }

  let { snap, project, tab, slug }: Props = $props()
  const mine = $derived(levelName(level(snap, project.id)))
  const TABS: [Tab, string][] = [
    ['board', 'Board'],
    ['archive', 'Archive'],
    ['labels', 'Labels and modules'],
  ]
</script>

<div class="head" style:background="linear-gradient(90deg,{glyphColors(project)[0]}18,transparent 60%)">
  <ProjectGlyph {project} size={26} />
  <h1 dir="auto">{project.name}</h1>
  <span class="mono faint">{project.key}</span>
  {#if project.visibility === 'private'}
    <span class="chip"><Icon name="lock" /> Private</span>
  {:else}
    <span class="chip">Open to all members</span>
  {/if}
  {#if project.archived_at !== null}<span class="chip">Archived: read-only</span>{/if}
  <span class={['role', mine]} title="Your access">You can {mine}</span>
  <span class="sp"></span>
  <nav class="tabs" aria-label="Project">
    {#each TABS as [to, title] (to)}
      <a
        class={[to === tab && 'on']}
        href={workspacePath(slug, ...pathOf({ kind: 'project', key: project.key, tab: to }))}
        aria-current={to === tab ? 'page' : undefined}>{title}</a
      >
    {/each}
  </nav>
</div>
<div class="body">
  <div class="pad"><p class="note">The board, the archive and the labels and modules come in the next steps.</p></div>
</div>
