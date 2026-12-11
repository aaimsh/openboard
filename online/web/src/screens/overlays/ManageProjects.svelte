<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { on } from 'svelte/events'
  import { managesProject, MOVE_NOTE, NO_ARCHIVED, NO_PROJECTS } from '../../lib/manage-projects'
  import { lineOn, stepAnchors, type Anchors } from '../../lib/reorder'
  import { RowDrag } from '../../lib/reorder.svelte'
  import type { Op } from '../../lib/state/ops'
  import { projects } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Icon from '../../parts/Icon.svelte'
  import Overlay from '../../parts/Overlay.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'

  interface Props {
    snap: Snapshot
    /** Changes can be made now. */
    live: boolean
    /** The project whose Delete question this came back from, if any: its trash button takes the
     * keyboard, while it is there. */
    back?: string
    change: (op: Op) => boolean
    /** A project's trash button: the shell asks first. */
    ondelete: (project: string) => void
    onclose: () => void
  }

  let { snap, live, back, change, ondelete, onclose }: Props = $props()
  const id = $props.id()
  const [active, archived] = $derived(projects(snap))
  /** Whether the person moves the active projects now. (Guests, who don't share their order, don't
   * have this dialog: the shell closes it.) */
  const movable = $derived(live)
  const offline = $derived(live ? undefined : REFUSALS.offline)
  const first = untrack(() =>
    back !== undefined && Object.hasOwn(snap.projects, back) && managesProject(snap, back)
      ? `[data-delete="${back}"]`
      : ':is([data-row][tabindex], button:enabled)',
  )

  function ids(): readonly string[] {
    return movable ? active.map((p) => p.id) : []
  }

  function move(project: string, anchors: Anchors): boolean {
    return change({ type: 'MoveProject', id: project, after: anchors.after, before: anchors.before })
  }

  let listEl = $state<HTMLElement | null>(null)
  let liftedEl = $state<HTMLElement | null>(null)
  const drag = new RowDrag({ ids, move: (_, project, anchors) => void move(project, anchors), lifted: () => liftedEl })

  // A finger dragging a project mustn't scroll the list; the browser asks before the touch starts.
  $effect(() => (listEl === null ? undefined : on(listEl, 'touchmove', drag.touchMove, { passive: false })))
  $effect(() => () => drag.destroy())
  // The drag ends, nothing moved, when the order can't be changed any more.
  $effect(() => {
    if (!movable) drag.cancel()
  })

  /** Alt+Up and Alt+Down move the project whose row has the keyboard a place; the keyboard stays
   * with it. */
  async function step(e: KeyboardEvent, project: string) {
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return
    if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return
    e.preventDefault()
    const anchors = stepAnchors(ids(), project, e.key === 'ArrowUp' ? -1 : 1)
    const had = document.activeElement
    if (anchors === null || !move(project, anchors)) return
    await tick()
    if (had instanceof HTMLElement && had.isConnected && document.activeElement !== had) had.focus()
  }

  /** Archives a project, or restores it: its row moves to the other list, and the keyboard goes
   * with it, to the button that undoes it. */
  async function toggle(p: ProjectRecord) {
    const had = document.activeElement
    if (!change({ type: p.archived_at === null ? 'ArchiveProject' : 'UnarchiveProject', id: p.id })) return
    await tick()
    if (had instanceof HTMLElement && !had.isConnected) {
      document.querySelector<HTMLElement>(`[data-toggle="${p.id}"]`)?.focus()
    }
  }
</script>

<!-- Manage Projects (M6's sheet): every project the person can see, the active ones first. Anyone
     but a guest drags the active ones into a new order, or moves one with Alt+Up and Alt+Down; the
     order is the workspace's. Each project's managers archive, restore and delete it (asked
     first). -->
<Overlay {onclose} {first}>
  {#snippet heading()}Manage Projects{/snippet}
  <div class="manage" bind:this={listEl}>
    <h3 id="{id}-active">Active</h3>
    {#if active.length === 0}<p class="note">{NO_PROJECTS}</p>{/if}
    <ul class="mlist" aria-labelledby="{id}-active">
      {#each active as p (p.id)}
        {@const line = lineOn(drag.hint, p.id)}
        <!-- The row takes the keyboard to move it, as the pointer drags it. -->
        <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
        <li
          data-row={p.id}
          data-drag={movable ? '' : undefined}
          tabindex={movable ? 0 : undefined}
          class={[drag.lifted?.id === p.id && 'away']}
          aria-keyshortcuts={movable ? 'Alt+ArrowUp Alt+ArrowDown' : undefined}
          onpointerdown={movable ? (e) => drag.down(e, 'projects', p.id, p.name) : undefined}
          onkeydown={(e) => step(e, p.id)}
        >
          {#if line !== null}<i class={['dropline', line]}></i>{/if}
          {@render row(p)}
        </li>
      {/each}
    </ul>
    <h3 id="{id}-archived">Archived</h3>
    {#if archived.length === 0}<p class="note">{NO_ARCHIVED}</p>{/if}
    <ul class="mlist" aria-labelledby="{id}-archived">
      {#each archived as p (p.id)}
        <li class="gone">{@render row(p)}</li>
      {/each}
    </ul>
  </div>
  {#snippet footer()}
    <p class="note">{live ? MOVE_NOTE : REFUSALS.offline}</p>
    <button type="button" class="btn p" onclick={onclose}>Done</button>
  {/snippet}
</Overlay>
{#if drag.lifted !== null}
  <div class="lifted" bind:this={liftedEl} style:width="{drag.lifted.width}px" aria-hidden="true">
    <div class="lrow"><span class="t line" dir="auto">{drag.lifted.title}</span></div>
  </div>
{/if}

<!-- A project's icon, name and key, and for its managers Archive or Restore and Delete. -->
{#snippet row(p: ProjectRecord)}
  <span class="who">
    <ProjectGlyph project={p} size={22} />
    <span class="names">
      <span class="t line" dir="auto">{p.name}</span>
      <span class="cnt">{p.key}</span>
    </span>
  </span>
  {#if managesProject(snap, p.id)}
    {@const restore = p.archived_at !== null}
    <button
      type="button"
      class="btn s"
      data-toggle={p.id}
      disabled={!live}
      title={offline}
      aria-label="{restore ? 'Restore' : 'Archive'} {p.name}"
      onclick={() => toggle(p)}>{restore ? 'Restore' : 'Archive'}</button
    >
    <button
      type="button"
      class="x del"
      data-delete={p.id}
      disabled={!live}
      title={offline ?? 'Delete…'}
      aria-label="Delete {p.name}…"
      onclick={() => ondelete(p.id)}><Icon name="trash" /></button
    >
  {/if}
{/snippet}
