<script lang="ts">
  // Toolbar Scan button; while scanning it shows live folder count and bytes found.
  import { store } from "../lib/store.svelte";
  import { bytes } from "../lib/format";
  import PixelIcon from "./PixelIcon.svelte";
  import PixelLoader from "./PixelLoader.svelte";
</script>

<button class="scan" class:primary={!store.scanning} onclick={() => store.scan()} disabled={store.scanning}>
  {#if store.scanning}
    <PixelLoader />
    <span class="num" role="status" aria-live="polite">
      {(store.progress?.dirs_seen ?? 0).toLocaleString()} folders · {bytes(store.progress?.bytes ?? 0)}
    </span>
  {:else}
    <PixelIcon name="search" size={12} />
    Scan
  {/if}
</button>

<style>
  .scan:disabled {
    opacity: 1;
    color: var(--fg-secondary);
  }
</style>
