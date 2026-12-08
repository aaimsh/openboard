<script lang="ts">
  import { KIND_COLORS } from '../lib/colors'
  import { KIND_TITLES } from '../lib/state/model'
  import type { TaskKind } from '../lib/types/TaskKind'
  import Icon from './Icon.svelte'

  let { kind }: { kind: TaskKind } = $props()
</script>

<span
  class="kind"
  role="img"
  title={KIND_TITLES[kind]}
  aria-label={KIND_TITLES[kind]}
  style:background="{KIND_COLORS[kind]}22"
  style:color={KIND_COLORS[kind]}><Icon name={kind === 'task' ? 'check' : kind} /></span
>
