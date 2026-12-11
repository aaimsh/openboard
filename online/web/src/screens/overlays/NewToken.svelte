<script lang="ts">
  import { ApiError } from '../../lib/api'
  import { shellContext } from '../../lib/shell-context'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import {
    EXPIRES,
    EXPIRES_TITLES,
    NEW_TOKEN_NOTE,
    newTokenForm,
    SCOPE_TITLES,
    SCOPES,
    tokenCall,
  } from '../../lib/tokens'
  import Choices from '../../parts/Choices.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    /** Changes can be made now. */
    live: boolean
    onclose: () => void
  }

  let { live, onclose }: Props = $props()
  const id = $props.id()
  const shell = shellContext()
  let name = $state('')
  const form = $state(newTokenForm())
  let error = $state('')
  let creating = $state(false)
  let nameField: HTMLInputElement
  // Closed before the server answered: the token shows all the same (it is made, and its secret is
  // shown only once), and a refusal comes as a toast.
  let closed = false
  $effect(() => () => (closed = true))

  /** A name the server would refuse is refused here, and the name field gets the keyboard back. */
  async function create(e: SubmitEvent) {
    e.preventDefault()
    if (creating || !live) return
    const asked = tokenCall(form, name)
    if ('error' in asked) {
      error = asked.error
      nameField.focus()
      return
    }
    error = ''
    creating = true
    try {
      const made = await shell.tokens.make(asked.call)
      shell.open({ kind: 'token-made', made })
    } catch (e) {
      const why = e instanceof ApiError ? e.message : String(e)
      if (closed) toasts.show(why)
      else error = why
    } finally {
      creating = false
    }
  }
</script>

<!-- M7's New API Token: a name, what the token may do (read and change, or only read) and when it
     expires (30 days, 90 by default, a year, or never). -->
<Overlay {onclose}>
  {#snippet heading()}New API Token{/snippet}
  <p class="note">{NEW_TOKEN_NOTE}</p>
  <!-- A change clears the error: it may no longer be true. -->
  <form id="{id}-form" novalidate onsubmit={create} oninput={() => (error = '')} onchange={() => (error = '')}>
    <label class="f" for="{id}-name">Name</label>
    <input
      class="in"
      id="{id}-name"
      dir="auto"
      autocomplete="off"
      placeholder="Claude on my laptop"
      bind:value={name}
      bind:this={nameField}
    />
    <div class="f" id="{id}-scope">What it may do</div>
    <Choices
      name="{id}-scope"
      labelledby="{id}-scope"
      options={SCOPES}
      titles={SCOPE_TITLES}
      value={form.scope}
      onchange={(scope) => (form.scope = scope)}
      column
    />
    <div class="f" id="{id}-expires">Expires in</div>
    <Choices
      name="{id}-expires"
      labelledby="{id}-expires"
      options={EXPIRES}
      titles={EXPIRES_TITLES}
      value={form.expires}
      onchange={(expires) => (form.expires = expires)}
    />
    <div class="err" role="alert">{error}</div>
  </form>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn p" form="{id}-form" disabled={creating || !live} title={live ? undefined : REFUSALS.offline}
      >{creating ? 'Creating…' : 'Create Token'}</button
    >
  {/snippet}
</Overlay>
