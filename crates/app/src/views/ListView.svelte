<script lang="ts">
  import type { Snippet } from "svelte";
  import type { Artifact } from "../lib/api";
  import ArtifactTable from "../components/ArtifactTable.svelte";

  let { title, items, actions }: { title: string; items: Artifact[]; actions?: Snippet } = $props();
</script>

<header>
  <h1>{title}</h1>
  <div class="actions">{@render actions?.()}</div>
</header>
<ArtifactTable {items} />

<style>
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
</style>
