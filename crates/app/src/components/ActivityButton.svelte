<script lang="ts">
  // Toolbar button for the Activity panel; the badge counts queued and running jobs.
  import { store } from "../lib/store.svelte";
  import PixelIcon from "./PixelIcon.svelte";

  const n = $derived(store.jobs.size);
</script>

<button
  class="plain icon act"
  class:on={store.activityOpen}
  aria-label={n ? `Activity, ${n} operation${n === 1 ? "" : "s"} in progress` : "Activity"}
  aria-expanded={store.activityOpen}
  aria-controls="activity-panel"
  title="Activity"
  onclick={() => (store.activityOpen = !store.activityOpen)}
>
  <PixelIcon name="terminal" size={18} />
  {#if n}<span class="badge num" aria-hidden="true">{n}</span>{/if}
</button>

<style>
  .act {
    position: relative;
  }
  .act.on {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .badge {
    position: absolute;
    top: 0;
    right: -2px;
    min-width: 15px;
    height: 15px;
    padding: 0 4px;
    border-radius: var(--r-capsule);
    font-size: 10px;
    font-weight: 600;
    line-height: 15px;
    text-align: center;
    color: #fff;
    background: var(--accent-fill);
    box-shadow: 0 0 0 1.5px var(--bg-content);
  }
</style>
