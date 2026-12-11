<script lang="ts">
  import { action } from '../../../lib/actions'
  import { ariaShortcuts, IS_MAC, shortcutText } from '../../../lib/keys'
  import { cannotCreate, pageRows } from '../../../lib/page'
  import { workspacePath } from '../../../lib/route'
  import { shellContext } from '../../../lib/shell-context'
  import { REFUSALS } from '../../../lib/state/store'
  import type { ProjectRecord } from '../../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import { pathOf } from '../../../lib/view'
  import Icon from '../../../parts/Icon.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    slug: string
    /** Whether the connection is live: pages are made only then. */
    live: boolean
  }

  let { snap, project, slug, live }: Props = $props()
  const { pages } = shellContext()
  const rows = $derived(pageRows(snap, project.id))
  const id = $props.id()
  // New page makes one here: New Page's keys do the same on this tab.
  const why = $derived(cannotCreate(snap, project.id))
  const newKeys = action('new-page').keys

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
    <div class="row top">
      <p class="note" id="{id}-about">Project pages follow the project's access: viewers read, editors edit.</p>
      <button
        type="button"
        class="btn"
        disabled={why !== null || !live}
        title={why ?? (live ? `New page (${shortcutText(newKeys[0]!, IS_MAC).join(' ')})` : REFUSALS.offline)}
        aria-keyshortcuts={why === null ? ariaShortcuts(newKeys, IS_MAC) : undefined}
        onclick={() => pages.newPage(project.id)}><Icon name="plus" /> New page</button
      >
    </div>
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
              <span class="t line" dir="auto">{d.title}</span>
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
  .top {
    margin-bottom: 10px;
  }
  .top .note {
    flex: 1;
    margin: 0;
  }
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
