<script lang="ts">
  import { tick, untrack } from 'svelte'
  import { keyExample, settingsPatch } from '../../lib/project-settings'
  import type { Op } from '../../lib/state/ops'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import type { Snapshot } from '../../lib/types/Snapshot'
  import Overlay from '../../parts/Overlay.svelte'
  import ProjectGlyph from '../../parts/ProjectGlyph.svelte'
  import IconPicker from './IconPicker.svelte'

  interface Props {
    snap: Snapshot
    project: ProjectRecord
    change: (op: Op) => boolean
    onclose: () => void
    /** Saved, and the theme editor is wanted next. */
    ontheme: () => void
  }

  let { snap, project, change, onclose, ontheme }: Props = $props()
  const id = $props.id()
  // What the sheet holds until Save: the project as it was when it opened. Save sends what the
  // person changed since.
  const opened = untrack(() => ({ name: project.name, key: project.key, notes: project.notes, icon: project.icon }))
  let name = $state(opened.name)
  let key = $state(opened.key)
  let notes = $state(opened.notes)
  let icon = $state(opened.icon)
  let error = $state('')
  let nameField: HTMLInputElement
  let keyField: HTMLInputElement

  /** Saves what changed and closes; with `thenTheme`, the theme editor opens next. A refusal goes
   * back to the field at fault, to fix it. */
  async function save(thenTheme: boolean) {
    const made = settingsPatch(snap, project.id, { name, key, notes, icon }, opened)
    if ('why' in made) {
      error = made.why
      await tick()
      if (made.fault === 'name') nameField.focus()
      else if (made.fault === 'key') keyField.focus()
      return
    }
    error = ''
    const changed = Object.keys(made.patch).length > 0
    // Refused here (offline, or no longer allowed), the sheet stays open with what was typed.
    if (changed && !change({ type: 'UpdateProject', id: project.id, patch: made.patch })) return
    if (thenTheme) ontheme()
    else onclose()
  }
</script>

<!-- Project Settings (the Mac app's sheet): the name and key, what the project is for, its icon, and
     Edit Theme…. The icon shows as picked before it is saved. Return in the name or key saves. -->
<Overlay {onclose} first="#{id}-name">
  {#snippet heading()}Project Settings{/snippet}
  <form
    id="{id}-form"
    novalidate
    onsubmit={(e) => {
      e.preventDefault()
      void save(false)
    }}
  >
    <div class="who">
      <ProjectGlyph project={{ ...project, icon }} size={40} />
      <div class="name">
        <input
          class="in"
          id="{id}-name"
          dir="auto"
          placeholder="Project name"
          aria-label="Name"
          autocomplete="off"
          bind:value={name}
          bind:this={nameField}
        />
        <span class="note">{keyExample(project, key)}</span>
      </div>
    </div>
    <div class="row">
      <input
        class="in key"
        dir="ltr"
        placeholder="Key, like WEB"
        aria-label="Key"
        aria-describedby="{id}-key-note"
        autocomplete="off"
        autocapitalize="characters"
        spellcheck="false"
        bind:value={key}
        bind:this={keyField}
      />
      <span class="note" id="{id}-key-note">1 to 5 letters or digits, starting with a letter.</span>
    </div>
    <textarea
      class="in"
      dir="auto"
      rows="3"
      placeholder="What this project is for"
      aria-label="Notes"
      bind:value={notes}
    ></textarea>
    <span class="f" id="{id}-icon">Icon</span>
    <div class="icon" role="group" aria-labelledby="{id}-icon">
      <IconPicker {icon} onpick={(picked) => (icon = picked)} />
    </div>
    <div class="theme">
      <span class="f">Theme</span>
      <button type="button" class="btn" onclick={() => save(true)}>Edit Theme…</button>
    </div>
    <p class="note">Opens beside the sidebar: colors, light or dark, intensity, and grain, shown live.</p>
    <div class="err" role="alert">{error}</div>
  </form>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button class="btn p" form="{id}-form">Save</button>
  {/snippet}
</Overlay>

<style>
  .who {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .name {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .name input {
    font-size: 16px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
  }
  .key {
    width: 120px;
    text-transform: uppercase;
  }
  .key::placeholder {
    text-transform: none;
  }
  textarea {
    width: 100%;
    margin-top: 12px;
    resize: vertical;
  }
  .icon {
    display: flex;
    justify-content: center;
    border: 1px solid var(--line);
    border-radius: 10px;
    margin-top: 6px;
  }
  .theme {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 12px;
  }
  .theme .f {
    flex: 1;
    margin: 0;
  }
</style>
