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
    /** One under another, for choices that say more than a word. */
    column?: boolean
  }

  let { name, labelledby, options, titles, value, onchange, column = false }: Props = $props()
</script>

<!-- One of a few choices (Settings, the Display menu, the New API Token dialog), as radio buttons:
     the arrow keys move between them, and a choice shows at once. -->
<div class={['choices', column && 'col']} role="radiogroup" aria-labelledby={labelledby}>
  {#each options as option (option)}
    <label
      ><input type="radio" {name} value={option} checked={option === value} onchange={() => onchange(option)} />
      {titles[option]}</label
    >
  {/each}
</div>
