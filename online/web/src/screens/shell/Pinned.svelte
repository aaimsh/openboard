<script lang="ts">
  import { tick } from 'svelte'
  import { on } from 'svelte/events'
  import { filters } from '../../lib/filters.svelte'
  import { DRAG_NOTE, made, movablePins, NOTHING_PINNED, pinTitle } from '../../lib/pinned'
  import { lineOn, stepAnchors, type Anchors } from '../../lib/reorder'
  import { RowDrag } from '../../lib/reorder.svelte'
  import { inAppTarget, workspacePath } from '../../lib/route'
  import { shellContext } from '../../lib/shell-context'
  import { pinnedByProject } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import type { ModuleRecord } from '../../lib/types/ModuleRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import { pathOf } from '../../lib/view'
  import Icon from '../../parts/Icon.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'
  import TaskRow from '../../parts/TaskRow.svelte'

  interface Props {
    snap: Snapshot
    /** Where this browser is, for what is overdue. */
    today: string
    slug: string
    /** Changes can be made now: pins move and go. */
    live: boolean
  }

  let { snap, today, slug, live }: Props = $props()
  const shell = shellContext()
  const id = $props.id()
  const groups = $derived(pinnedByProject(snap))
  const offline = $derived(live ? undefined : REFUSALS.offline)

  function board(key: string): string {
    return workspacePath(slug, ...pathOf({ kind: 'project', key, tab: 'board' }))
  }

  /** A project's pins that can move, in their order. */
  function ids(project: string): readonly string[] {
    return movablePins(groups.find((g) => g.project.id === project)?.pins ?? [])
  }

  function move(pin: string, anchors: Anchors): boolean {
    return shell.change({ type: 'MovePin', pin_id: pin, after: anchors.after, before: anchors.before })
  }

  let padEl = $state<HTMLElement | null>(null)
  let liftedEl = $state<HTMLElement | null>(null)
  const drag = new RowDrag({ ids, move: (_, pin, anchors) => void move(pin, anchors), lifted: () => liftedEl })

  // A finger dragging a pin mustn't scroll the page; the browser asks before the touch starts.
  $effect(() => (padEl === null ? undefined : on(padEl, 'touchmove', drag.touchMove, { passive: false })))
  $effect(() => () => drag.destroy())
  // The drag ends, nothing moved, when changes can't be made any more.
  $effect(() => {
    if (!live) drag.cancel()
  })

  /** Alt+Up and Alt+Down move the pin whose row has the keyboard a place among its project's pins;
   * the keyboard stays with it. */
  async function step(e: KeyboardEvent, project: string, pin: string) {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
    if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return
    e.preventDefault()
    const anchors = stepAnchors(ids(project), pin, e.key === 'ArrowUp' ? -1 : 1)
    const had = document.activeElement
    if (anchors === null || !move(pin, anchors)) return
    await tick()
    if (had instanceof HTMLElement && had.isConnected && document.activeElement !== had) had.focus()
  }

  /** A module's row opens its project's board filtered by it (M6's), when the page follows the
   * click here. */
  function filtered(e: MouseEvent, m: ModuleRecord) {
    const link = e.currentTarget as HTMLAnchorElement
    if (inAppTarget(e, { href: link.href, target: link.target, download: false }, location.origin) !== null) {
      filters.set(m.project_id, { module: m.id })
    }
  }
</script>

<!-- Pinned (the prototype's page, by project as M6's): each project's pins under its name, which
     opens its board, in the workspace's order of projects. A pin dragged among its project's pins,
     or moved with Alt+Up and Alt+Down, moves there for this person; Unpin takes it away. -->
<div class="head">
  <h1>Pinned</h1>
  <span class="muted">Pins are yours alone. Anyone who can view a project can pin from it.</span>
</div>
<div class="body">
  <div class="pad" bind:this={padEl}>
    {#each groups as g (g.project.id)}
      {@const list = g.project.id}
      {@const hint = drag.lifted?.list === list ? drag.hint : null}
      <section class="pgroup" aria-labelledby="{id}-{list}">
        <h2 id="{id}-{list}">
          <a class="li" href={board(g.project.key)}>
            <ProjectGlyph project={g.project} />
            <span class="t line" dir="auto">{g.project.name}</span>
            {#if g.project.archived_at !== null}<span class="note">archived</span>{/if}
          </a>
        </h2>
        <ul class="mlist">
          {#each g.pins as p (p.pin.id)}
            {@const title = pinTitle(p)}
            {@const line = lineOn(hint, p.pin.id)}
            {@const movable = live && made(p)}
            <!-- The row's link and button take the keyboard; Alt+Up and Alt+Down from them move it. -->
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
            <li
              data-row={p.pin.id}
              data-drag={movable ? '' : undefined}
              class={[drag.lifted?.id === p.pin.id && 'away']}
              aria-keyshortcuts={movable ? 'Alt+ArrowUp Alt+ArrowDown' : undefined}
              onpointerdown={movable ? (e) => drag.down(e, list, p.pin.id, title) : undefined}
              onkeydown={(e) => step(e, list, p.pin.id)}
            >
              {#if line !== null}<i class={['dropline', line]}></i>{/if}
              {#if p.kind === 'task'}
                <TaskRow {snap} task={p.task} {today} held />
              {:else}
                {@render moduleRow(p.module, g.project.key)}
              {/if}
              <button
                type="button"
                class="btn s"
                disabled={!live || !made(p)}
                title={offline}
                aria-label="Unpin {title}"
                onclick={() => shell.change({ type: 'Unpin', pin_id: p.pin.id })}>Unpin</button
              >
            </li>
          {/each}
        </ul>
      </section>
    {:else}
      <div class="empty">{NOTHING_PINNED}</div>
    {/each}
    {#if groups.length > 0 && live}<p class="note">{DRAG_NOTE}</p>{/if}
  </div>
</div>
{#if drag.lifted !== null}
  <div class="lifted" bind:this={liftedEl} style:width="{drag.lifted.width}px" aria-hidden="true">
    <div class="lrow"><span class="t line" dir="auto">{drag.lifted.title}</span></div>
  </div>
{/if}

<!-- A pinned module (the prototype's row): its project's board, filtered by it. -->
{#snippet moduleRow(m: ModuleRecord, key: string)}
  <a class="li" href={board(key)} draggable="false" onclick={(e) => filtered(e, m)}>
    <Icon name="folder" />
    <span class="t">Module: <bdi>{m.name}</bdi></span>
    <span class="cnt">{key}</span>
  </a>
{/snippet}
