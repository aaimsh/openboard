<script lang="ts" generics="T extends string">
  interface Props {
    /** The radio buttons' group: unique on the page. */
    name: string
    /** The id of what names the choice. */
    labelledby: string
    options: readonly T[]
    titles: Readonly<Record<T, string>>
    value: T
    onchange: (value: T) => void
  }

  let { name, labelledby, options, titles, value, onchange }: Props = $props()
</script>

<!-- One of a few choices (Settings, the Display menu), as radio buttons: the arrow keys move
     between them, and a choice shows at once. -->
<div class="choices" role="radiogroup" aria-labelledby={labelledby}>
  {#each options as option (option)}
    <label
      ><input type="radio" {name} value={option} checked={option === value} onchange={() => onchange(option)} />
      {titles[option]}</label
    >
  {/each}
</div>
