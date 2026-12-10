<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { renderMarkdown } from '../../lib/markdown'
  import { MentionedIn } from '../../lib/mentioned-in'
  import { mentionsOf, pageNote, shownText } from '../../lib/page'
  import { readerOf } from '../../lib/reader'
  import { workspacePath } from '../../lib/route'
  import { ago, fullTime } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import { channelPlace } from '../../lib/state/chat'
  import { crumbs } from '../../lib/state/docs'
  import { taskRef } from '../../lib/state/query'
  import type { DocRecord } from '../../lib/types/DocRecord'
  import type { MessageRecord } from '../../lib/types/MessageRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import { itemHref, pathOf } from '../../lib/view'
  import Avatar from '../../parts/Avatar.svelte'
  import Icon from '../../parts/Icon.svelte'

  interface Props {
    snap: Snapshot
    /** The page, which this person can see. */
    doc: DocRecord
    /** The shell's clock, for how long ago a message that mentions the page was said. */
    now: Date
  }

  let { snap, doc, now }: Props = $props()
  const { call, chat, pages } = shellContext()
  const id = $props.id()
  const slug = $derived(snap.workspace.slug)

  // Who is editing the page. While it is someone else, what it says is read again each second, so
  // their time left counts down; the store ends the lease once it has run out.
  const lease = $derived(pages.lease(doc.id))
  const theirs = $derived(lease !== null && lease.user_id !== snap.me)
  let second = $state(0)
  $effect(() => {
    if (!theirs) return
    const ticking = setInterval(() => second++, 1000)
    return () => clearInterval(ticking)
  })
  const note = $derived.by(() => {
    void second
    return pageNote(snap, doc, lease, Date.now())
  })
  const editor = $derived(
    note?.kind === 'editing' && Object.hasOwn(snap.people, note.user) ? snap.people[note.user] : undefined,
  )

  // The text: what someone else is typing while they hold the page, else the page's.
  const text = $derived(shownText(doc, pages.liveText(doc.id)))
  const reader = $derived(readerOf(snap))
  // Rendered by markdown-it with HTML off: only its own markup and escaped text.
  const html = $derived(text.trim() === '' ? null : renderMarkdown(text, reader))

  // --- Where the page is mentioned, among the places this person can see: messages, read from the
  // server (again whenever messages change), then pages and work items. ---
  let messages = $state.raw<readonly MessageRecord[]>([])
  const mentionReads = new MentionedIn(
    () => call<MessageRecord[]>({ type: 'DocMentions', doc: doc.id }),
    () => untrack(() => chat.messageEvents()),
    (list) => (messages = list),
  )
  $effect(() => {
    void chat.messageEvents()
    untrack(() => mentionReads.follow())
  })
  onDestroy(() => mentionReads.stop())
  const mentions = $derived(mentionsOf(snap, doc.id, messages))
  const href = (to: Parameters<typeof pathOf>[0]) => workspacePath(slug, ...pathOf(to))
</script>

<!-- The prototype's page: where it is and its title, who is editing it or why it can only be read,
     and its text formatted, with where it is mentioned below. -->
<div class="head">
  <Icon name="doc" />
  <!-- Each name keeps its own direction; the marks between them point to the title. -->
  <span class="muted place"
    >{#each crumbs(snap, doc) as name, i (i)}<bdi>{name}</bdi> ›{' '}{/each}</span
  >
  <h1 dir="auto">{doc.title}</h1>
  {#if doc.archived_at !== null}<span class="chip">Archived: read-only</span>{/if}
  <span class="sp"></span>
  <span class="muted save">v{doc.version}</span>
</div>
{#if note?.kind === 'editing'}
  <div class="lease">
    {#if editor !== undefined}<Avatar name={editor.name} color={editor.color} beside />{/if}
    <span
      ><b><bdi>{note.name}</bdi></b> is editing. You see their changes live{note.canEdit
        ? `; you can edit when they stop (${note.seconds} s)`
        : ''}.</span
    >
  </div>
{:else if note?.kind === 'read-only'}
  <div class="lease"><Icon name="eye" /> {note.text}</div>
{/if}
<div class="body">
  <div class="docs view">
    <div class="pv">
      <div class="in">
        {#if html === null}
          <p class="note">This page is empty.</p>
        {:else}
          <div class="md">{@html html}</div>
        {/if}
        {#if mentions.length > 0}
          <h3 id="{id}-mentioned">Mentioned in <span class="cnt">{mentions.length}</span></h3>
          <ul class="plain" aria-labelledby="{id}-mentioned">
            {#each mentions as m (m.kind === 'message' ? m.message.id : m.kind === 'page' ? m.page.id : m.task.id)}
              <li>
                {#if m.kind === 'message'}
                  {@const author = Object.hasOwn(snap.people, m.message.author_id)
                    ? snap.people[m.message.author_id]
                    : undefined}
                  <a class="li" href={href({ kind: 'channel', id: m.channel.id })}>
                    <Icon name="msg" />
                    <span class="t line" dir="auto">{channelPlace(snap, m.channel)}</span>
                    <span class="cnt"
                      ><bdi>{author?.name ?? 'Someone'}</bdi> ·
                      <time datetime={m.message.created_at} title={fullTime(m.message.created_at)}
                        >{ago(m.message.created_at, now)}</time
                      ></span
                    >
                  </a>
                {:else if m.kind === 'page'}
                  <a class="li" href={href({ kind: 'doc', id: m.page.id })}>
                    <Icon name="doc" />
                    <span class="t line" dir="auto">{m.page.title}</span>
                  </a>
                {:else}
                  {@const ref = taskRef(snap, m.task)}
                  <a class="li" href={itemHref(ref)}>
                    <Icon name="task" />
                    <span class="t line" dir="auto">{ref} {m.task.title}</span>
                  </a>
                {/if}
              </li>
            {/each}
          </ul>
          <p class="note">Only places you can see are listed.</p>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .place {
    max-width: 360px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .save {
    font-size: 12px;
  }
  .body {
    overflow: hidden;
  }
  /* The prototype's page: the editor and the text side by side while editing, the text alone
     while reading. The text scrolls in its whole column, and keeps to a line length that reads. */
  .docs {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    height: 100%;
  }
  .docs.view {
    grid-template-columns: minmax(0, 1fr);
  }
  .pv {
    overflow: auto;
  }
  .in {
    padding: 20px 28px;
    max-width: 780px;
  }
  h3 {
    margin: 18px 0 6px;
    font-size: 14px;
  }
</style>
