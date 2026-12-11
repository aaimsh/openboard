<script lang="ts">
  import { tick, untrack } from 'svelte'
  import {
    lastUsed,
    nameToSave,
    PASSWORD_CHANGED,
    PASSWORD_NOTE,
    passwordProblem,
    SESSION_ENDED,
  } from '../../lib/account'
  import { ApiError } from '../../lib/api'
  import { shellContext } from '../../lib/shell-context'
  import { me as meIn } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import { NO_TOKENS, tokenRow, TOKENS_NOTE } from '../../lib/tokens'
  import type { ApiTokenRecord } from '../../lib/types/ApiTokenRecord'
  import type { PersonRecord } from '../../lib/types/PersonRecord'
  import type { SessionInfo } from '../../lib/types/SessionInfo'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Avatar from '../../parts/Avatar.svelte'

  let { snap, live, now }: { snap: Snapshot; live: boolean; now: Date } = $props()
  const shell = shellContext()
  const id = $props.id()
  const me = $derived(meIn(snap) as PersonRecord)
  // Why the buttons are off while the page is offline.
  const offline = $derived(live ? undefined : REFUSALS.offline)

  // The name field starts with the name, and then holds what is typed.
  let name = $state(untrack(() => me.name))
  let nameError = $state('')
  let current = $state('')
  let next = $state('')
  let passwordError = $state('')
  let changing = $state(false)
  let changeButton: HTMLButtonElement
  let sessions = $state<SessionInfo[] | null>(null)
  let sessionsFailed = $state<string | null>(null)
  // Sessions whose ending is on its way.
  let ending = $state<string[]>([])
  let table = $state<HTMLElement>()
  let sessionsHeading: HTMLElement
  // The person's API tokens (M7's), read again each time the screen opens.
  const tokens = shell.tokens
  const tokenRows = $derived(tokens.list?.map((t) => tokenRow(t, now)) ?? null)
  let newToken: HTMLButtonElement
  let tokenTable = $state<HTMLElement>()
  let tokensHeading: HTMLElement

  function message(e: unknown): string {
    return e instanceof ApiError ? e.message : String(e)
  }

  /** The field then shows the name as it is saved, trimmed. */
  function saveName(e: SubmitEvent) {
    e.preventDefault()
    const save = nameToSave(name, me.name)
    nameError = save !== null && 'problem' in save ? save.problem : ''
    if (save !== null && 'name' in save && shell.change({ type: 'Rename', name: save.name })) name = save.name
  }

  /** The browsers signed in as the person, read each time the screen opens and after a password
   * change. */
  async function readSessions() {
    try {
      sessions = await shell.call<SessionInfo[]>({ type: 'Sessions' })
      sessionsFailed = null
    } catch (e) {
      sessionsFailed = message(e)
    }
  }

  /** The other sessions end on the server; the list is read again. The button is off until the
   * answer comes, and then the keyboard goes back to it. */
  async function changePassword(e: SubmitEvent) {
    e.preventDefault()
    if (changing) return
    const problem = passwordProblem(current, next)
    passwordError = problem ?? ''
    if (problem !== null) return
    changing = true
    try {
      await shell.call({ type: 'ChangePassword', current, new: next })
      current = ''
      next = ''
      toasts.show(PASSWORD_CHANGED)
      void readSessions()
    } catch (e) {
      passwordError = message(e)
    } finally {
      changing = false
    }
    await tick()
    if (document.activeElement === document.body || document.activeElement === null) changeButton.focus()
  }

  /** That browser is signed out at its next request. The keyboard goes to the next Sign out, else
   * the one before, else to the Sessions heading. */
  async function endSession(session: SessionInfo) {
    const buttons = () => [...(table?.querySelectorAll<HTMLElement>('button.end') ?? [])]
    const index = buttons().findIndex((b) => b.dataset.session === session.id)
    ending = [...ending, session.id]
    try {
      await shell.call({ type: 'EndSession', id: session.id })
      sessions = sessions?.filter((s) => s.id !== session.id) ?? null
      toasts.show(SESSION_ENDED)
    } catch (e) {
      toasts.show(message(e))
    } finally {
      ending = ending.filter((s) => s !== session.id)
    }
    await tick()
    const left = buttons()
    const stays = left.find((b) => b.dataset.session === session.id)
    ;(stays ?? left[Math.min(index, left.length - 1)] ?? sessionsHeading).focus()
  }

  /** Revoke asks first. Once the token is revoked, the keyboard goes to the next Revoke, or the one
   * before, or to the API Tokens heading. */
  function revokeToken(token: ApiTokenRecord, button: HTMLElement) {
    const buttons = [...(tokenTable?.querySelectorAll<HTMLElement>('button.revoke') ?? [])]
    const index = buttons.indexOf(button)
    const next = buttons[index + 1] ?? buttons[index - 1] ?? tokensHeading
    shell.open({ kind: 'revoke-token', token }, next)
  }

  untrack(() => {
    void readSessions()
    void tokens.read()
  })
</script>

<!-- The prototype's Account, with M3's choices: the password checked before it is sent, the
     server's reason shown under it, and the sessions read from the server; and M7's API Tokens. -->
<div class="head"><h1>Account</h1></div>
<div class="body">
  <div class="pad account">
    <div class="row">
      <Avatar name={me.name} color={me.color} large beside />
      <div>
        <b dir="auto">{me.name}</b>
        <div class="muted"><bdi>{me.email}</bdi> · {me.role}</div>
      </div>
    </div>
    <form onsubmit={saveName} oninput={() => (nameError = '')}>
      <label class="f" for="{id}-name">Name</label>
      <input class="in" id="{id}-name" dir="auto" autocomplete="name" bind:value={name} />
      <div class="err" role="alert">{nameError}</div>
      <button class="btn" disabled={!live} title={offline}>Save</button>
    </form>
    <h3>Password</h3>
    <form onsubmit={changePassword} oninput={() => (passwordError = '')}>
      <input
        class="in"
        type="password"
        placeholder="Current password"
        aria-label="Current password"
        autocomplete="current-password"
        bind:value={current}
      />
      <input
        class="in"
        type="password"
        placeholder="New password (10+ characters)"
        aria-label="New password"
        autocomplete="new-password"
        bind:value={next}
      />
      <div class="err" role="alert">{passwordError}</div>
      <button class="btn" disabled={changing || !live} title={offline} bind:this={changeButton}
        >{changing ? 'Changing…' : 'Change password'}</button
      >
    </form>
    <p class="note">{PASSWORD_NOTE}</p>
    <h3 id="{id}-sessions" tabindex="-1" bind:this={sessionsHeading}>Sessions</h3>
    {#if sessions === null}
      {#if sessionsFailed === null}
        <p class="muted">Loading…</p>
      {:else}
        <div class="row">
          <span class="err" role="alert">{sessionsFailed}</span>
          <button type="button" class="btn s" onclick={readSessions}>Try again</button>
        </div>
      {/if}
    {:else}
      <table class="t" aria-labelledby="{id}-sessions" bind:this={table}>
        <tbody>
          {#each sessions as session (session.id)}
            <tr>
              <td dir="auto">{session.label}</td>
              <td class="muted">{lastUsed(session, now)}</td>
              <td>
                {#if session.current}
                  <span class="muted">This browser</span>
                {:else}
                  <button
                    type="button"
                    class="btn s d end"
                    data-session={session.id}
                    aria-label="Sign out {session.label}, last used {lastUsed(session, now)}"
                    title={offline}
                    disabled={!live || ending.includes(session.id)}
                    onclick={() => endSession(session)}>Sign out</button
                  >
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
    <div class="tokens-head">
      <h3 id="{id}-tokens" tabindex="-1" bind:this={tokensHeading}>API Tokens</h3>
      <button
        type="button"
        class="btn s"
        disabled={!live}
        title={offline}
        bind:this={newToken}
        onclick={() => shell.open({ kind: 'new-token' }, newToken)}>New API Token…</button
      >
    </div>
    <p class="note">{TOKENS_NOTE}</p>
    {#if tokens.failed !== null}
      <div class="row">
        <span class="err" role="alert">{tokens.failed}</span>
        <button type="button" class="btn s" onclick={() => tokens.read()}>Try again</button>
      </div>
    {/if}
    {#if tokenRows === null}
      {#if tokens.failed === null}<p class="muted">Loading…</p>{/if}
    {:else if tokenRows.length === 0}
      <p class="muted">{NO_TOKENS}</p>
    {:else}
      <table class="t tokens" aria-labelledby="{id}-tokens" bind:this={tokenTable}>
        <thead>
          <tr><th>Token</th><th>Last used</th><th>Expires</th><td></td></tr>
        </thead>
        <tbody>
          {#each tokenRows as row (row.token.id)}
            {@const busy = tokens.revoking.includes(row.token.id)}
            <tr>
              <td>
                <div class="name"><bdi>{row.token.name}</bdi></div>
                <div class="muted about">{row.about}</div>
              </td>
              <td class="muted">{row.used}</td>
              <td class={[row.expired && 'expired', row.token.expires_at === null && 'muted']}>{row.expires}</td>
              <td>
                <button
                  type="button"
                  class="btn s d revoke"
                  aria-label="{busy ? 'Revoking' : 'Revoke'} {row.token.name}"
                  title={offline}
                  disabled={!live || busy}
                  onclick={(e) => revokeToken(row.token, e.currentTarget)}>{busy ? 'Revoking…' : 'Revoke'}</button
                >
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</div>

<style>
  .account {
    max-width: 560px;
  }
  form .in + .in {
    margin-top: 6px;
  }
  form .btn {
    margin-top: 8px;
  }
  h3 {
    margin: 24px 0 8px;
  }
  h3:focus {
    outline: none;
  }
  .row .err {
    margin: 0;
  }
  .tokens-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin: 24px 0 0;
  }
  .tokens-head h3 {
    margin: 0;
  }
  /* The name gets the room; what the token may do and when it was made go under it. */
  .tokens .name {
    overflow-wrap: anywhere;
  }
  .tokens .about {
    font-size: 12px;
  }
  .tokens th,
  .tokens td:nth-child(2),
  .tokens td:nth-child(3) {
    white-space: nowrap;
  }
  .expired {
    color: var(--red);
  }
</style>
