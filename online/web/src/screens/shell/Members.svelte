<script lang="ts">
  import { ApiError } from '../../lib/api'
  import { memberRows, MEMBERS_NOTE, OWNER_LOCKED } from '../../lib/people'
  import { shellContext } from '../../lib/shell-context'
  import { resetLink, type MadeLink } from '../../lib/state/calls'
  import { activeCount } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import type { PersonRecord } from '../../lib/types/PersonRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import type { WorkspaceRole } from '../../lib/types/WorkspaceRole'
  import Avatar from '../../parts/Avatar.svelte'
  import Icon from '../../parts/Icon.svelte'

  let { snap, live }: { snap: Snapshot; live: boolean } = $props()
  const shell = shellContext()
  const rows = $derived(memberRows(snap))
  // Why the buttons are off while the page is offline.
  const offline = $derived(live ? undefined : REFUSALS.offline)
  // One reset link at a time: its dialog shows when the server answers.
  let resetting = $state(false)
  let invite: HTMLElement

  /** A role chosen: the change, or the menu back as it was when it can't be made. */
  function choose(e: Event & { currentTarget: HTMLSelectElement }, person: PersonRecord) {
    const role = e.currentTarget.value as WorkspaceRole
    if (role !== person.role && !shell.change({ type: 'SetRole', user: person.id, role })) {
      e.currentTarget.value = person.role
    }
  }

  /** The button is off until the server answers, so the dialog gives the keyboard back to it. */
  async function makeResetLink(person: PersonRecord, button: HTMLElement) {
    resetting = true
    try {
      const made = await shell.call<MadeLink>({ type: 'ResetLink', user: person.id })
      shell.open({ kind: 'reset-made', name: person.name, link: resetLink(location.origin, made.token) }, button)
    } catch (e) {
      toasts.show(e instanceof ApiError ? e.message : String(e))
    } finally {
      resetting = false
    }
  }
</script>

<div class="head">
  <h1>Members</h1>
  <span class="muted">{activeCount(snap)} active</span>
  <span class="sp"></span>
  <button type="button" class="btn p" bind:this={invite} onclick={() => shell.open({ kind: 'invite' }, invite)}
    ><Icon name="plus" /> Invite people</button
  >
</div>
<div class="body">
  <div class="pad">
    <table class="t">
      <thead>
        <tr><th>Person</th><th>Email</th><th>Role</th><th>Projects</th><th>Status</th><td></td></tr>
      </thead>
      <tbody>
        {#each rows as { person, locked, roles, projects } (person.id)}
          {@const off = person.deactivated}
          <tr>
            <td class="who">
              <span class="row">
                <Avatar name={person.name} color={person.color} {off} beside />
                <span dir="auto">{person.name}</span>
              </span>
            </td>
            <td class="muted" dir="ltr">{person.email}</td>
            <td>
              {#if locked}
                <span class={['role', person.role]}>{person.role}</span>
              {:else}
                <select
                  aria-label="Role of {person.name}"
                  title={offline}
                  value={person.role}
                  disabled={off || !live}
                  onchange={(e) => choose(e, person)}
                >
                  {#each roles as { role, enabled } (role)}
                    <option value={role} disabled={!enabled}>{role}</option>
                  {/each}
                </select>
              {/if}
            </td>
            <td class="muted">{projects}</td>
            <td>
              {#if off}
                <span class="role none">deactivated</span>
              {:else if shell.chat.online(person.id)}
                <span class="pres on" aria-hidden="true"></span> online
              {:else}
                <span class="muted">away</span>
              {/if}
            </td>
            <td class="acts">
              {#if locked}
                {#if person.role === 'owner'}<span class="faint">{OWNER_LOCKED}</span>{/if}
              {:else}
                <button
                  type="button"
                  class="btn s"
                  aria-label="Reset link for {person.name}"
                  title={offline}
                  disabled={off || !live || resetting}
                  onclick={(e) => makeResetLink(person, e.currentTarget)}>Reset link</button
                >
                <!-- One button that turns into the other, so the keyboard stays on it. -->
                <button
                  type="button"
                  class={['btn', 's', !off && 'd']}
                  aria-label="{off ? 'Reactivate' : 'Deactivate'} {person.name}"
                  title={offline}
                  disabled={!live}
                  onclick={() => shell.change({ type: off ? 'Reactivate' : 'Deactivate', user: person.id })}
                  >{off ? 'Reactivate' : 'Deactivate'}</button
                >
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="note">{MEMBERS_NOTE}</p>
  </div>
</div>

<style>
  .acts {
    white-space: nowrap;
  }
  /* The initials and the name stay on one line, the name whole: a long list elsewhere in the row wraps
     instead (the prototype's row wraps, which puts the name under the initials). */
  .who .row {
    flex-wrap: nowrap;
    white-space: nowrap;
  }
  /* The prototype's green mark, in the line of text. */
  .pres {
    display: inline-block;
  }
</style>
