<script lang="ts">
  import { tick } from 'svelte'
  import { channelPeople } from '../../lib/channel-forms'
  import { canAddMembers, canRemoveMember, channelAddable } from '../../lib/state/chat'
  import type { Op } from '../../lib/state/ops'
  import { REFUSALS } from '../../lib/state/store'
  import type { ChannelRecord } from '../../lib/types/ChannelRecord'
  import type { PersonRecord } from '../../lib/types/PersonRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Avatar from '../../parts/Avatar.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    /** A private channel. */
    channel: ChannelRecord
    live: boolean
    change: (op: Op) => boolean
    onclose: () => void
    /** This person left the channel: it is gone from what they see. */
    onleft: () => void
  }

  let { snap, channel, live, change, onclose, onleft }: Props = $props()
  const id = $props.id()
  const inside = $derived(channelPeople(snap, channel.id))
  const adding = $derived(canAddMembers(snap, channel.id))
  const addable = $derived(adding ? channelAddable(snap, channel.id) : [])
  const offline = $derived(live ? undefined : REFUSALS.offline)
  let lists: HTMLElement

  /** After a row moved to the other list, the keyboard goes to the button that took the place of
   * the one pressed in its list, else the one before it, else to Done. */
  async function refocus(kind: string, before: number) {
    await tick()
    const buttons = lists.querySelectorAll<HTMLElement>(`button.${kind}`)
    const next = buttons[Math.min(before, buttons.length - 1)]
    ;(next ?? lists.closest('.sheet')?.querySelector<HTMLElement>('.sf .btn'))?.focus()
  }

  function remove(e: Event & { currentTarget: HTMLElement }, person: PersonRecord) {
    const before = [...lists.querySelectorAll('button.remove')].indexOf(e.currentTarget)
    if (!change({ type: 'RemoveChannelMember', channel_id: channel.id, user: person.id })) return
    // Leaving: the channel goes from what this person sees, and the page leaves it.
    if (person.id === snap.me) onleft()
    else void refocus('remove', before)
  }

  function add(e: Event & { currentTarget: HTMLElement }, person: PersonRecord) {
    const before = [...lists.querySelectorAll('button.add')].indexOf(e.currentTarget)
    if (change({ type: 'AddChannelMember', channel_id: channel.id, user: person.id })) void refocus('add', before)
  }
</script>

<!-- The prototype's channel members sheet, with M4's buttons: who is in a private channel, taking
     people out (oneself: leaving), and letting people in. -->
<Overlay {onclose}>
  {#snippet heading()}Members of <bdi>#{channel.name}</bdi>{/snippet}
  <div bind:this={lists}>
    <ul class="plain inside" aria-label="Members">
      {#each inside as p (p.id)}
        {@const me = p.id === snap.me}
        <li class="li">
          <Avatar name={p.name} color={p.color} off={p.deactivated} beside />
          <span class="t line" dir="auto">{p.name}</span>
          <span class={['role', p.role]}>{p.role}</span>
          {#if p.deactivated}<span class="note">deactivated</span>{/if}
          {#if canRemoveMember(snap, channel.id, p.id)}
            <button
              type="button"
              class="btn s d remove"
              aria-label={me ? `Leave #${channel.name}` : `Remove ${p.name}`}
              title={offline}
              disabled={!live}
              onclick={(e) => remove(e, p)}>{me ? 'Leave' : 'Remove'}</button
            >
          {/if}
        </li>
      {/each}
    </ul>
    {#if adding}
      <div class="f" id="{id}-add">Add people</div>
      {#if addable.length === 0}
        <p class="note">Everyone is in it already.</p>
      {:else}
        <ul class="plain addable" aria-labelledby="{id}-add">
          {#each addable as p (p.id)}
            <li>
              <button
                type="button"
                class="li add"
                aria-label="Add {p.name}"
                title={offline}
                disabled={!live}
                onclick={(e) => add(e, p)}
              >
                <Avatar name={p.name} color={p.color} beside />
                <span class="t line" dir="auto">{p.name}</span>
                <span class={['role', p.role]}>{p.role}</span>
                <span class="note">Add</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
  <p class="note">In private channels and DMs, membership is the only way in. Reading a channel never grants access.</p>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Done</button>
  {/snippet}
</Overlay>

<style>
  /* The desktop app's lists: a few people in sight, the rest a scroll away. */
  .inside {
    max-height: 300px;
    overflow: auto;
  }
  .addable {
    max-height: 220px;
    overflow: auto;
  }
  /* The prototype's row (.li): only adding is pressed. */
  li.li {
    cursor: default;
  }
  li.li:hover {
    background: none;
  }
  button.li {
    width: 100%;
    border: 0;
    background: none;
    text-align: start;
  }
  button.li:disabled {
    cursor: default;
    color: var(--mute);
  }
  button.li:disabled:hover {
    background: none;
  }
  .li .note {
    margin: 0;
  }
</style>
