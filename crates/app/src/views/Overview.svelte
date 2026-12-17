<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { bytes, scopeLabel, sumBy } from "../lib/format";

  const total = $derived(store.all.reduce((s, a) => s + a.size, 0));
  const byProvider = $derived(sumBy(store.all, (a) => a.provider));
  const byScope = $derived(sumBy(store.all, (a) => scopeLabel[a.scope.type]));
  const top = $derived([...store.all].sort((a, b) => b.size - a.size).slice(0, 10));
  const reclaim = $derived(
    store.all.filter((a) => a.scope.type === "cache" || (a.scope.type === "project" && a.stale)),
  );
  const reclaimBytes = $derived(reclaim.reduce((s, a) => s + a.size, 0));
  const max = $derived(byProvider[0]?.[1] ?? 1);
</script>

<header>
  <h1>Overview</h1>
  <button class="primary" onclick={() => store.scan()} disabled={store.scanning}>
    {store.scanning ? "Scanning..." : "Scan now"}
  </button>
</header>

<p class="status muted" role="status" aria-live="polite">
  {#if store.scanning}
    Scanning: {store.progress?.dirs_seen.toLocaleString() ?? 0} folders, {bytes(store.progress?.bytes ?? 0)} found
  {:else if store.summary}
    Last scan: {store.summary.artifacts.toLocaleString()} items in {(store.summary.elapsed_ms / 1000).toFixed(1)} s{store.summary
      .errors
      ? `, ${store.summary.errors} folders unreadable`
      : ""}
  {:else if store.loadingGlobal}
    Loading global packages and caches...
  {:else if !store.projects.length}
    Run a scan to find project artifacts under your scan roots.
  {/if}
</p>
{#if store.scanning}<div class="bar" aria-hidden="true"><span></span></div>{/if}

<section class="stats">
  <div class="stat">
    <h2>Total</h2>
    <strong>{bytes(total)}</strong>
    <span class="muted">{store.all.length.toLocaleString()} items</span>
  </div>
  <div class="stat">
    <h2>Reclaimable</h2>
    <strong class="accent">{bytes(reclaimBytes)}</strong>
    <span class="muted">caches and stale projects</span>
  </div>
  {#each byScope as [scope, size]}
    <div class="stat">
      <h2>{scope}</h2>
      <strong>{bytes(size)}</strong>
      <span class="muted">{total ? Math.round((size / total) * 100) : 0}%</span>
    </div>
  {/each}
</section>

<div class="cols">
  <section>
    <h2>By provider</h2>
    <ul class="bars">
      {#each byProvider as [provider, size]}
        <li>
          <span class="truncate">{provider}</span>
          <span class="track"><span style:width="{(size / max) * 100}%"></span></span>
          <span class="num">{bytes(size)}</span>
        </li>
      {:else}
        <li class="muted">{store.loadingGlobal ? "Loading..." : "Nothing found yet."}</li>
      {/each}
    </ul>
  </section>
  <section>
    <h2>Biggest items</h2>
    <ol class="top">
      {#each top as a (a.path)}
        <li>
          <span class="truncate" title={a.path}>{a.name} <span class="muted">{a.provider}</span></span>
          <span class="num">{bytes(a.size)}</span>
        </li>
      {/each}
    </ol>
  </section>
</div>

<style>
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .status {
    min-height: 1.4em;
    margin: 4px 0 8px;
  }
  .bar {
    height: 2px;
    background: var(--border);
    overflow: hidden;
    margin-bottom: 12px;
  }
  .bar span {
    display: block;
    width: 30%;
    height: 100%;
    background: var(--accent);
    animation: slide 1.2s linear infinite;
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(340%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span {
      animation: none;
      width: 100%;
    }
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 8px;
    margin-bottom: 24px;
  }
  .stat {
    display: flex;
    flex-direction: column;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .stat h2 {
    margin-bottom: 4px;
  }
  .stat strong {
    font-size: 20px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .accent {
    color: var(--accent-text);
  }
  .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 24px;
  }
  ul,
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  li {
    display: grid;
    gap: 8px;
    align-items: center;
    padding: 4px 0;
    border-bottom: 1px solid var(--border);
  }
  .bars li {
    grid-template-columns: 90px 1fr 70px;
  }
  .top li {
    grid-template-columns: 1fr auto;
  }
  .track {
    height: 6px;
    border-radius: 3px;
    background: var(--bg-hover);
  }
  .track span {
    display: block;
    height: 100%;
    border-radius: 3px;
    background: var(--accent);
  }
</style>
