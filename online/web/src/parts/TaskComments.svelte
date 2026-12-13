<script lang="ts">
  // A work item's comments, under its notes: each with its author, when, and its text formatted (as
  // a page's: images in it shown, files as chips); one's own edited in place or deleted (it keeps
  // its place: "This comment was deleted."). Below them, the box to write one, as a page is written
  // (`RichText`), which Return sends. They follow what others write as they post it. Whoever can see
  // the work item comments on it (viewers too); an archived one, or one of an archived project, only
  // shows them.
  import { onDestroy, untrack } from 'svelte'
  import { newId } from '../lib/id'
  import { Lazy } from '../lib/lazy.svelte'
  import { readerOf } from '../lib/reader'
  import { ago, fullTime } from '../lib/sheet'
  import { shellContext } from '../lib/shell-context'
  import { notePeople } from '../lib/state/chat'
  import { toasts } from '../lib/toasts'
  import type { CommentRecord } from '../lib/types/CommentRecord'
  import type { Snapshot } from '../lib/types/Snapshot'
  import type { TaskRecord } from '../lib/types/TaskRecord'
  import Avatar from './Avatar.svelte'
  import Icon from './Icon.svelte'
  import RichText from './RichText.svelte'

  interface Props {
    snap: Snapshot
    task: TaskRecord
    /** Connected: comments can be written. */
    live: boolean
    now: Date
  }

  let { snap, task, live, now }: Props = $props()
  const id = $props.id()
  const { call, comments } = shellContext()

  const project = $derived(snap.projects[task.project_id]!)
  const closedWhy = $derived(
    project.archived_at !== null
      ? 'This project is archived: its comments are read-only.'
      : task.archived_at !== null
        ? 'This work item is archived: its comments are read-only.'
        : null,
  )
  const writable = $derived(live && closedWhy === null)
  const people = $derived(notePeople(snap, task.project_id))
  const reader = $derived(readerOf(snap))
  const markdown = new Lazy(() => import('../lib/markdown'))

  // Followed while the sheet is open; read again after the workspace loads again.
  // The sheet is made again for another item, so its id stays: read it once, as the answers to
  // what is asked come after the sheet may have closed (and its item gone).
  const taskId = untrack(() => task.id)
  const stop = comments.follow(taskId)
  onDestroy(stop)
  let failed = $state(false)
  let asking = false
  $effect(() => {
    const loaded = comments.loaded(task.id)
    const on = live
    if (loaded || !on || task.number === 0 || asking) return
    untrack(() => {
      asking = true
      call<CommentRecord[]>({ type: 'Comments', task: taskId }).then(
        (list) => {
          asking = false
          failed = false
          comments.read(taskId, list)
        },
        () => {
          asking = false
          failed = true
        },
      )
    })
  })
  const list = $derived(comments.list(task.id))

  // --- Writing one ---

  let composer = $state<RichText | null>(null)

  function post(body: string) {
    if (!writable || body.trim() === '') return
    const comment: CommentRecord = {
      id: newId(),
      task_id: task.id,
      project_id: task.project_id,
      author_id: snap.me,
      body: body.trimEnd(),
      mentions: [],
      created_at: new Date().toISOString(),
      edited_at: null,
      deleted_at: null,
    }
    comments.sending(comment)
    composer?.set('')
    call<CommentRecord>({ type: 'PostComment', task: task.id, id: comment.id, body: comment.body }).then(
      (saved) => comments.answered(saved),
      (error: Error) => {
        comments.unsent(comment.task_id, comment.id)
        toasts.show(`Your comment wasn't posted: ${error.message}`)
        // What was written comes back to the box, unless something else was written meanwhile.
        if (draft.trim() === '') composer?.set(comment.body)
      },
    )
    draft = ''
  }

  /** What the box holds, for a comment that couldn't be posted to come back to. */
  let draft = ''

  // --- One's own: edit and delete ---

  let editing = $state<string | null>(null)
  let editText = $state('')

  function startEdit(c: CommentRecord) {
    editing = c.id
    editText = c.body
  }

  function saveEdit(c: CommentRecord, body: string) {
    editing = null
    if (body.trimEnd() === c.body) return
    call<CommentRecord>({ type: 'EditComment', id: c.id, body: body.trimEnd() }).then(
      (saved) => comments.answered(saved),
      (error: Error) => toasts.show(`Your comment wasn't changed: ${error.message}`),
    )
  }

  function remove(c: CommentRecord) {
    call<unknown>({ type: 'DeleteComment', id: c.id }).then(
      () =>
        comments.answered({
          ...c,
          body: '',
          mentions: [],
          deleted_at: new Date().toISOString(),
        }),
      (error: Error) => toasts.show(`Your comment wasn't deleted: ${error.message}`),
    )
  }

</script>

<h3 class="hh" id="{id}-comments">
  Comments{#if list !== null && list.length > 0}&nbsp;<span class="cnt">{list.filter((c) => c.deleted_at === null).length}</span>{/if}
</h3>
{#if list === null}
  <p class="note">{failed ? "Couldn't load the comments." : live ? 'Loading…' : 'Offline.'}</p>
{:else if list.length > 0}
  <ol class="comments" aria-labelledby="{id}-comments">
    {#each list as c (c.id)}
      {@const author = Object.hasOwn(snap.people, c.author_id) ? snap.people[c.author_id] : undefined}
      {@const mine = c.author_id === snap.me}
      <li class="comment" data-comment={c.id}>
        <div class="row">
          {#if author}<Avatar name={author.name} color={author.color} off={author.deactivated} beside />{/if}
          <b><bdi>{author?.name ?? 'Someone'}</bdi></b>
          <time class="cnt" datetime={c.created_at} title={fullTime(c.created_at)}>{ago(c.created_at, now)}</time>
          {#if comments.onTheWay(task.id, c.id)}<span class="faint">Sending…</span>{/if}
          {#if c.edited_at !== null && c.deleted_at === null}<span class="faint" title={fullTime(c.edited_at)}>(edited)</span>{/if}
          <span class="sp"></span>
          {#if mine && c.deleted_at === null && writable && editing !== c.id && !comments.onTheWay(task.id, c.id)}
            <span class="acts">
              <button type="button" class="btn s" title="Edit" aria-label="Edit comment" onclick={() => startEdit(c)}
                ><Icon name="edit" /></button
              >
              <button type="button" class="btn s d" title="Delete" aria-label="Delete comment" onclick={() => remove(c)}
                ><Icon name="trash" /></button
              >
            </span>
          {/if}
        </div>
        {#if c.deleted_at !== null}
          <p class="faint gone">This comment was deleted.</p>
        {:else if editing === c.id}
          <RichText
            {snap}
            text={editText}
            label="Edit comment"
            placeholder="Write a comment"
            editable={writable}
            {people}
            project={task.project_id}
            place={{ project: task.project_id }}
            compose
            autofocus
            onsubmit={(body) => saveEdit(c, body)}
            oncancel={() => (editing = null)}
            onchange={(t) => (editText = t)}
          >
            <button type="button" class="btn s" onclick={() => (editing = null)}>Cancel</button>
            <button type="button" class="btn s p" onclick={() => saveEdit(c, editText)}>Save</button>
          </RichText>
        {:else}
          {@const m = markdown.get()}
          <div class="md said" dir="auto">
            {#if m !== null}{@html m.renderMarkdown(c.body, reader)}{:else}<p>{c.body}</p>{/if}
          </div>
        {/if}
      </li>
    {/each}
  </ol>
{/if}
{#if closedWhy !== null}
  <p class="note">{closedWhy}</p>
{:else}
  <div class="new">
    <RichText
      bind:this={composer}
      {snap}
      text=""
      label="Write a comment"
      placeholder="Write a comment…"
      editable={writable}
      {people}
      project={task.project_id}
      place={{ project: task.project_id }}
      compose
      onsubmit={post}
      onchange={(t) => (draft = t)}
    >
      <button type="button" class="btn s p" disabled={!writable} onclick={() => composer?.submit()}>Comment</button>
    </RichText>
  </div>
{/if}

<style>
  .comments {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .comment .row {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 2px;
  }
  .comment .said {
    padding-inline-start: 26px;
  }
  .comment .said :global(> :first-child) {
    margin-top: 0;
  }
  .comment .said :global(> :last-child) {
    margin-bottom: 0;
  }
  .gone {
    margin: 0;
    padding-inline-start: 26px;
    font-style: italic;
  }
  .acts {
    display: flex;
    gap: 2px;
    opacity: 0;
  }
  .comment:hover .acts,
  .acts:focus-within {
    opacity: 1;
  }
  .sp {
    flex: 1;
  }
  .new {
    margin-bottom: 14px;
  }
</style>
