<script lang="ts">
  import { pageRows } from '../../../lib/page'
  import { workspacePath } from '../../../lib/route'
  import { shellContext } from '../../../lib/shell-context'
  import type { ProjectRecord } from '../../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import { pathOf } from '../../../lib/view'
  import Icon from '../../../parts/Icon.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    slug: string
  }

  let { snap, project, slug }: Props = $props()
  const { pages } = shellContext()
  const rows = $derived(pageRows(snap, project.id))
  const id = $props.id()

  /** Who is editing a page now, by name. */
  function editing(doc: string): string | null {
    const lease = pages.lease(doc)
    if (lease === null) return null
    return (Object.hasOwn(snap.people, lease.user_id) ? snap.people[lease.user_id]?.name : undefined) ?? 'Someone'
  }
</script>

<!-- The prototype's Docs tab: the project's pages as a tree, each with who is editing it and its
     version; archived ones after them, dimmed (as the Mac app's). -->
<div class="body">
  <div class="pad">
    <p class="note" id="{id}-about">Project pages follow the project's access: viewers read, editors edit.</p>
    {#if rows.length === 0}
      <p class="empty">No pages yet.</p>
    {:else}
      <ul class="plain" aria-describedby="{id}-about" aria-label="Pages">
        {#each rows as [depth, d] (d.id)}
          {@const who = editing(d.id)}
          <li>
            <a
              class={['li', d.archived_at !== null && 'gone']}
              style:padding-inline-start="{4 + depth * 20}px"
              href={workspacePath(slug, ...pathOf({ kind: 'doc', id: d.id }))}
            >
              <Icon name="doc" />
              <span class="t" dir="auto">{d.title}</span>
              {#if d.archived_at !== null}<span class="cnt">archived</span>{/if}
              {#if who !== null}<span class="cnt who"><bdi>{who}</bdi> is editing</span>{/if}
              <span class="cnt">v{d.version}</span>
            </a>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  .gone {
    opacity: 0.6;
  }
  .who {
    max-width: 220px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
