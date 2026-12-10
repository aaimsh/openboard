<script lang="ts">
  import { ApiError } from '../../lib/api'
  import { inviteCall, inviteRoles, newInvite, pick, roleIn, setRole, toggle, USES } from '../../lib/invite'
  import { isStaff } from '../../lib/people'
  import { shellContext } from '../../lib/shell-context'
  import { inviteLink, type MadeLink } from '../../lib/state/calls'
  import { projects } from '../../lib/state/query'
  import { REFUSALS } from '../../lib/state/store'
  import { toasts } from '../../lib/toasts'
  import type { ProjectRole } from '../../lib/types/ProjectRole'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import type { WorkspaceRole } from '../../lib/types/WorkspaceRole'
  import Icon from '../../parts/Icon.svelte'
  import Overlay from '../../parts/Overlay.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'

  interface Props {
    snap: Snapshot
    live: boolean
    onclose: () => void
  }

  let { snap, live, onclose }: Props = $props()
  const id = $props.id()
  const shell = shellContext()
  const form = $state(newInvite())
  const active = $derived(projects(snap)[0])
  const roles = $derived(inviteRoles(snap))
  const guest = $derived(form.role === 'guest')
  let error = $state('')
  let creating = $state(false)
  // Closed before the server answered: the link shows all the same (it is made, and shown only
  // once), and a refusal comes as a toast.
  let closed = false
  $effect(() => () => (closed = true))
  // Someone who stops being the owner or an admin can't invite: the dialog goes with the screen.
  $effect(() => {
    if (!isStaff(snap)) onclose()
  })

  /** A role picked for a project picks the project too; the menu goes back when it can't be. */
  function pickRole(e: Event & { currentTarget: HTMLSelectElement }, project: string) {
    pick(form, project, e.currentTarget.value as ProjectRole)
    e.currentTarget.value = roleIn(form, project)
  }

  async function create(e: SubmitEvent) {
    e.preventDefault()
    if (creating || !live) return
    const made = inviteCall(form, active.map((p) => p.id))
    if ('error' in made) {
      error = made.error
      return
    }
    error = ''
    creating = true
    try {
      const answer = await shell.call<MadeLink>(made.call)
      shell.open({ kind: 'invite-made', link: inviteLink(location.origin, answer.token) })
    } catch (e) {
      const why = e instanceof ApiError ? e.message : String(e)
      if (closed) toasts.show(why)
      else error = why
    } finally {
      creating = false
    }
  }
</script>

<!-- The prototype's invite sheet, with M3's rules: a role, the projects with a role in each (picking
     a role ticks the project), and how many times the link works. -->
<Overlay {onclose}>
  {#snippet heading()}Invite people{/snippet}
  <!-- A change clears the error: it may no longer be true. -->
  <form id="{id}-form" novalidate onsubmit={create} onchange={() => (error = '')}>
    <label class="f" for="{id}-role">Role</label>
    <select
      class="in"
      id="{id}-role"
      value={form.role}
      onchange={(e) => setRole(form, e.currentTarget.value as WorkspaceRole)}
    >
      {#each roles as { role, text } (role)}<option value={role}>{text}</option>{/each}
    </select>
    <div class="f" id="{id}-projects">Projects and their role</div>
    {#if active.length === 0}
      <p class="note">No projects yet.</p>
    {:else}
      <ul class="plain" aria-labelledby="{id}-projects">
        {#each active as p (p.id)}
          <li class="row">
            <label class="pick">
              <input type="checkbox" checked={form.chosen[p.id] === true} onchange={() => toggle(form, p.id)} />
              <ProjectGlyph project={p} size={16} />
              <span dir="auto">{p.name}</span>
              {#if p.visibility === 'private'}
                <span class="lock" role="img" title="Private" aria-label="Private"><Icon name="lock" /></span>
              {/if}
            </label>
            <select
              class="in role"
              aria-label="Role in {p.name}"
              value={roleIn(form, p.id)}
              onchange={(e) => pickRole(e, p.id)}
            >
              <option value="editor">editor</option>
              <option value="viewer">viewer</option>
              <option value="manager" disabled={guest}>manager</option>
            </select>
          </li>
        {/each}
      </ul>
      {#if guest}<p class="note">A guest can be editor or viewer, never manager.</p>{/if}
    {/if}
    <div class="row uses">
      <label for="{id}-uses">Can be used</label>
      <select class="in" id="{id}-uses" bind:value={form.maxUses}>
        {#each USES as { uses, text } (uses)}<option value={uses}>{text}</option>{/each}
      </select>
      <span>· expires in 7 days</span>
    </div>
    <div class="err" role="alert">{error}</div>
  </form>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn p" form="{id}-form" disabled={creating || !live} title={live ? undefined : REFUSALS.offline}
      >{creating ? 'Creating…' : 'Create link'}</button
    >
  {/snippet}
</Overlay>

<style>
  ul {
    margin: 0;
  }
  li {
    margin: 4px 0;
  }
  .pick {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .lock {
    display: inline-flex;
    color: var(--faint);
  }
  .in.role,
  .uses .in {
    width: auto;
    padding: 2px 6px;
  }
  /* The prototype's label.f, with the menu inside the line. */
  .uses {
    margin: 12px 0 0;
    font-size: 12px;
    font-weight: 600;
    color: var(--mute);
  }
</style>
