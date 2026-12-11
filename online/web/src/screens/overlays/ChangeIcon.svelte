<script lang="ts">
  import type { Op } from '../../lib/state/ops'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import Popover from '../../parts/Popover.svelte'
  import IconPicker from './IconPicker.svelte'

  interface Props {
    project: ProjectRecord
    change: (op: Op) => boolean
    onclose: () => void
  }

  let { project, change, onclose }: Props = $props()

  /** Each pick is saved at once. */
  function pick(icon: string) {
    if (icon !== project.icon) change({ type: 'UpdateProject', id: project.id, patch: { icon } })
  }
</script>

<!-- Change Icon (the Mac app's): the picker under the project's icon in its header; every pick shows
     and is saved at once. -->
<!-- The keyboard starts in the emoji search, or on the icon picked now. -->
<Popover
  name="Change Icon"
  under={() => document.querySelector('[data-project-icon]')}
  first="input[type='search'], .cell[tabindex='0']"
  {onclose}
>
  <IconPicker icon={project.icon} onpick={pick} />
</Popover>
