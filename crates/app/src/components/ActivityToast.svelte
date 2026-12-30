<script lang="ts">
  // Toast for the last finished package operation; clicking it opens the Activity panel.
  import { store } from "../lib/store.svelte";
  import PixelIcon from "./PixelIcon.svelte";

  const r = $derived(store.toast!);
  const ok = $derived(r.outcome === "succeeded");
  const VERB = { install: "Installed", uninstall: "Uninstalled", upgrade: "Updated", purge: "Removed" };
  const text = $derived(
    ok
      ? `${VERB[r.op]} ${r.package.name}`
      : `${r.package.name}: ${r.outcome === "cancelled" ? "cancelled" : r.outcome === "timed_out" ? "timed out" : "failed"}`,
  );
</script>

<div class="toast glass" role="status" aria-live="polite">
  <span class:ok class:bad={!ok}>{#if ok}<PixelIcon name="check" size={18} />{:else}<PixelIcon name="x" size={18} />{/if}</span>
  <button class="link" onclick={() => ((store.activityOpen = true), (store.toast = null))}>{text}</button>
  <button class="plain icon" aria-label="Dismiss" onclick={() => (store.toast = null)}><PixelIcon name="x" size={12} /></button>
</div>

<style>
  .toast {
    position: absolute;
    right: 16px;
    bottom: 16px;
    z-index: 25;
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: min(420px, calc(100% - 32px));
    padding: 4px 4px 4px 12px;
    border-radius: var(--r-capsule);
    animation: rise var(--t-med) var(--ease);
  }
  .link {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    padding: 0 4px;
    background: transparent;
    box-shadow: none;
  }
  .link:hover:not(:disabled) {
    background: transparent;
    text-decoration: underline;
  }
  .ok {
    display: grid;
    color: var(--success);
  }
  .bad {
    display: grid;
    color: var(--danger);
  }
  .icon {
    border-radius: var(--r-capsule);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(8px);
    }
  }
</style>
