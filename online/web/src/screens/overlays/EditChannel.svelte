<script lang="ts">
  import { untrack } from 'svelte'
  import { channelEdit, type FieldError } from '../../lib/channel-forms'
  import type { Op } from '../../lib/state/ops'
  import type { ChannelRecord } from '../../lib/types/ChannelRecord'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    /** A public or private channel this person may edit. */
    channel: ChannelRecord
    change: (op: Op) => boolean
    onclose: () => void
  }

  let { channel, change, onclose }: Props = $props()
  const id = $props.id()
  // What the channel has when the dialog opens; a change made meanwhile elsewhere doesn't overwrite
  // what is typed.
  let name = $state(untrack(() => channel.name))
  let topic = $state(untrack(() => channel.topic))
  let error = $state<FieldError | null>(null)
  let nameField: HTMLInputElement
  let topicField: HTMLInputElement

  function save(e: SubmitEvent) {
    e.preventDefault()
    const saved = channelEdit(channel, name, topic)
    // Nothing changed: nothing to send.
    if (saved === null) {
      onclose()
      return
    }
    // A field with a problem says why and takes the keyboard back.
    if ('error' in saved) {
      error = saved
      ;(saved.field === 'name' ? nameField : topicField).focus()
      return
    }
    error = null
    // Refused here (offline, or no longer allowed), the form stays open with what was typed.
    if (change(saved.op)) onclose()
  }
</script>

<!-- M4's edit channel sheet: the name and the topic. Return in a field saves. -->
<Overlay {onclose}>
  {#snippet heading()}Edit channel{/snippet}
  <!-- A change clears the error: it may no longer be true. -->
  <form id="{id}-form" novalidate onsubmit={save} oninput={() => (error = null)}>
    <label class="f" for="{id}-name">Name</label>
    <input
      class="in"
      id="{id}-name"
      dir="auto"
      autocomplete="off"
      aria-invalid={error?.field === 'name' ? 'true' : undefined}
      aria-describedby={error?.field === 'name' ? `${id}-error` : undefined}
      bind:this={nameField}
      bind:value={name}
    />
    <label class="f" for="{id}-topic">Topic</label>
    <input
      class="in"
      id="{id}-topic"
      dir="auto"
      placeholder="What it is for"
      autocomplete="off"
      aria-invalid={error?.field === 'topic' ? 'true' : undefined}
      aria-describedby={error?.field === 'topic' ? `${id}-error` : undefined}
      bind:this={topicField}
      bind:value={topic}
    />
    <div class="err" id="{id}-error" role="alert">{error?.error ?? ''}</div>
  </form>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn p" form="{id}-form">Save</button>
  {/snippet}
</Overlay>
