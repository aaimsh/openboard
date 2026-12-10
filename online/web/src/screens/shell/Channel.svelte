<script lang="ts" module>
  /** What was written and not sent in each channel, kept while the app is open. */
  const drafts = new Map<string, string>()
</script>

<script lang="ts">
  // A channel or direct message (the prototype's channelView, M4's channel pane): its header, its
  // messages with the newest at the bottom, the New line above what others wrote since it was last
  // read, and the composer. Only the messages in sight are drawn, so a long channel scrolls as fast
  // as a short one; the page before the first one here is asked for when the list nears its top.
  // What is shown counts as read while the person can see it.
  import { tick, untrack } from 'svelte'
  import { Virtualizer, type VirtualizerHandle } from 'virtua/svelte'
  import {
    atEnd,
    changedAtStart,
    newLineAt,
    OLDER_WITHIN,
    outgoing,
    placeholder,
    readUpTo,
    sends,
    startText,
  } from '../../lib/channel'
  import { newId } from '../../lib/id'
  import { renderMarkdown } from '../../lib/markdown'
  import { readerOf } from '../../lib/reader'
  import { ago, fullTime } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import { canPostIn, channelTitle, dmOther, kindText, type ShownMessage } from '../../lib/state/chat'
  import { Invalid } from '../../lib/state/invalid'
  import { trim } from '../../lib/state/text'
  import { toasts } from '../../lib/toasts'
  import type { ChannelRecord } from '../../lib/types/ChannelRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Avatar from '../../parts/Avatar.svelte'
  import Icon from '../../parts/Icon.svelte'

  interface Props {
    snap: Snapshot
    channel: ChannelRecord
    /** Connected: messages can be sent, and what is shown can count as read. */
    live: boolean
    /** Something is open over the page, so what is under it isn't being read. */
    covered: boolean
    /** The clock, for how long ago each message was written. */
    now: Date
  }

  let { snap, channel, live, covered, now }: Props = $props()
  const { change, chat } = shellContext()

  const messages = $derived(chat.messages(channel.id))
  const loaded = $derived(chat.thread(channel.id)?.loaded ?? false)
  const refused = $derived(chat.thread(channel.id)?.refused ?? false)
  const hasOlder = $derived(chat.thread(channel.id)?.hasOlder() ?? false)
  const loadingOlder = $derived(chat.thread(channel.id)?.loadingOlder ?? false)
  /** The newest message the server has sent here (one on its way has no number yet). */
  const newest = $derived(chat.thread(channel.id)?.messages.at(-1)?.seq ?? 0)
  const canPost = $derived(live && canPostIn(snap, channel.id))
  const title = $derived(channelTitle(snap, channel))
  const start = $derived(startText(snap, channel))
  const reader = $derived(readerOf(snap))

  // What others wrote after this shows under "New": the read mark when the channel was opened, or
  // the newest message when this person last wrote here.
  let mark = $state(untrack(() => (Object.hasOwn(snap.reads, channel.id) ? snap.reads[channel.id]!.last_read_seq : 0)))
  const firstNewId = $derived(messages === null ? null : newLineAt(messages, mark, snap.me, hasOlder))

  // The channel's messages keep coming while it is open.
  $effect(() => untrack(() => chat.follow(channel.id)))

  // --- Read marks: while the page is in front, live, and nothing is open over it. ---

  const inFront = () => document.visibilityState === 'visible' && document.hasFocus()
  let front = $state(inFront())
  $effect(() => {
    const update = () => (front = inFront())
    addEventListener('focus', update)
    addEventListener('blur', update)
    document.addEventListener('visibilitychange', update)
    return () => {
      removeEventListener('focus', update)
      removeEventListener('blur', update)
      document.removeEventListener('visibilitychange', update)
    }
  })
  $effect(() => {
    const seq = readUpTo(snap, channel.id, newest, loaded, front && live && !covered)
    if (seq !== null) untrack(() => change({ type: 'MarkRead', channel_id: channel.id, seq }))
  })

  // --- The list: it stays at its end while it is there, so new messages come into sight, and keeps
  // what is in sight in place when an older page comes in above. ---

  let scroller = $state<HTMLDivElement>()
  let list = $state<VirtualizerHandle>()
  let topHeight = $state(0)
  let atBottom = true
  let before: readonly ShownMessage[] = []
  const shift = $derived.by(() => {
    const after = messages ?? []
    const prepended = changedAtStart(before, after)
    before = after
    return prepended
  })

  /** Scrolls to the end once what changed is drawn. (Not virtua's scrollToIndex: that one goes back
   * to its place each time sizes change in the next 150 ms, even after the person scrolled away.) */
  function toEnd() {
    void tick().then(() => {
      if (scroller !== undefined) scroller.scrollTop = scroller.scrollHeight
    })
  }

  $effect(() => {
    void messages
    if (atBottom) untrack(toEnd)
  })

  /** Notes whether the list is at its end, and asks for the page before the first message here when
   * it is scrolled near its top. */
  function scrolled(offset: number) {
    if (scroller === undefined) return
    atBottom = atEnd(scroller.scrollTop, scroller.clientHeight, scroller.scrollHeight)
    if (offset < OLDER_WITHIN && hasOlder && !loadingOlder) chat.loadOlder(channel.id)
  }

  /** Sizes changed: the list stays at its end if it was there, and one too short to scroll far asks
   * for the page before it at once. */
  function resized() {
    if (list === undefined) return
    if (atBottom) toEnd()
    const room = list.getScrollSize() - list.getViewportSize()
    if (room < OLDER_WITHIN && hasOlder && !loadingOlder) chat.loadOlder(channel.id)
  }

  // --- The composer ---

  // What was being written here stays when another channel is opened, until it is sent.
  const id = untrack(() => channel.id)
  let text = $state(drafts.get(id) ?? '')
  let composer = $state<HTMLTextAreaElement>()
  $effect(() => () => {
    if (trim(text) === '') drafts.delete(id)
    else drafts.set(id, text)
  })

  /** Grows with its text, up to its highest (then it scrolls). */
  function fit() {
    if (composer === undefined) return
    composer.style.height = 'auto'
    composer.style.height = `${composer.scrollHeight + composer.offsetHeight - composer.clientHeight}px`
  }

  function send() {
    const body = outgoing(text)
    if (body === null) return
    if (body instanceof Invalid) {
      toasts.show(body.message)
      return
    }
    if (!change({ type: 'PostMessage', id: newId(), channel_id: channel.id, body })) return
    text = ''
    // What others write after this is new.
    mark = newest
    atBottom = true
    void Promise.resolve().then(fit)
  }

  function keydown(e: KeyboardEvent) {
    if (!sends(e)) return
    e.preventDefault()
    send()
  }

  // The composer has the keyboard when the channel opens, unless something is open over it, and
  // again when it can be written in after a time offline, if nothing else took the keyboard. A draft
  // kept from before shows whole.
  $effect(() => {
    untrack(() => {
      fit()
      if (!covered && composer !== undefined && !composer.disabled) composer.focus()
    })
  })
  let couldPost = untrack(() => canPost)
  $effect(() => {
    const can = canPost
    untrack(() => {
      const idle = document.activeElement === null || document.activeElement === document.body
      if (can && !couldPost && idle && !covered && composer !== undefined) composer.focus()
      couldPost = can
    })
  })
</script>

<div class="head">
  {#if channel.kind === 'dm'}
    {@const other = dmOther(snap, channel.id)}
    {#if other !== undefined}<Avatar name={other.name} color={other.color} off={other.deactivated} beside />{/if}
  {:else if channel.kind === 'private'}
    <span class="mark" role="img" title="Private" aria-label="Private"><Icon name="lock" /></span>
  {:else}
    <span class="mark"><Icon name="hash" /></span>
  {/if}
  <h1 dir="auto">{title}</h1>
  {#if channel.topic !== ''}<span class="muted" dir="auto">{channel.topic}</span>{/if}
  <span class="sp"></span>
  <span class="chip">{kindText(snap, channel)}</span>
</div>
<div class="body chat">
  <div class="msgs" role="region" aria-label="Messages" bind:this={scroller}>
    {#if messages === null}
      <div class="empty">{refused ? "This channel's messages can't be read." : 'Loading messages…'}</div>
    {:else if messages.length === 0}
      <div class="empty">No messages yet.</div>
    {:else}
      <!-- Always the same height, so nothing moves when the last page comes in and the button goes. -->
      <div class="top" bind:offsetHeight={topHeight}>
        {#if hasOlder}
          <button
            type="button"
            class="btn s"
            disabled={loadingOlder || !live}
            onclick={() => chat.loadOlder(channel.id)}>{loadingOlder ? 'Loading…' : 'Show earlier messages'}</button
          >
        {:else}
          <span class="faint" dir="auto">{start}</span>
        {/if}
      </div>
      <Virtualizer
        bind:this={list}
        data={messages}
        getKey={(m) => m.record.id}
        startMargin={topHeight}
        {shift}
        onscroll={scrolled}
        onresize={resized}
      >
        {#snippet children(m: ShownMessage)}
          {@render row(m)}
        {/snippet}
      </Virtualizer>
    {/if}
  </div>
  <div class="comp">
    <textarea
      bind:this={composer}
      bind:value={text}
      class="in"
      dir="auto"
      rows="1"
      aria-label={canPost ? `Message ${channel.kind === 'dm' ? title : `#${channel.name}`}` : 'Read-only'}
      placeholder={placeholder(snap, channel, canPost)}
      disabled={!canPost}
      oninput={fit}
      onkeydown={keydown}
    ></textarea>
  </div>
</div>

{#snippet row(m: ShownMessage)}
  {@const r = m.record}
  {@const author = Object.hasOwn(snap.people, r.author_id) ? snap.people[r.author_id] : undefined}
  {@const deleted = r.deleted_at !== null}
  {#if r.id === firstNewId}<div class="newline">New</div>{/if}
  <div class={['msg', !deleted && r.mentions.includes(snap.me) && 'mine-m']} data-message={r.id}>
    <Avatar
      name={author?.name ?? '?'}
      color={author?.color ?? 'gray'}
      large
      off={author?.deactivated ?? false}
      beside
    />
    <div class="text">
      <div>
        <span class="who" dir="auto">{author?.name ?? 'Someone'}</span>
        {#if author?.deactivated}<span class="faint">(deactivated)</span>{/if}
        <span class="when" title={fullTime(r.created_at)}>{ago(r.created_at, now)}</span>
        {#if r.edited_at !== null && !deleted}<span class="when">(edited)</span>{/if}
        {#if m.sending}<span class="when">Sending…</span>{/if}
      </div>
      {#if deleted}
        <div class="faint"><i>This message was deleted.</i></div>
      {:else}
        <div class="md">{@html renderMarkdown(r.body, reader)}</div>
      {/if}
    </div>
  </div>
{/snippet}

<style>
  .head .mark {
    display: flex;
  }
  .chat {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  /* No padding above or below: virtua measures what it shows by the content box. The prototype's
     12 px above the messages are the top row's. */
  .msgs {
    flex: 1;
    overflow-y: auto;
    padding: 0 20px;
  }
  .top {
    display: flex;
    justify-content: center;
    align-items: center;
    height: 44px;
    padding: 12px 0 8px;
    font-size: 12px;
  }
  .msg {
    display: flex;
    gap: 10px;
    padding: 6px 8px;
    border-radius: 8px;
    position: relative;
  }
  .msg:hover {
    background: var(--panel);
  }
  .msg.mine-m {
    background: light-dark(#fff8f0, #2e2418);
  }
  .text {
    flex: 1;
  }
  .who {
    font-weight: 600;
    font-size: 13px;
  }
  .when {
    font-size: 11px;
    color: var(--faint);
    margin-inline-start: 6px;
  }
  .msg .md > :global(*) {
    margin-bottom: 0.2em;
  }
  .msg .md > :global(:last-child) {
    margin-bottom: 0;
  }
  .newline {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--red);
    font-size: 11px;
    font-weight: 600;
    margin: 6px 0;
  }
  .newline::after {
    content: '';
    flex: 1;
    height: 1px;
    background: var(--red);
  }
  .comp {
    border-top: 1px solid var(--line);
    padding: 10px 20px 14px;
    position: relative;
  }
  .comp textarea {
    min-height: 44px;
    max-height: 180px;
    resize: none;
    display: block;
  }
</style>
