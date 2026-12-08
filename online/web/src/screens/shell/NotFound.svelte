<script lang="ts">
  import { workspacePath } from '../../lib/route'

  let { slug }: { slug: string } = $props()
</script>

<!-- The prototype's answer for what doesn't exist or can't be seen, which look the same. -->
<div class="head"><h1>Not found</h1></div>
<div class="body">
  <div class="pad">
    <div class="empty">
      <h2>404 · Not found</h2>
      This doesn't exist, or you don't have access. The server answers the same way in both cases, so hidden projects,
      channels and pages can't be discovered by guessing links.
      <br /><br />
      <a class="btn" href={workspacePath(slug)}>Go to Home</a>
    </div>
  </div>
</div>

<style>
  h2 {
    margin: 0 0 6px;
  }
  .btn {
    color: inherit;
    text-decoration: none;
  }
</style>
