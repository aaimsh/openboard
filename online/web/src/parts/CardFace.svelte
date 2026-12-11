<script lang="ts">
  import type { CardFields } from '../lib/settings'
  import { refFor } from '../lib/state/query'
  import type { Snapshot } from '../lib/types/Snapshot'
  import type { TaskRecord } from '../lib/types/TaskRecord'
  import Avatar from './Avatar.svelte'
  import KindIcon from './KindIcon.svelte'
  import TaskChips from './TaskChips.svelte'

  interface Props {
    task: TaskRecord
    /** The snapshot's tables the card names things from: given apart, so a card redraws only when
     * a table it reads changed. */
    people: Snapshot['people']
    labels: Snapshot['labels']
    modules: Snapshot['modules']
    /** The project's key, for the item's id. */
    projectKey: string
    /** What Settings show on cards. */
    show: CardFields
    /** Its lane is a Done lane: finished work is never late. */
    done: boolean
    /** Where this browser is, for what is late. */
    today: string
    /** The address that opens the item's sheet. None while the server hasn't numbered it, and on
     * the copy of a card that follows the pointer. */
    href?: string
  }

  let { task, people, labels, modules, projectKey, show, done, today, href }: Props = $props()
  const assignee = $derived(task.assignee_id === null ? undefined : people[task.assignee_id])
</script>

<!-- What a card shows (the prototype's cardHtml, with M2's module chip): type, id and assignee;
     the title; then priority, labels, due date, module and whether it has notes, as Settings show
     them (the assignee and the notes always show). The whole card is the link that opens it; the
     pointer drags it (`drag.svelte.ts`), not the browser. -->
<svelte:element
  this={href === undefined ? 'div' : 'a'}
  class="open"
  {href}
  draggable={href === undefined ? undefined : 'false'}
>
  {#if show.type_and_id || assignee}
    <div class="top">
      {#if show.type_and_id}
        <KindIcon kind={task.kind} />
        <span class="mono faint">{refFor(projectKey, task.number)}</span>
      {/if}
      <span class="sp"></span>
      {#if assignee}<Avatar name={assignee.name} color={assignee.color} off={assignee.deactivated} />{/if}
    </div>
  {/if}
  <div class="ttl" dir="auto">{task.title}</div>
  <TaskChips {task} {labels} {modules} {show} {done} {today} notes />
</svelte:element>
