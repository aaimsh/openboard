<script lang="ts">
  import { accentLook } from '../../lib/colors'
  import { prefs } from '../../lib/prefs.svelte'
  import {
    ACCENT_TITLES,
    ACCENTS,
    APPEARANCE_TITLES,
    APPEARANCES,
    CARD_FIELD_TITLES,
    CARD_FIELDS,
    DENSITIES,
    DENSITY_TITLES,
    LAUNCH_TITLES,
    LAUNCHES,
    LAYOUT_TITLES,
    LAYOUTS,
    NEW_ITEMS,
    NEW_ITEMS_TITLES,
    PROJECT_THEMES,
    PROJECT_THEMES_TITLES,
    type CardField,
  } from '../../lib/settings'
  import { DONE_WINDOW_TITLES, DONE_WINDOWS } from '../../lib/state/query'
  import Choices from '../../parts/Choices.svelte'

  interface Props {
    /** Import… (Data), for the workspace's owner and admins only: it reaches everyone. */
    onimport?: () => void
  }

  let { onimport }: Props = $props()
  const id = $props.id()
  const s = $derived(prefs.now)

  function card(field: CardField, on: boolean) {
    prefs.set({ card: { ...s.card, [field]: on } })
  }
</script>

<!-- Settings (the Mac app's, M6): how the app looks and works in this browser, in its groups
     General, Appearance and Board. Each change shows at once, here and in the browser's other
     tabs, and is kept in the browser. The owner and admins have Data too: Import, for everyone. -->
<div class="head"><h1>Settings</h1><span class="note">In this browser only.</span></div>
<div class="body">
  <div class="pad settings">
    <h2>General</h2>
    <div class="set">
      <span class="n" id="{id}-launch">Open at launch</span>
      <div class="c">
        <Choices
          name="{id}-launch"
          labelledby="{id}-launch"
          options={LAUNCHES}
          titles={LAUNCH_TITLES}
          value={s.launch}
          onchange={(launch) => prefs.set({ launch })}
        />
      </div>
    </div>
    <div class="set">
      <span class="n" id="{id}-new">Add new work items to the</span>
      <div class="c">
        <Choices
          name="{id}-new"
          labelledby="{id}-new"
          options={NEW_ITEMS}
          titles={NEW_ITEMS_TITLES}
          value={s.new_items}
          onchange={(new_items) => prefs.set({ new_items })}
        />
      </div>
    </div>

    <h2>Appearance</h2>
    <div class="set">
      <span class="n" id="{id}-theme">Theme</span>
      <div class="c">
        <Choices
          name="{id}-theme"
          labelledby="{id}-theme"
          options={APPEARANCES}
          titles={APPEARANCE_TITLES}
          value={s.appearance}
          onchange={(appearance) => prefs.set({ appearance })}
        />
        <p class="note">System follows this device's light or dark mode.</p>
      </div>
    </div>
    <div class="set">
      <span class="n" id="{id}-accent">Accent color</span>
      <div class="c">
        <div class="swatches" role="radiogroup" aria-labelledby="{id}-accent">
          {#each ACCENTS as accent (accent)}
            <input
              type="radio"
              name="{id}-accent"
              value={accent}
              title={ACCENT_TITLES[accent]}
              aria-label={ACCENT_TITLES[accent]}
              style:--swatch={accentLook(accent).color}
              checked={accent === s.accent}
              onchange={() => prefs.set({ accent })}
            />
          {/each}
        </div>
      </div>
    </div>
    <div class="set">
      <span class="n" id="{id}-density">Card density</span>
      <div class="c">
        <Choices
          name="{id}-density"
          labelledby="{id}-density"
          options={DENSITIES}
          titles={DENSITY_TITLES}
          value={s.density}
          onchange={(density) => prefs.set({ density })}
        />
      </div>
    </div>
    <div class="set">
      <span class="n" id="{id}-themes">Project themes</span>
      <div class="c">
        <Choices
          name="{id}-themes"
          labelledby="{id}-themes"
          options={PROJECT_THEMES}
          titles={PROJECT_THEMES_TITLES}
          value={s.project_themes}
          onchange={(project_themes) => prefs.set({ project_themes })}
        />
        <p class="note">Each project's colors, intensity and grain are set in its Project Settings.</p>
      </div>
    </div>

    <h2>Board</h2>
    <div class="set">
      <span class="n" id="{id}-layout">Layout</span>
      <div class="c">
        <Choices
          name="{id}-layout"
          labelledby="{id}-layout"
          options={LAYOUTS}
          titles={LAYOUT_TITLES}
          value={s.layout}
          onchange={(layout) => prefs.set({ layout })}
        />
      </div>
    </div>
    <div class="set">
      <span class="n" id="{id}-card">Show on cards</span>
      <div class="c">
        <div class="checks" role="group" aria-labelledby="{id}-card">
          {#each CARD_FIELDS as field (field)}
            <label
              ><input type="checkbox" checked={s.card[field]} onchange={(e) => card(field, e.currentTarget.checked)} />
              {CARD_FIELD_TITLES[field]}</label
            >
          {/each}
        </div>
      </div>
    </div>
    <div class="set">
      <span class="n" id="{id}-backlog">Backlog</span>
      <div class="c">
        <label class="check"
          ><input
            type="checkbox"
            checked={s.backlog_column}
            onchange={(e) => prefs.set({ backlog_column: e.currentTarget.checked })}
          /> Show the Backlog as the first Kanban column</label
        >
      </div>
    </div>
    <div class="set">
      <span class="n" id="{id}-done">Done lanes show</span>
      <div class="c">
        <Choices
          name="{id}-done"
          labelledby="{id}-done"
          options={DONE_WINDOWS}
          titles={DONE_WINDOW_TITLES}
          value={s.done_window}
          onchange={(done_window) => prefs.set({ done_window })}
        />
        <p class="note">Older finished work items stay in the workspace; they are only hidden from the board.</p>
      </div>
    </div>

    {#if onimport}
      <!-- The Mac app's Data tab: what reaches the whole workspace. -->
      <h2>Data</h2>
      <div class="set">
        <span class="n">Import</span>
        <div class="c">
          <!-- In a row of its own, so the button keeps its own width. -->
          <div><button type="button" class="btn" onclick={onimport}>Import…</button></div>
          <p class="note">
            An export file from OpenBoard for Mac or another workspace: merged into this workspace, or replacing every
            project in it, for everyone.
          </p>
        </div>
      </div>
    {/if}
  </div>
</div>

<style>
  .head .note {
    margin: 0;
  }
  .settings {
    max-width: 760px;
  }
  h2 {
    font-size: 14px;
    font-weight: 600;
    margin: 24px 0 2px;
  }
  h2:first-child {
    margin-top: 0;
  }
  .set {
    display: flex;
    gap: 16px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }
  .set > .n {
    width: 200px;
    flex: none;
  }
  .set > .c {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .c .note {
    margin: 0;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  /* The Mac app's swatches: a circle of the color, ringed when chosen. */
  .swatches input {
    appearance: none;
    width: 24px;
    height: 24px;
    margin: 0;
    border-radius: 50%;
    border: 2px solid transparent;
    background: radial-gradient(circle, var(--swatch) 0 7.5px, transparent 8px);
    cursor: pointer;
  }
  .swatches input:checked {
    border-color: var(--ink);
  }
  @media (max-width: 640px) {
    .set {
      flex-direction: column;
      gap: 6px;
    }
    .set > .n {
      width: auto;
    }
  }
</style>
