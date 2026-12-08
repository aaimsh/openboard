<script lang="ts">
  import { tick, type Snippet } from 'svelte'
  import { named } from '../../../lib/colors'
  import { newId } from '../../../lib/id'
  import { shellContext } from '../../../lib/shell-context'
  import { standInPinId, type Op } from '../../../lib/state/ops'
  import { labels, modules, pinOf } from '../../../lib/state/query'
  import { REFUSALS } from '../../../lib/state/store'
  import { requiredText } from '../../../lib/state/rules'
  import {
    deleteQuestion,
    newLabel,
    newModule,
    nextLabelColor,
    openIn,
    renameLabel,
    renameModule,
  } from '../../../lib/structure'
  import type { LabelRecord } from '../../../lib/types/LabelRecord'
  import type { ModuleRecord } from '../../../lib/types/ModuleRecord'
  import type { ProjectRecord } from '../../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../../lib/types/Snapshot'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    /** The person can edit the project... */
    canEdit: boolean
    /** ...and the page is live: changes can be made now. Pins too. */
    live: boolean
  }

  let { snap, project, canEdit, live }: Props = $props()
  const shell = shellContext()
  const id = $props.id()
  const editable = $derived(canEdit && live)
  const offline = $derived(live ? undefined : REFUSALS.offline)
  const projectLabels = $derived(labels(snap, project.id))
  const projectModules = $derived(modules(snap, project.id))

  // One name changes at a time (M2), in a field in place of the name; Return saves, Escape stops.
  let renaming = $state<{ id: string; name: string } | null>(null)
  let labelName = $state('')
  let moduleName = $state('')

  function change(op: Op | null): boolean {
    return op !== null && shell.change(op)
  }

  async function startRename(record: { id: string; name: string }) {
    renaming = { id: record.id, name: record.name }
    await tick()
    const field = document.getElementById(`${id}-rename`)
    if (field instanceof HTMLInputElement) field.select()
  }

  /** Stops renaming; the keyboard goes back to the Rename button. */
  async function stopRename(record: string) {
    renaming = null
    await tick()
    document.querySelector<HTMLElement>(`[data-rename="${record}"]`)?.focus()
  }

  function rename(e: SubmitEvent, kind: 'label' | 'module', record: string) {
    e.preventDefault()
    if (renaming === null || requiredText(renaming.name) === null) return
    const label = snap.labels[record]
    const module = snap.modules[record]
    const op =
      kind === 'label'
        ? label && renameLabel(label, renaming.name)
        : module && renameModule(module, renaming.name)
    // The same name sends nothing, and the field closes as after a save.
    if (op === undefined || op === null || change(op)) void stopRename(record)
  }

  function renameKey(e: KeyboardEvent, record: string) {
    if (e.key === 'Escape') {
      e.preventDefault()
      void stopRename(record)
    }
  }

  function add(e: SubmitEvent, kind: 'label' | 'module') {
    e.preventDefault()
    const made =
      kind === 'label' ? newLabel(snap, project.id, labelName, newId()) : newModule(project.id, moduleName, newId())
    if (!change(made)) return
    if (kind === 'label') labelName = ''
    else moduleName = ''
  }

  /** Deletes a label or module: at once when no work item uses it, else after a question. The
   * keyboard then goes to the next row's Rename button, the one before, or the field to add one. */
  function remove(e: MouseEvent, kind: 'label' | 'module', record: string) {
    const question = deleteQuestion(snap, kind, record)
    if (question === null) return
    const row = (e.currentTarget as HTMLElement).closest('li')
    const near = row?.nextElementSibling ?? row?.previousElementSibling
    const fallback =
      near?.querySelector<HTMLElement>('[data-rename]') ??
      row?.closest('section')?.querySelector<HTMLElement>('.add input') ??
      null
    if (question.uses > 0) {
      shell.open({ kind: 'delete', what: kind, id: record }, fallback)
      return
    }
    if (change(kind === 'label' ? { type: 'DeleteLabel', id: record } : { type: 'DeleteModule', id: record })) {
      void tick().then(() => fallback?.focus())
    }
  }

  function togglePin(m: ModuleRecord) {
    const pin = pinOf(snap, m.id)
    change(
      pin === undefined
        ? { type: 'Pin', project_id: m.project_id, kind: 'module', item_id: m.id }
        : { type: 'Unpin', pin_id: pin.id },
    )
  }
</script>

<!-- M2's Labels and modules tab: the project's labels and modules side by side, in the prototype's
     cards. Editors rename, delete and add; anyone who sees the project pins its modules. -->
<div class="body">
  <div class="pad">
    <div class="grid2">
      <section class="card2" aria-labelledby="{id}-labels">
        <h3 id="{id}-labels">Labels</h3>
        {#if canEdit}<p class="note">Click a label's dot to change its color.</p>{/if}
        {#if projectLabels.length === 0}
          <p class="note none">None yet.</p>
        {:else}
          <ul class="plain">
            {#each projectLabels as l (l.id)}
              <li class="srow">
                {#if canEdit}
                  <button
                    type="button"
                    class="dot"
                    style:background={named(l.color)}
                    disabled={!live}
                    aria-label="Color of {l.name}: {l.color}"
                    title={offline ?? 'Change the color'}
                    onclick={() => change({ type: 'UpdateLabel', id: l.id, name: l.name, color: nextLabelColor(l.color) })}
                  ></button>
                {:else}
                  <span class="dot" style:background={named(l.color)}></span>
                {/if}
                {@render nameOrField(l, 'label', null)}
              </li>
            {/each}
          </ul>
        {/if}
        {#if canEdit}{@render addForm('label')}{/if}
      </section>
      <section class="card2" aria-labelledby="{id}-modules">
        <h3 id="{id}-modules">Modules</h3>
        <p class="note">Group work items into modules; each item has at most one.</p>
        {#if projectModules.length === 0}
          <p class="note none">None yet.</p>
        {:else}
          <ul class="plain">
            {#each projectModules as m (m.id)}
              {@const pin = pinOf(snap, m.id)}
              <li class="srow">
                {@render nameOrField(m, 'module', moduleExtras)}
              </li>
              {#snippet moduleExtras()}
                <span class="note open">{openIn(snap, m.id)} open</span>
                <!-- Pins are each person's own: whoever sees the project pins its modules. A pin
                     the server hasn't made yet has no id there to take away. -->
                <button
                  type="button"
                  class="btn s"
                  disabled={!live || (pin !== undefined && pin.id === standInPinId(m.id))}
                  title={offline}
                  aria-label="{pin === undefined ? 'Pin' : 'Unpin'} {m.name}"
                  onclick={() => togglePin(m)}>{pin === undefined ? 'Pin' : 'Unpin'}</button
                >
              {/snippet}
            {/each}
          </ul>
        {/if}
        {#if canEdit}{@render addForm('module')}{/if}
      </section>
    </div>
  </div>
</div>

<!-- A label's or module's name, or the field renaming it, then what else its row shows, then its
     Rename and Delete buttons (or Save and Cancel). -->
{#snippet nameOrField(record: LabelRecord | ModuleRecord, kind: 'label' | 'module', extras: Snippet | null)}
  {#if canEdit && renaming !== null && renaming.id === record.id}
    <form class="rename" novalidate onsubmit={(e) => rename(e, kind, record.id)}>
      <input
        class="in"
        id="{id}-rename"
        dir="auto"
        aria-label="New name for the {kind} {record.name}"
        bind:value={renaming.name}
        onkeydown={(e) => renameKey(e, record.id)}
      />
      {@render extras?.()}
      <button class="btn s p" disabled={!editable || requiredText(renaming.name) === null}>Save</button>
      <button type="button" class="btn s" onclick={() => stopRename(record.id)}>Cancel</button>
    </form>
  {:else}
    <span class="t" dir="auto">{record.name}</span>
    {@render extras?.()}
    {#if canEdit}
      <button
        type="button"
        class="btn s"
        data-rename={record.id}
        disabled={!live}
        title={offline}
        aria-label="Rename {record.name}"
        onclick={() => startRename(record)}>Rename</button
      >
      <button
        type="button"
        class="btn s d"
        disabled={!live}
        title={offline}
        aria-label="Delete {record.name}"
        onclick={(e) => remove(e, kind, record.id)}>Delete</button
      >
    {/if}
  {/if}
{/snippet}

{#snippet addForm(kind: 'label' | 'module')}
  {@const value = kind === 'label' ? labelName : moduleName}
  <form class="add" novalidate onsubmit={(e) => add(e, kind)}>
    {#if kind === 'label'}
      <input class="in" dir="auto" placeholder="New label" aria-label="New label" disabled={!live} bind:value={labelName} />
    {:else}
      <input class="in" dir="auto" placeholder="New module" aria-label="New module" disabled={!live} bind:value={moduleName} />
    {/if}
    <button class="btn" disabled={!live || requiredText(value) === null} title={offline}>Add</button>
  </form>
{/snippet}

<style>
  .srow,
  .rename,
  .add {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .srow {
    min-height: 32px;
  }
  .rename {
    flex: 1;
    min-width: 0;
  }
  .add {
    margin-top: 8px;
  }
  .t {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    unicode-bidi: plaintext;
    text-align: match-parent;
  }
  .rename .in,
  .add .in {
    flex: 1;
    min-width: 0;
  }
  /* In a row, the field is as tall as the name it takes the place of. */
  .rename .in {
    padding: 2px 8px;
  }
  .dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    flex: none;
    border: 0;
    padding: 0;
  }
  button.dot:not(:disabled) {
    cursor: pointer;
  }
  .open {
    margin: 0;
    white-space: nowrap;
  }
  .none {
    padding: 4px 0;
  }
</style>
