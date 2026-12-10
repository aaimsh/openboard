<script lang="ts" module>
  import type { Named } from '../../lib/state/chat-rules'

  /** What was written and not sent in each channel, kept while the app is open, with the names
   * picked from the suggestions in it. */
  const drafts = new Map<string, { text: string; named: Named[] }>()

  /** Keys that move the caret in the composer without changing its text (up and down choose a
   * suggestion while they show). */
  const CARET_KEYS = new Set(['ArrowLeft', 'ArrowRight', 'Home', 'End'])
</script>

<script lang="ts">
  // A channel or direct message (the prototype's channelView, M4's channel pane): its header, its
  // messages with the newest at the bottom, the New line above what others wrote since it was last
  // read, and the composer. Only the messages in sight are drawn, so a long channel scrolls as fast
  // as a short one; the page before the first one here is asked for when the list nears its top.
  // What is shown counts as read while the person can see it. `@` suggests people and work items,
  // one's own messages can be edited and deleted, and who is typing shows above the composer.
  import { tick, untrack } from 'svelte'
  import { Virtualizer, type VirtualizerHandle } from 'virtua/svelte'
  import { action, type ActionId } from '../../lib/actions'
  import {
    atEnd,
    changedAtStart,
    editedBody,
    newLineAt,
    OLDER_WITHIN,
    outgoing,
    placeholder,
    readUpTo,
    sends,
    startText,
  } from '../../lib/channel'
  import { newId } from '../../lib/id'
  import { ariaShortcuts, IS_MAC, shortcutText } from '../../lib/keys'
  import { renderMarkdown } from '../../lib/markdown'
  import { moved, pick, pickerFor, pickerKey, type Picker } from '../../lib/mention-picker'
  import { readerOf } from '../../lib/reader'
  import { ago, fullTime } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import {
    canEditChannel,
    canPostIn,
    channelMembers,
    channelTitle,
    dmOther,
    kindText,
    mentionPeople,
    typingLine,
    type ShownMessage,
  } from '../../lib/state/chat'
  import { readable } from '../../lib/state/chat-rules'
  import { Invalid } from '../../lib/state/invalid'
  import { REFUSALS } from '../../lib/state/store'
  import { trim } from '../../lib/state/text'
  import { toasts } from '../../lib/toasts'
  import type { ChannelRecord } from '../../lib/types/ChannelRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Avatar from '../../parts/Avatar.svelte'
  import Icon from '../../parts/Icon.svelte'
  import Suggestions from '../../parts/Suggestions.svelte'

  interface Props {
    snap: Snapshot
    channel: ChannelRecord
    /** Connected: messages can be sent, and what is shown can count as read. */
    live: boolean
    /** Something is open over the page, so what is under it isn't being read. */
    covered: boolean
    /** The clock, for how long ago each message was written. */
    now: Date
    /** Runs one of the Channel menu's actions, which the header's buttons are. */
    onaction: (id: ActionId) => void
  }

  let { snap, channel, live, covered, now, onaction }: Props = $props()
  const { change, chat } = shellContext()
  const uid = $props.id()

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
  const typing = $derived(typingLine(snap, chat.typing(channel.id)))
  // A private channel's members and editing a channel are the Channel menu's actions: their
  // buttons run them, and say their keys.
  const membersKeys = action('channel-members').keys
  const editKeys = action('edit-channel').keys
  const said = (keys: readonly string[]) => shortcutText(keys[0]!, IS_MAC).join(' ')
  const memberCount = $derived(channel.kind === 'private' ? channelMembers(snap, channel.id).length : 0)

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

  // What was being written here stays when another channel is opened, until it is sent, with the
  // names picked in it.
  const id = untrack(() => channel.id)
  const kept = drafts.get(id)
  let text = $state(kept?.text ?? '')
  /** The names picked from the suggestions, and the mention each stands for. */
  let named: Named[] = kept?.named ?? []
  let composer = $state<HTMLTextAreaElement>()
  $effect(() => () => {
    if (trim(text) === '') drafts.delete(id)
    else drafts.set(id, { text, named })
  })

  /** A text box grows with its text, up to its highest (then it scrolls). */
  function grow(box: HTMLTextAreaElement | null | undefined) {
    if (!box) return
    box.style.height = 'auto'
    box.style.height = `${box.scrollHeight + box.offsetHeight - box.clientHeight}px`
  }
  const fit = () => grow(composer)

  function send() {
    const body = outgoing(text, named)
    if (body === null) return
    if (body instanceof Invalid) {
      toasts.show(body.message)
      return
    }
    if (!change({ type: 'PostMessage', id: newId(), channel_id: channel.id, body })) return
    text = ''
    named = []
    picker = null
    // What others write after this is new.
    mark = newest
    atBottom = true
    void Promise.resolve().then(fit)
  }

  /** Something was written: others see this person typing, and `@` suggests what matches. */
  function input() {
    fit()
    if (composer !== undefined && trim(composer.value) !== '') chat.typed(channel.id)
    suggest()
  }

  function keydown(e: KeyboardEvent) {
    const key = picker === null ? null : pickerKey(e)
    if (picker !== null && key !== null) {
      e.preventDefault()
      if (key === 'pick') choose(picker.selected)
      else if (key === 'close') {
        e.stopPropagation()
        picker = null
      } else picker = moved(picker, key === 'down' ? 1 : -1)
      return
    }
    if (!sends(e)) return
    e.preventDefault()
    send()
  }

  // --- What `@` offers: people who can read the channel and work items this person can see, its
  // project's first. It follows the text as it is written, and the caret while it shows. ---

  let picker = $state<Picker | null>(null)
  const listId = `${uid}-mentions`

  function suggest() {
    if (composer === undefined) return
    const { value, selectionStart: caret, selectionEnd } = composer
    // Text chosen isn't a place to write a mention.
    picker =
      caret !== selectionEnd ? null : pickerFor(snap, mentionPeople(snap, channel), channel.project_id, value, caret)
  }

  /** The caret moved in the same text. */
  function caretMoved() {
    if (picker !== null) suggest()
  }

  /** Writes suggestion `index` over the `@` and what was typed after it. */
  function choose(index: number) {
    if (picker === null || composer === undefined) return
    const done = pick(snap, picker, index, composer.value, composer.selectionStart, named)
    picker = null
    if (done === null) return
    composer.value = done.text
    composer.setSelectionRange(done.caret, done.caret)
    text = done.text
    named = done.named
    fit()
    composer.focus()
  }

  // --- Editing one's own messages ---

  /** The message being edited, with its text as the box shows it (mentions by name) and the
   * mention each name stands for. */
  let editing = $state<{ id: string; text: string; named: Named[] } | null>(null)
  let editor = $state<HTMLTextAreaElement>()

  function startEdit(m: ShownMessage) {
    const [text, named] = readable(m.record.body)
    editing = { id: m.record.id, text, named }
    void tick().then(() => {
      if (!editor) return
      grow(editor)
      editor.focus({ preventScroll: true })
      editor.setSelectionRange(editor.value.length, editor.value.length)
      // All of it in sight, its buttons too (focusing would bring only the box in, and of the last
      // message, keep the list from following it to its end).
      editor.closest('.msg')?.scrollIntoView({ block: 'nearest' })
    })
  }

  /** Saves the edit, unless the server would refuse it: then the box stays open, with why. */
  function saveEdit() {
    const e = editing
    if (e === null) return
    const before = messages?.find((m) => m.record.id === e.id)
    const body = before === undefined ? null : editedBody(e.text, e.named, before.record.body)
    if (body instanceof Invalid) {
      toasts.show(body.message)
      return
    }
    if (body !== null && !change({ type: 'EditMessage', id: e.id, channel_id: channel.id, body })) return
    editing = null
    composer?.focus()
  }

  function cancelEdit() {
    editing = null
    composer?.focus()
  }

  function editKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.isComposing) {
      e.preventDefault()
      e.stopPropagation()
      cancelEdit()
    } else if (sends(e)) {
      e.preventDefault()
      saveEdit()
    }
  }

  /** Deleted at once: others see "This message was deleted." in its place. */
  function remove(message: string) {
    if (change({ type: 'DeleteMessage', id: message, channel_id: channel.id })) composer?.focus()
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
  const idle = () => document.activeElement === null || document.activeElement === document.body
  let couldPost = untrack(() => canPost)
  $effect(() => {
    const can = canPost
    untrack(() => {
      if (can && !couldPost && idle() && !covered && composer !== undefined) composer.focus()
      couldPost = can
    })
  })
  // And when what was open over the page closes without giving the keyboard back to anything (a
  // dialog that chose this channel).
  let wasCovered = untrack(() => covered)
  $effect(() => {
    const now = covered
    untrack(() => {
      if (wasCovered && !now && idle() && canPost && composer !== undefined) composer.focus()
      wasCovered = now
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
  {#if channel.kind === 'private'}
    <button
      type="button"
      class="btn s"
      title="Members ({said(membersKeys)})"
      aria-label="{memberCount} {memberCount === 1 ? 'member' : 'members'}"
      aria-keyshortcuts={ariaShortcuts(membersKeys, IS_MAC)}
      onclick={() => onaction('channel-members')}><Icon name="users" /> {memberCount}</button
    >
  {/if}
  {#if canEditChannel(snap, channel.id)}
    <button
      type="button"
      class="btn s"
      title={live ? `Edit channel (${said(editKeys)})` : REFUSALS.offline}
      aria-keyshortcuts={ariaShortcuts(editKeys, IS_MAC)}
      disabled={!live}
      onclick={() => onaction('edit-channel')}>Edit</button
    >
  {/if}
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
  <div class="typing">{typing ?? ''}</div>
  <div class="comp">
    {#if picker !== null}<Suggestions {snap} {picker} id={listId} onpick={choose} />{/if}
    <textarea
      bind:this={composer}
      bind:value={text}
      class="in"
      dir="auto"
      rows="1"
      aria-label={canPost ? `Message ${channel.kind === 'dm' ? title : `#${channel.name}`}` : 'Read-only'}
      aria-autocomplete="list"
      aria-controls={picker === null ? undefined : listId}
      aria-activedescendant={picker === null ? undefined : `${listId}-${picker.selected}`}
      placeholder={placeholder(snap, channel, canPost)}
      disabled={!canPost}
      oninput={input}
      onkeydown={keydown}
      onkeyup={(e) => {
        if (CARET_KEYS.has(e.key)) caretMoved()
      }}
      onclick={caretMoved}
      onblur={() => (picker = null)}
    ></textarea>
  </div>
</div>

{#snippet row(m: ShownMessage)}
  {@const r = m.record}
  {@const author = Object.hasOwn(snap.people, r.author_id) ? snap.people[r.author_id] : undefined}
  {@const deleted = r.deleted_at !== null}
  {@const mine = r.author_id === snap.me}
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
      {:else if editing !== null && editing.id === r.id}
        <textarea
          bind:this={editor}
          bind:value={editing.text}
          class="in edit"
          dir="auto"
          rows="1"
          aria-label="Edit message"
          oninput={() => grow(editor)}
          onkeydown={editKeydown}
        ></textarea>
        <div class="row saving">
          <button type="button" class="btn s p" onclick={saveEdit}>Save</button>
          <button type="button" class="btn s" onclick={cancelEdit}>Cancel</button>
        </div>
      {:else}
        <div class="md">{@html renderMarkdown(r.body, reader)}</div>
      {/if}
    </div>
    {#if canPost && mine && !deleted && r.seq > 0 && editing?.id !== r.id}
      <!-- Shown on hover, and while one of them has the keyboard. -->
      <div class="acts">
        <button type="button" class="btn s" title="Edit" aria-label="Edit message" onclick={() => startEdit(m)}>
          <Icon name="edit" />
        </button>
        <button type="button" class="btn s d" title="Delete" aria-label="Delete message" onclick={() => remove(r.id)}>
          <Icon name="trash" />
        </button>
      </div>
    {/if}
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
  .acts {
    position: absolute;
    inset-inline-end: 8px;
    top: 4px;
    display: flex;
    gap: 4px;
    opacity: 0;
  }
  .msg:hover .acts,
  .acts:focus-within {
    opacity: 1;
  }
  textarea.edit {
    max-height: 320px;
    resize: none;
    display: block;
  }
  .saving {
    margin-top: 4px;
  }
  .typing {
    font-size: 12px;
    color: var(--mute);
    height: 18px;
    padding: 0 20px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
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
