<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { ApiError } from '../../lib/api'
  import { actor, AUDIT_NOTE, auditCall, newAuditLog, withPage } from '../../lib/audit'
  import { ago, fullTime } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import { auditText } from '../../lib/state/calls'
  import type { AuditEntry } from '../../lib/types/AuditEntry'
  import type { Snapshot } from '../../lib/types/Snapshot'

  let { snap, now }: { snap: Snapshot; now: Date } = $props()
  const shell = shellContext()
  let log = $state(newAuditLog())
  let list: HTMLElement
  let retry = $state<HTMLElement>()

  /** Reads the newest rows, or the page before the oldest shown. Asked for by a button, the
   * keyboard goes to the first row read, so a screen reader goes on from there and Tab reaches
   * Show older again (to the last row when an empty page ends the log), or to Try again when the
   * page didn't come. */
  async function load(older: boolean, asked = true) {
    const call = auditCall(log, older)
    if (call === null) return
    const shown = log.rows.length
    log.loading = true
    log.failed = null
    try {
      log = withPage(log, call, await shell.call<AuditEntry[]>(call))
    } catch (e) {
      log.loading = false
      log.failed = e instanceof ApiError ? e.message : String(e)
    }
    if (!asked) return
    await tick()
    const rows = list.querySelectorAll<HTMLElement>('tbody tr[tabindex]')
    ;(log.failed === null ? (rows[shown] ?? rows[rows.length - 1]) : retry)?.focus()
  }

  // Read each time the screen opens.
  untrack(() => void load(false, false))
</script>

<!-- The prototype's audit log, read a page at a time as M3's was. -->
<div class="head">
  <h1>Audit log</h1>
  <span class="muted">{AUDIT_NOTE}</span>
</div>
<div class="body">
  <div class="pad">
    <table class="t" bind:this={list}>
      <thead>
        <tr><th>When</th><th>Who</th><th>What</th></tr>
      </thead>
      <tbody>
        {#each log.rows as row (row.id)}
          {@const who = actor(row, snap)}
          <tr tabindex="-1">
            <td class="muted when"><time datetime={row.at} title={fullTime(row.at)}>{ago(row.at, now)}</time></td>
            <td>
              {#if typeof who === 'string'}
                <span class="muted">{who}</span>
              {:else}
                <span dir="auto">{who.name}</span>
                {#if who.deactivated}<span class="faint">(deactivated)</span>{/if}
              {/if}
            </td>
            <td dir="auto">{auditText(row, snap)}</td>
          </tr>
        {:else}
          {#if log.failed === null}
            <tr><td colspan="3" class="muted">{log.loading ? 'Loading…' : 'Nothing yet.'}</td></tr>
          {/if}
        {/each}
      </tbody>
    </table>
    {#if log.failed !== null}
      <div class="row after">
        <span class="err" role="alert">{log.failed}</span>
        <button type="button" class="btn s" bind:this={retry} onclick={() => load(log.rows.length > 0)}
          >Try again</button
        >
      </div>
    {:else if log.more}
      <button type="button" class="btn after" disabled={log.loading} onclick={() => load(true)}
        >{log.loading ? 'Loading…' : 'Show older'}</button
      >
    {/if}
  </div>
</div>

<style>
  .when {
    white-space: nowrap;
  }
  tr:focus-visible {
    outline-offset: -2px;
  }
  .after {
    margin-top: 10px;
  }
  .after .err {
    margin: 0;
  }
</style>
