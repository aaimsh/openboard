<script lang="ts">
  import { named, PRIORITY_MARKS } from '../lib/colors'
  import { shortDate } from '../lib/shell'
  import { PRIORITY_TITLES } from '../lib/state/model'
  import { refFor } from '../lib/state/query'
  import { compareAscii } from '../lib/state/text'
  import type { Snapshot } from '../lib/types/Snapshot'
  import type { TaskRecord } from '../lib/types/TaskRecord'
  import Avatar from './Avatar.svelte'
  import Icon from './Icon.svelte'
  import KindIcon from './KindIcon.svelte'

  interface Props {
    task: TaskRecord
    /** The snapshot's tables the card names things from: given apart, so a card redraws only when
     * a table it reads changed. */
    people: Snapshot['people']
    labels: Snapshot['labels']
    modules: Snapshot['modules']
    /** The project's key, for the item's id. */
    projectKey: string
    /** Its lane is a Done lane: finished work is never late. */
    done: boolean
    /** Where this browser is, for what is late. */
    today: string
    /** The address that opens the item's sheet. None while the server hasn't numbered it, and on
     * the copy of a card that follows the pointer. */
    href?: string
  }

  let { task, people, labels, modules, projectKey, done, today, href }: Props = $props()
  const assignee = $derived(task.assignee_id === null ? undefined : people[task.assignee_id])
  const tags = $derived(
    task.label_ids
      .flatMap((id) => labels[id] ?? [])
      .sort((a, b) => compareAscii(a.position, b.position) || compareAscii(a.id, b.id)),
  )
  const module = $derived(task.module_id === null ? undefined : modules[task.module_id])
  const late = $derived(!done && task.due_date !== null && task.due_date < today)
  const chips = $derived(
    task.priority !== 'none' || tags.length > 0 || task.due_date !== null || module !== undefined || task.notes !== '',
  )
</script>

<!-- What a card shows (the prototype's cardHtml, with M2's module chip): type, id and assignee;
     the title; then priority, labels, due date, module and whether it has notes. The whole card is
     the link that opens it; the pointer drags it (`drag.svelte.ts`), not the browser. -->
<svelte:element
  this={href === undefined ? 'div' : 'a'}
  class="open"
  {href}
  draggable={href === undefined ? undefined : 'false'}
>
  <div class="top">
    <KindIcon kind={task.kind} />
    <span class="mono faint">{refFor(projectKey, task.number)}</span>
    <span class="sp"></span>
    {#if assignee}<Avatar name={assignee.name} color={assignee.color} off={assignee.deactivated} />{/if}
  </div>
  <div class="ttl" dir="auto">{task.title}</div>
  {#if chips}
    <div class="props">
      {#if task.priority !== 'none'}
        <span
          class="chip pri"
          role="img"
          style:color={PRIORITY_MARKS[task.priority][1]}
          title={PRIORITY_TITLES[task.priority]}
          aria-label="{PRIORITY_TITLES[task.priority]} priority">{PRIORITY_MARKS[task.priority][0]}</span
        >
      {/if}
      {#each tags as tag (tag.id)}
        <span class="chip"><span class="dot" style:background={named(tag.color)}></span><bdi>{tag.name}</bdi></span>
      {/each}
      {#if task.due_date !== null}
        <span class={['chip', late && 'late']} title={late ? 'Overdue' : 'Due'}
          ><Icon name="cal" />{shortDate(task.due_date)}</span
        >
      {/if}
      {#if module}<span class="chip" title="Module"><Icon name="folder" /><bdi>{module.name}</bdi></span>{/if}
      {#if task.notes !== ''}
        <span class="chip" role="img" title="Has notes" aria-label="Has notes"><Icon name="doc" /></span>
      {/if}
    </div>
  {/if}
</svelte:element>
