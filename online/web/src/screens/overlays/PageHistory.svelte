<script lang="ts">
  import { canRestore, revisionLine } from '../../lib/page'
  import { ago, fullTime } from '../../lib/sheet'
  import { shellContext } from '../../lib/shell-context'
  import { REFUSALS } from '../../lib/state/store'
  import type { DocRecord } from '../../lib/types/DocRecord'
  import type { RevisionRecord } from '../../lib/types/RevisionRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Avatar from '../../parts/Avatar.svelte'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    snap: Snapshot
    /** The page, which this person can see. */
    doc: DocRecord
    live: boolean
    /** The shell's clock, for how long ago each version was saved. */
    now: Date
    onclose: () => void
  }

  let { snap, doc, live, now, onclose }: Props = $props()
  const { call, change, pages } = shellContext()

  // The versions come from the server, newest first: read again whenever the page's record changes
  // (a new version, after the changes on their way, a restore among them), and when the connection
  // is back.
  let revisions = $state.raw<readonly RevisionRecord[] | null>(null)
  let failed = $state(false)
  $effect(() => {
    const page = doc.id
    void live
    let current = true
    call<RevisionRecord[]>({ type: 'DocRevisions', doc: page }).then(
      (list) => {
        if (!current) return
        revisions = list
        failed = false
      },
      () => {
        if (current) failed = true
      },
    )
    return () => {
      current = false
    }
  })

  // An earlier version is restored by those who edit the page, while nobody else is editing it.
  const restorable = $derived(canRestore(snap, doc, pages.lease(doc.id)?.user_id ?? null))

  /** Saves a version's text as the page's new version: the toast says so once the server took it. */
  function restore(r: RevisionRecord) {
    change({ type: 'RestoreRevision', id: doc.id, revision: r.id, base_version: doc.version, content: r.content })
  }
</script>

<!-- M5's History, as the prototype draws it: each version with who saved it, its number and when;
     Restore on the earlier ones. The keyboard starts on the sheet: the versions come after it opens,
     so it isn't on a Restore. -->
<Overlay {onclose}>
  {#snippet heading()}History of <bdi>{doc.title}</bdi>{/snippet}
  {#if revisions === null}
    <p class="note">{failed ? "Couldn't load the history." : 'Loading…'}</p>
  {:else if revisions.length === 0}
    <p class="note">No history yet.</p>
  {:else}
    <ol class="plain" aria-label="Versions">
      {#each revisions as r, i (r.id)}
        {@const line = revisionLine(snap, r)}
        <li class="li">
          {#if line.person !== undefined}
            <Avatar name={line.person.name} color={line.person.color} off={line.person.deactivated} beside />
          {/if}
          <span class="t line">{line.did} by <bdi>{line.name}</bdi></span>
          <span class="cnt">v{r.version}</span>
          <time class="cnt" datetime={r.at} title={fullTime(r.at)}>{ago(r.at, now)}</time>
          {#if i > 0 && restorable}
            <button
              type="button"
              class="btn s"
              aria-label="Restore v{r.version}"
              disabled={!live}
              title={live ? undefined : REFUSALS.offline}
              onclick={() => restore(r)}>Restore</button
            >
          {/if}
        </li>
      {/each}
    </ol>
  {/if}
</Overlay>

<style>
  ol {
    max-height: 480px;
    overflow: auto;
  }
  li {
    cursor: default;
  }
</style>
