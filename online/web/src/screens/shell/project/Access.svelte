<script lang="ts">
  import { tick } from 'svelte'
  import {
    ADD_NOTE,
    ADD_ROLES,
    addOp,
    newAddChoice,
    offered,
    personIn,
    READ_ONLY_NOTE,
    ROW_ROLES,
    VISIBILITY,
    VISIBILITY_NOTE,
  } from '../../../lib/project-access'
  import { shellContext } from '../../../lib/shell-context'
  import { Level, levelName } from '../../../lib/state/access'
  import { accessRows, addable, level, WHY_TEXT } from '../../../lib/state/query'
  import { REFUSALS } from '../../../lib/state/store'
  import { toasts } from '../../../lib/toasts'
  import type { PersonRecord } from '../../../lib/types/PersonRecord'
  import type { ProjectRecord } from '../../../lib/types/ProjectRecord'
  import type { ProjectRole } from '../../../lib/types/ProjectRole'
  import type { Snapshot } from '../../../lib/types/Snapshot'
  import type { Visibility } from '../../../lib/types/Visibility'
  import Avatar from '../../../parts/Avatar.svelte'
  import Icon from '../../../parts/Icon.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    /** Changes can be made: the page is live. */
    live: boolean
  }

  let { snap, project, live }: Props = $props()
  const shell = shellContext()
  const id = $props.id()
  const manager = $derived(level(snap, project.id) >= Level.Manage)
  const can = $derived(manager && live)
  // Why a manager's controls are off while the page is offline.
  const offline = $derived(manager && !live ? REFUSALS.offline : undefined)
  const rows = $derived(accessRows(snap, project.id))
  const people = $derived(addable(snap, project.id))
  const archived = $derived(project.archived_at !== null)
  // The add row's choice. The tab is made again for another project (Project.svelte), so it
  // starts over there.
  const choice = $state(newAddChoice())
  const picked = $derived(personIn(choice, snap, project.id))
  let group: HTMLElement
  let table: HTMLElement
  // The add row shows only to people who manage the project.
  let addButton = $state<HTMLButtonElement>()
  let addPerson = $state<HTMLElement>()

  /** Refused, the radios show what the project still is. */
  function setVisibility(visibility: Visibility) {
    if (!shell.change({ type: 'UpdateProject', id: project.id, patch: { visibility } })) {
      const current = group.querySelector<HTMLInputElement>(`input[value="${project.visibility}"]`)
      if (current !== null) current.checked = true
    }
  }

  /** A role chosen: the change, or the menu back as it was when it can't be made. */
  function setRole(e: Event & { currentTarget: HTMLSelectElement }, person: PersonRecord, current: ProjectRole) {
    const role = e.currentTarget.value as ProjectRole
    if (role === current) return
    if (!shell.change({ type: 'SetProjectMember', project_id: project.id, user: person.id, role })) {
      e.currentTarget.value = current
    }
  }

  /** The person stays in the list without a project role. The keyboard goes to the next Remove,
   * else the one before, else to the add row. */
  async function remove(e: Event & { currentTarget: HTMLElement }, person: PersonRecord) {
    const before = [...table.querySelectorAll<HTMLElement>('button.remove')].indexOf(e.currentTarget)
    if (!shell.change({ type: 'RemoveProjectMember', project_id: project.id, user: person.id })) return
    await tick()
    const buttons = table.querySelectorAll<HTMLElement>('button.remove')
    const next = buttons[Math.min(before, buttons.length - 1)]
    ;(next ?? addPerson)?.focus()
  }

  /** Adds the person shown with the role shown. The next person who can be added shows, and the
   * role stays; when nobody is left, the keyboard goes to the new row's role. */
  async function add() {
    const made = addOp(choice, snap, project.id)
    if (made === null || !shell.change(made.op)) return
    if (made.note !== null) toasts.show(made.note)
    choice.person = null
    await tick()
    if (addButton?.disabled === true) table.querySelector<HTMLElement>(`select[data-person="${made.op.user}"]`)?.focus()
  }
</script>

<!-- The prototype's access tab, with the desktop app's choices: the add row starts with the first
     person who can be added; managers archive the project here, last, and unarchive it again. -->
<div class="body">
  <div class="pad">
    <div class="box">
      <b id="{id}-visibility">Visibility</b>
      <div class="row choices" role="radiogroup" aria-labelledby="{id}-visibility" bind:this={group}>
        {#each VISIBILITY as { visibility, text } (visibility)}
          <label title={offline}
            ><input
              type="radio"
              name="{id}-visibility"
              value={visibility}
              checked={project.visibility === visibility}
              disabled={!can}
              onchange={() => setVisibility(visibility)}
            />
            {text}</label
          >
        {/each}
      </div>
      <p class="note">{VISIBILITY_NOTE}</p>
    </div>
    <h3 id="{id}-people">People and what they can do</h3>
    <table class="t" aria-labelledby="{id}-people" bind:this={table}>
      <thead>
        <tr><th>Person</th><th>Workspace role</th><th>Why</th><th>Project role</th><th>Result</th><td></td></tr>
      </thead>
      <tbody>
        {#each rows as { person, why, role, level: result } (person.id)}
          <tr class={[result === Level.None && 'none']}>
            <td class="who">
              <span class="row">
                <Avatar name={person.name} color={person.color} off={person.deactivated} beside />
                <span dir="auto">{person.name}</span>
              </span>
            </td>
            <td><span class={['role', person.role]}>{person.role}</span></td>
            <td class="muted">{WHY_TEXT[why]}</td>
            <td>
              {#if role !== null}
                <select
                  aria-label="Project role of {person.name}"
                  data-person={person.id}
                  title={offline}
                  value={role}
                  disabled={!can}
                  onchange={(e) => setRole(e, person, role)}
                >
                  {#each ROW_ROLES as r (r)}
                    <option value={r} disabled={r === 'manager' && person.role === 'guest'}>{r}</option>
                  {/each}
                </select>
              {/if}
            </td>
            <td><span class={['role', levelName(result)]}>{levelName(result)}</span></td>
            <td>
              {#if role !== null && manager}
                <button
                  type="button"
                  class="btn s d remove"
                  aria-label="Remove {person.name} from {project.name}"
                  title={offline}
                  disabled={!live}
                  onclick={(e) => remove(e, person)}>Remove</button
                >
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if manager}
      <div class="row add">
        <select
          class="in"
          aria-label="Person to add"
          title={offline}
          value={picked?.id ?? ''}
          disabled={!can || picked === undefined}
          onchange={(e) => (choice.person = e.currentTarget.value)}
          bind:this={addPerson}
        >
          {#each people as p (p.id)}<option value={p.id}>{offered(p)}</option>{:else}<option value=""
              >Nobody else to add</option
            >{/each}
        </select>
        <select class="in" aria-label="Role to add as" title={offline} disabled={!can} bind:value={choice.role}>
          {#each ADD_ROLES as r (r)}<option value={r}>{r}</option>{/each}
        </select>
        <button
          type="button"
          class="btn"
          title={offline}
          disabled={!can || picked === undefined}
          onclick={add}
          bind:this={addButton}>Add to project</button
        >
      </div>
      <p class="note">{ADD_NOTE}</p>
      <div class="row archive">
        <!-- One button that turns into the other, so the keyboard stays on it. -->
        <button
          type="button"
          class="btn"
          title={offline}
          disabled={!live}
          onclick={() => shell.change({ type: archived ? 'UnarchiveProject' : 'ArchiveProject', id: project.id })}
          ><Icon name="archive" /> {archived ? 'Unarchive project' : 'Archive project'}</button
        >
      </div>
    {:else}
      <p class="note">{READ_ONLY_NOTE}</p>
    {/if}
  </div>
</div>

<style>
  .choices {
    margin-top: 6px;
  }
  /* The initials and the name stay on one line, the name whole: a long list elsewhere in the row wraps
     instead (the prototype's row wraps, which puts the name under the initials). */
  .who .row {
    flex-wrap: nowrap;
    white-space: nowrap;
  }
  h3 {
    margin: 18px 0 6px;
  }
  tr.none {
    opacity: 0.6;
  }
  .add {
    margin-top: 12px;
  }
  .add .in {
    width: auto;
  }
  .archive {
    margin-top: 18px;
  }
</style>
