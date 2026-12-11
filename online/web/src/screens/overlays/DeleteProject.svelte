<script lang="ts">
  import { DELETE_NOTE } from '../../lib/manage-projects'
  import { REFUSALS } from '../../lib/state/store'
  import type { ProjectRecord } from '../../lib/types/ProjectRecord'
  import Overlay from '../../parts/Overlay.svelte'

  interface Props {
    project: ProjectRecord
    /** Changes can be made now. */
    live: boolean
    /** Delete Project chosen: the shell deletes it, and says where the page goes. */
    ondelete: () => void
    onclose: () => void
  }

  let { project, live, ondelete, onclose }: Props = $props()
</script>

<!-- "Delete …?" (M6's), asked before a project goes with everything in it, for everyone. The shell
     closes it once the project is gone or the person no longer manages it. -->
<Overlay {onclose}>
  {#snippet heading()}Delete “<bdi>{project.name}</bdi>”?{/snippet}
  <p>{DELETE_NOTE}</p>
  {#snippet footer()}
    <button type="button" class="btn" onclick={onclose}>Cancel</button>
    <button type="button" class="btn d" disabled={!live} title={live ? undefined : REFUSALS.offline} onclick={ondelete}
      >Delete Project</button
    >
  {/snippet}
</Overlay>
