<script lang="ts">
  import { tick } from 'svelte'
  import { inviteName, inviteRows, INVITES_NOTE } from '../../lib/invite'
  import { shellContext } from '../../lib/shell-context'
  import { REFUSALS } from '../../lib/state/store'
  import { timeAt } from '../../lib/state/time'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Icon from '../../parts/Icon.svelte'

  let { snap, live, now }: { snap: Snapshot; live: boolean; now: Date } = $props()
  const shell = shellContext()
  // A link that expires drops off the list as the clock passes it.
  const rows = $derived(inviteRows(snap, timeAt(now.getTime())))
  // Why the buttons are off while the page is offline.
  const offline = $derived(live ? undefined : REFUSALS.offline)
  let list: HTMLElement
  let invite: HTMLElement

  /** The row goes at once; the keyboard goes to the next row's Revoke, or the one before, or to
   * Invite people when none is left. */
  async function revoke(id: string, index: number) {
    if (!shell.change({ type: 'RevokeInvite', id })) return
    await tick()
    const buttons = list.querySelectorAll<HTMLElement>('button.revoke')
    ;(buttons[Math.min(index, buttons.length - 1)] ?? invite).focus()
  }
</script>

<div class="head">
  <h1>Invites</h1>
  <span class="muted">Links work without email. Share them yourself.</span>
  <span class="sp"></span>
  <button type="button" class="btn p" bind:this={invite} onclick={() => shell.open({ kind: 'invite' }, invite)}
    ><Icon name="plus" /> Invite people</button
  >
</div>
<div class="body">
  <div class="pad">
    <table class="t" bind:this={list}>
      <thead>
        <tr><th>Role</th><th>Projects</th><th>By</th><th>Expires</th><th>Uses</th><td></td></tr>
      </thead>
      <tbody>
        {#each rows as row, index (row.invite.id)}
          <tr>
            <td><span class="role {row.invite.role}">{row.invite.role}</span></td>
            <!-- "WEB viewer, DOC editor": each project's key, then its role in faint text. -->
            <td>
              {#each row.projects as { key, role }, i (key)}{i > 0 ? ', ' : ''}{key}
                <span class="faint">{role}</span>{:else}—{/each}
            </td>
            <td>
              {#if row.by === undefined}
                <i class="faint">None</i>
              {:else}
                <span dir="auto">{row.by.name}</span>
                {#if row.by.deactivated}<span class="faint">(deactivated)</span>{/if}
              {/if}
            </td>
            <td>{row.expires}</td>
            <td>{row.uses}</td>
            <td>
              <button
                type="button"
                class="btn s d revoke"
                aria-label="Revoke the {inviteName(row)}"
                title={offline}
                disabled={!live}
                onclick={() => revoke(row.invite.id, index)}>Revoke</button
              >
            </td>
          </tr>
        {:else}
          <tr><td colspan="6" class="muted">No open invites.</td></tr>
        {/each}
      </tbody>
    </table>
    <p class="note">{INVITES_NOTE}</p>
  </div>
</div>
