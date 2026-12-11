<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { SYMBOL_DRAWINGS, UI_DRAWINGS } from '../../lib/drawings'
  import type { Op } from '../../lib/state/ops'
  import {
    add,
    dialValue,
    drag,
    draftOf,
    hexOf,
    hsbFromHex,
    hueSaturationAt,
    nearestHandle,
    NEUTRAL,
    noColor,
    PAGE_NAMES,
    pointOf,
    recolor,
    remove,
    sameTheme,
    startPage,
    SWATCHES,
    SWEEP,
    themeOf,
    type ThemeDraft,
  } from '../../lib/theme-editor'
  import { themePreview } from '../../lib/theme-preview.svelte'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import type { ThemeMode } from '../../lib/types/ThemeMode'
  import Icon from '../../parts/Icon.svelte'
  import Popover from '../../parts/Popover.svelte'

  interface Props {
    project: ProjectRecord
    change: (op: Op) => boolean
    onclose: () => void
  }

  let { project, change, onclose }: Props = $props()
  // The project as the editor opened it: what it shows and what closing compares with.
  const opened = untrack(() => project)
  let draft = $state.raw<ThemeDraft>(draftOf(opened, themePreview.themeOf(opened)))
  let page = $state(untrack(() => startPage(draft)))
  const theme = $derived(themeOf(draft))

  // The sidebar and the page show the draft as it changes.
  $effect(() => themePreview.show(opened.id, theme))

  // Closing saves the theme when it changed, however the editor goes (Escape, a click beside it,
  // another page or dialog), and the project's own theme shows again.
  onDestroy(() => {
    const last = themeOf(draft)
    if (!sameTheme(opened.theme, last) && !sameTheme(project.theme, last)) {
      change({ type: 'UpdateProject', id: opened.id, patch: { theme: last } })
    }
    themePreview.clear()
  })

  function edit(next: ThemeDraft) {
    draft = next
  }

  // The field's size, as the Mac app's: its center and the radius of full color.
  const FIELD_W = 312
  const FIELD_H = 230
  const center = [FIELD_W / 2, FIELD_H / 2] as const
  const radius = Math.min(FIELD_W, FIELD_H) / 2 - 18
  let field: HTMLElement
  let dots: HTMLCanvasElement
  let dragging: number | null = null

  // The dots, each the color under it, faintly.
  $effect(() => {
    const scale = devicePixelRatio || 1
    dots.width = FIELD_W * scale
    dots.height = FIELD_H * scale
    const g = dots.getContext('2d')
    if (g === null) return
    g.scale(scale, scale)
    g.globalAlpha = 0.55
    for (let y = 5.5; y < FIELD_H; y += 11) {
      for (let x = 5.5; x < FIELD_W; x += 11) {
        const [hue, saturation] = hueSaturationAt([x, y], center, radius)
        g.fillStyle = hexOf({ hue, saturation, brightness: 0.9 })
        g.beginPath()
        g.roundRect(x - 1, y - 1, 2, 2, 1)
        g.fill()
      }
    }
  })

  function at(e: PointerEvent): [number, number] {
    const box = field.getBoundingClientRect()
    return [e.clientX - box.left, e.clientY - box.top]
  }

  function press(e: PointerEvent) {
    if (e.button !== 0) return
    e.preventDefault()
    const index = nearestHandle(draft.handles, at(e), center, radius) ?? draft.selected
    field.setPointerCapture(e.pointerId)
    dragging = index
    draft = { ...draft, selected: index }
    move(e)
  }

  function move(e: PointerEvent) {
    if (dragging === null) return
    const [hue, saturation] = hueSaturationAt(at(e), center, radius)
    edit(drag(draft, dragging, hue, saturation))
  }

  /** A handle moved by keys: left and right turn its hue, up and down change how vivid it is. */
  function nudge(e: KeyboardEvent, index: number) {
    const h = draft.handles[index]!
    const by = e.shiftKey ? 5 : 1
    const steps: Record<string, [number, number]> = {
      ArrowLeft: [-by / 72, 0],
      ArrowRight: [by / 72, 0],
      ArrowUp: [0, by / 20],
      ArrowDown: [0, -by / 20],
    }
    const step = steps[e.key]
    if (step === undefined) return
    e.preventDefault()
    const hue = (((h.hue + step[0]) % 1) + 1) % 1
    edit(drag({ ...draft, selected: index }, index, hue, Math.min(1, Math.max(0, h.saturation + step[1]))))
  }

  // The intensity slider and the grain dial: dragged, or moved by keys.
  const THUMB_W = 22
  let slider: HTMLElement
  let dial: HTMLElement
  let turning: 'intensity' | 'grain' | null = null

  function pressSlider(e: PointerEvent, which: 'intensity' | 'grain') {
    if (e.button !== 0) return
    e.preventDefault()
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    ;(e.currentTarget as HTMLElement).focus()
    turning = which
    turn(e)
  }

  /** Intensity or grain, kept from 0 to 100. */
  function set(which: 'intensity' | 'grain', value: number) {
    const to = Math.round(Math.min(100, Math.max(0, value)))
    edit(which === 'intensity' ? { ...draft, intensity: to } : { ...draft, grain: to })
  }

  function turn(e: PointerEvent) {
    if (turning === 'intensity') {
      const box = slider.getBoundingClientRect()
      set('intensity', ((e.clientX - box.left - THUMB_W / 2) / Math.max(1, box.width - THUMB_W)) * 100)
    } else if (turning === 'grain') {
      const box = dial.getBoundingClientRect()
      set('grain', dialValue(e.clientX - (box.left + box.width / 2), box.top + box.height / 2 - e.clientY) * 100)
    }
  }

  function stepKeys(e: KeyboardEvent, which: 'intensity' | 'grain') {
    const now = draft[which]
    const by = e.shiftKey ? 10 : 1
    const targets: Record<string, number> = {
      ArrowLeft: now - by,
      ArrowDown: now - by,
      ArrowRight: now + by,
      ArrowUp: now + by,
      PageDown: now - 10,
      PageUp: now + 10,
      Home: 0,
      End: 100,
    }
    const to = targets[e.key]
    if (to === undefined) return
    e.preventDefault()
    set(which, to)
  }

  // The wave: how strongly the theme tints, a wave that grows with it, bright left of the thumb.
  const WAVE_W = 218
  const wave = $derived.by(() => {
    const value = draft.intensity / 100
    const amplitude = 11 * value
    const thumb = (WAVE_W - THUMB_W) * value + THUMB_W / 2
    const points = (from: number, to: number) => {
      const out: string[] = []
      for (let x = from; x <= to; x += 1) {
        const y = 28 + Math.sin(((x - 12) / 26) * 2 * Math.PI) * amplitude
        out.push(`${x},${y.toFixed(2)}`)
      }
      return out.length < 2 ? '' : `M${out.join('L')}`
    }
    return { lit: points(12, Math.min(thumb, WAVE_W - 12)), unlit: points(Math.max(12, thumb), WAVE_W - 12), thumb }
  })

  // The dial: 24 dots in a ring, lit up to its pointer.
  const DIAL = 76
  /** The point `r` from the dial's center, `angle` degrees clockwise from straight up. */
  const onDial = (angle: number, r: number) => ({
    angle,
    x: DIAL / 2 + Math.sin((angle * Math.PI) / 180) * r,
    y: DIAL / 2 - Math.cos((angle * Math.PI) / 180) * r,
  })
  const knob = $derived(onDial(((draft.grain / 100) * 2 - 1) * SWEEP, DIAL / 2 - 12))
  const ring = Array.from({ length: 24 }, (_, i) => onDial((i / 24) * 360 - 180, DIAL / 2 - 3))

  const MODES: [ThemeMode, string, string][] = [
    ['auto', 'Auto', SYMBOL_DRAWINGS.sparkles!],
    ['light', 'Light', SYMBOL_DRAWINGS['sun.max']!],
    ['dark', 'Dark', UI_DRAWINGS['moon-star']],
  ]
  const off = $derived(draft.intensity === 0)
  const current = $derived(off || draft.handles[0] === undefined ? null : hexOf(draft.handles[0]))
</script>

<!-- The theme editor (the Mac app's, Arc's): beside the sidebar over a page that isn't dimmed, so
     every change shows on the sidebar and the page at once. Light or Dark turns the editor too. -->
<Popover name="Edit Theme" under={() => null} scheme={draft.mode === 'auto' ? null : draft.mode} {onclose}>
  <div class="editor">
    <div class="well">
      <div class="modes" role="group" aria-label="Sidebar">
        {#each MODES as [mode, title, drawing] (mode)}
          <button
            type="button"
            class={['mode', draft.mode === mode && 'on']}
            {title}
            aria-label={title}
            aria-pressed={draft.mode === mode}
            onclick={() => edit({ ...draft, mode })}><Icon path={drawing} /></button
          >
        {/each}
      </div>
      <div
        class="field"
        role="group"
        aria-label="Colors"
        bind:this={field}
        onpointerdown={press}
        onpointermove={move}
        onpointerup={() => (dragging = null)}
        onpointercancel={() => (dragging = null)}
      >
        <canvas bind:this={dots} style:width="{FIELD_W}px" style:height="{FIELD_H}px" aria-hidden="true"></canvas>
        {#each draft.handles as h, i (i)}
          {@const [x, y] = pointOf(h, center, radius)}
          {@const size = i === 0 ? 42 : 30}
          <button
            type="button"
            class={['handle', i === draft.selected && 'on']}
            style:left="{x - size / 2}px"
            style:top="{y - size / 2}px"
            style:width="{size}px"
            style:height="{size}px"
            style:background={hexOf(h)}
            aria-label="Color {i + 1}: {hexOf(h)}"
            onpointerdown={(e) => e.currentTarget.focus()}
            onkeydown={(e) => nudge(e, i)}
          ></button>
        {/each}
      </div>
      <div class="pm">
        <button
          type="button"
          aria-label="Remove the selected color"
          title="Remove the selected color"
          disabled={draft.handles.length <= 1}
          onclick={() => edit(remove(draft))}><Icon path={UI_DRAWINGS.minus} /></button
        >
        <button
          type="button"
          aria-label="Add a color"
          title="Add a color"
          disabled={draft.handles.length >= 3}
          onclick={() => edit(add(draft))}><Icon name="plus" /></button
        >
      </div>
    </div>

    <div class="swatches">
      <div class="swrow">
        <button
          type="button"
          class="arrow"
          aria-label="Previous colors"
          disabled={page === 0}
          onclick={() => (page = Math.max(0, page - 1))}><Icon path={UI_DRAWINGS['chevron-left']} /></button
        >
        <div class="ring-row" role="group" aria-label="{PAGE_NAMES[page]} colors">
          {#if page === NEUTRAL}
            <button
              type="button"
              class={['ring', off && 'on']}
              aria-label="No color"
              title="No color"
              aria-pressed={off}
              onclick={() => edit(noColor(draft))}><span class="none"></span></button
            >
          {/if}
          {#each SWATCHES[page]! as hex (hex)}
            <button
              type="button"
              class={['ring', current === hex && 'on']}
              aria-label={hex}
              title={hex}
              aria-pressed={current === hex}
              onclick={() => edit(recolor(draft, hsbFromHex(hex)!))}><span style:background={hex}></span></button
            >
          {/each}
        </div>
        <button
          type="button"
          class="arrow"
          aria-label="Next colors"
          disabled={page === SWATCHES.length - 1}
          onclick={() => (page = Math.min(SWATCHES.length - 1, page + 1))}
          ><Icon path={UI_DRAWINGS['chevron-right']} /></button
        >
      </div>
      <div class="pages" aria-hidden="true">
        {#each SWATCHES as _, i (i)}<i class={[i === page && 'on']}></i>{/each}
      </div>
    </div>

    <div class="bottom">
      <div
        class="slider"
        role="slider"
        tabindex="0"
        aria-label="Intensity"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={draft.intensity}
        bind:this={slider}
        onpointerdown={(e) => pressSlider(e, 'intensity')}
        onpointermove={turn}
        onpointerup={() => (turning = null)}
        onpointercancel={() => (turning = null)}
        onkeydown={(e) => stepKeys(e, 'intensity')}
      >
        <span class="track"></span>
        <svg viewBox="0 0 {WAVE_W} 56" aria-hidden="true">
          <path class="lit" d={wave.lit} />
          <path class="unlit" d={wave.unlit} />
        </svg>
        <span class="thumb" style:left="{wave.thumb - THUMB_W / 2}px"></span>
      </div>
      <div
        class="dial"
        role="slider"
        tabindex="0"
        aria-label="Grain"
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={draft.grain}
        bind:this={dial}
        onpointerdown={(e) => pressSlider(e, 'grain')}
        onpointermove={turn}
        onpointerup={() => (turning = null)}
        onpointercancel={() => (turning = null)}
        onkeydown={(e) => stepKeys(e, 'grain')}
      >
        <svg viewBox="0 0 {DIAL} {DIAL}" aria-hidden="true">
          {#each ring as dot (dot.angle)}
            <circle class={[dot.angle >= -SWEEP && dot.angle <= knob.angle && 'lit']} cx={dot.x} cy={dot.y} r="2" />
          {/each}
          <circle class="inner" cx={DIAL / 2} cy={DIAL / 2} r={DIAL * 0.28} />
        </svg>
        <span class="knob" style:left="{knob.x - 4.5}px" style:top="{knob.y - 4.5}px"></span>
      </div>
    </div>
  </div>
</Popover>

<style>
  .editor {
    width: 340px;
    padding: 14px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .well {
    display: flex;
    flex-direction: column;
    align-items: center;
    border-radius: 14px;
    background: var(--hover);
  }
  .modes {
    display: flex;
    gap: 14px;
    padding-top: 12px;
  }
  .mode {
    width: 34px;
    height: 34px;
    border-radius: 6px;
    border: 2px solid transparent;
    background: none;
    display: grid;
    place-items: center;
    color: var(--mute);
  }
  .mode.on {
    border-color: var(--acc);
    color: var(--ink);
  }
  .mode :global(svg.i) {
    width: 15px;
    height: 15px;
  }
  .field {
    position: relative;
    width: 312px;
    height: 230px;
    touch-action: none;
    cursor: crosshair;
  }
  canvas {
    position: absolute;
    inset: 0;
  }
  .handle {
    position: absolute;
    border-radius: 50%;
    border: 3px solid #fff;
    padding: 0;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
    cursor: grab;
  }
  .handle.on {
    border-width: 5px;
    box-shadow: 0 4px 10px rgb(0 0 0 / 0.3);
  }
  .pm {
    display: flex;
    gap: 36px;
    padding-bottom: 10px;
  }
  .pm button,
  .arrow {
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 6px;
    background: none;
    display: grid;
    place-items: center;
    color: var(--mute);
  }
  .pm button:hover:not(:disabled) {
    background: var(--hover);
  }
  .pm button:disabled,
  .arrow:disabled {
    opacity: 0.35;
    cursor: default;
  }
  .pm :global(svg.i) {
    width: 14px;
    height: 14px;
  }
  .swatches {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .swrow {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 2px;
  }
  .arrow {
    width: 16px;
    height: 28px;
  }
  .arrow :global(svg.i) {
    width: 13px;
    height: 13px;
  }
  .ring-row {
    display: flex;
    gap: 2px;
  }
  .ring {
    flex: none;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    border: 2px solid transparent;
    background: none;
    padding: 0;
    display: grid;
    place-items: center;
  }
  .ring.on {
    border-color: color-mix(in srgb, var(--ink) 80%, transparent);
  }
  .ring span {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: 1px solid color-mix(in srgb, var(--ink) 15%, transparent);
  }
  .ring .none {
    border: 1.5px dashed var(--mute);
  }
  .pages {
    display: flex;
    justify-content: center;
    gap: 5px;
  }
  .pages i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--mute) 30%, transparent);
  }
  .pages i.on {
    background: color-mix(in srgb, var(--ink) 60%, transparent);
  }
  .bottom {
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .slider {
    position: relative;
    width: 218px;
    height: 56px;
    cursor: pointer;
    touch-action: none;
  }
  .track {
    position: absolute;
    left: 0;
    right: 0;
    top: 13px;
    height: 30px;
    border-radius: 15px;
    background: var(--hover);
  }
  .slider svg,
  .dial svg {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
  }
  .slider path {
    fill: none;
    stroke-width: 3.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .slider .lit {
    stroke: color-mix(in srgb, var(--ink) 65%, transparent);
  }
  .slider .unlit {
    stroke: color-mix(in srgb, var(--mute) 35%, transparent);
  }
  .thumb {
    position: absolute;
    top: 3px;
    width: 22px;
    height: 50px;
    border-radius: 11px;
    background: #fff;
    box-shadow: 0 2px 6px rgb(0 0 0 / 0.25);
  }
  .dial {
    position: relative;
    flex: none;
    width: 76px;
    height: 76px;
    cursor: pointer;
    touch-action: none;
  }
  .dial circle {
    fill: color-mix(in srgb, var(--mute) 30%, transparent);
  }
  .dial circle.lit {
    fill: color-mix(in srgb, var(--ink) 70%, transparent);
  }
  .dial .inner {
    fill: none;
    stroke: color-mix(in srgb, var(--mute) 50%, transparent);
  }
  .knob {
    position: absolute;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgb(0 0 0 / 0.3);
  }
</style>
