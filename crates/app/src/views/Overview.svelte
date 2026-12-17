<script lang="ts">
  import FolderCode from "@lucide/svelte/icons/folder-code";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import Package from "@lucide/svelte/icons/package";
  import ScanSearch from "@lucide/svelte/icons/scan-search";
  import Sparkles from "@lucide/svelte/icons/sparkles";
  import { store } from "../lib/store.svelte";
  import { bytes, since, sumBy } from "../lib/format";
  import { providerStyle } from "../lib/providers";
  import Page from "../components/Page.svelte";
  import ProviderIcon from "../components/ProviderIcon.svelte";

  const total = $derived(store.all.reduce((s, a) => s + a.size, 0));
  const byProvider = $derived(sumBy(store.all, (a) => a.provider));
  // Stacked bar: top providers plus one "Other" segment so the legend stays readable.
  const segments = $derived.by(() => {
    const top = byProvider.slice(0, 7).map(([id, size]) => ({ id, size, ...providerStyle(id) }));
    const rest = byProvider.slice(7).reduce((s, [, n]) => s + n, 0);
    return rest ? [...top, { id: "other", size: rest, ...providerStyle("other"), label: "Other" }] : top;
  });
  const sizeWhere = (f: (a: (typeof store.all)[number]) => boolean) =>
    store.all.reduce((s, a) => (f(a) ? s + a.size : s), 0);
  const cards = $derived([
    { label: "Global packages", icon: Package, size: sizeWhere((a) => a.scope.type === "global") },
    { label: "Caches", icon: HardDrive, size: sizeWhere((a) => a.scope.type === "cache") },
    { label: "Projects", icon: FolderCode, size: sizeWhere((a) => a.scope.type === "project") },
  ]);
  const safeItems = $derived(store.all.filter((a) => a.safety === "safe"));
  const reclaimBytes = $derived(safeItems.reduce((s, a) => s + a.size, 0));

  /** Select every Safe item and open the clean sheet; the sheet is the confirmation. */
  function reclaim() {
    const paths = safeItems.map((a) => a.path);
    if (!paths.length) return;
    store.selected.clear();
    paths.forEach((p) => store.selected.add(p));
    store.cleaning = paths;
  }
  const top = $derived([...store.all].sort((a, b) => b.size - a.size).slice(0, 10));
  const neverScanned = $derived(!store.scanning && !store.summary && !store.projects.length);
  const pct = (n: number) => (total ? Math.round((n / total) * 100) : 0);

  function select(path: string) {
    store.selected.has(path) ? store.selected.delete(path) : store.selected.add(path);
  }
</script>

<Page
  title="Overview"
  subtitle={store.summary
    ? `Last scan: ${store.summary.artifacts.toLocaleString()} items in ${(store.summary.elapsed_ms / 1000).toFixed(1)} s${store.summary.errors ? `, ${store.summary.errors} folders unreadable` : ""}`
    : undefined}
>
  {#if store.loading}
    <div class="hero card" aria-busy="true" aria-label="Loading">
      <div class="skeleton" style="width: 120px; height: 12px"></div>
      <div class="skeleton" style="width: 220px; height: 34px; margin-top: 10px"></div>
      <div class="skeleton" style="height: 10px; margin-top: 22px; border-radius: 5px"></div>
    </div>
    <div class="grid">
      {#each { length: 4 } as _}<div class="stat card"><div class="skeleton" style="height: 44px"></div></div>{/each}
    </div>
  {:else}
    <section class="hero card" aria-labelledby="total-label">
      <div class="hero-head">
        <div>
          <h2 id="total-label" class="eyebrow">Total disk usage</h2>
          <p class="total num">{bytes(total)}</p>
          <p class="muted">
            {store.all.length.toLocaleString()} items across {byProvider.length} providers{store.loadingGlobal
              ? store.globalAt == null
                ? ", listing global packages and caches…"
                : `, updating global packages and caches (last updated ${since(store.globalAt)})…`
              : ""}
          </p>
        </div>
        {#if store.scanning}
          <div class="ring" role="status" aria-live="polite">
            <svg viewBox="0 0 36 36" width="44" height="44" aria-hidden="true">
              <circle cx="18" cy="18" r="15" class="track" />
              <circle cx="18" cy="18" r="15" class="arc" />
            </svg>
            <span class="muted num">
              Scanning {(store.progress?.dirs_seen ?? 0).toLocaleString()} folders
            </span>
          </div>
        {:else if neverScanned}
          <div class="cta">
            <p class="muted">Scan your projects to find node_modules, target, .venv and more.</p>
            <button class="primary large" onclick={() => store.scan()}>
              <ScanSearch size={18} /> Scan now
            </button>
          </div>
        {/if}
      </div>

      {#if total}
        <div class="stack" role="img" aria-label="Size by provider">
          {#each segments as s (s.id)}
            <span style:flex-grow={s.size} style:background={s.color} title="{s.label}: {bytes(s.size)}"></span>
          {/each}
        </div>
        <ul class="legend">
          {#each segments as s (s.id)}
            <li>
              <span class="dot" style:background={s.color}></span>
              {s.label}
              <span class="muted num">{bytes(s.size)}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <div class="grid">
      {#each cards as c}
        {@const Icon = c.icon}
        <div class="stat card">
          <span class="stat-icon"><Icon size={16} /></span>
          <h2 class="eyebrow">{c.label}</h2>
          <strong class="num">{bytes(c.size)}</strong>
          <span class="secondary num">{pct(c.size)}% of total</span>
        </div>
      {/each}
      <button
        type="button"
        class="stat card reclaim"
        disabled={!safeItems.length}
        onclick={reclaim}
        aria-label="Reclaimable {bytes(reclaimBytes)}: select {safeItems.length} safe items and review the clean"
      >
        <span class="stat-icon"><Sparkles size={16} /></span>
        <h2 class="eyebrow">Reclaimable</h2>
        <strong class="num">{bytes(reclaimBytes)}</strong>
        <span class="secondary">
          {safeItems.length ? `Clean ${safeItems.length.toLocaleString()} safe items…` : "Nothing safe to delete"}
        </span>
      </button>
    </div>

    {#if top.length}
      <section class="top card" aria-labelledby="top-label">
        <h2 id="top-label" class="list-title">Largest items</h2>
        <ol>
          {#each top as a, i (a.path)}
            <li>
              <span class="rank num secondary">{i + 1}</span>
              <ProviderIcon provider={a.provider} size={22} />
              <span class="what">
                <span class="truncate">{a.name}</span>
                <span class="secondary truncate" title={a.path}>{a.path}</span>
              </span>
              <span>{#if a.stale}<span class="capsule">Stale</span>{/if}</span>
              <span class="bar" aria-hidden="true"><span style:width="{(a.size / top[0].size) * 100}%"></span></span>
              <span class="num size">{bytes(a.size)}</span>
              <input
                type="checkbox"
                aria-label="Select {a.name}"
                checked={store.selected.has(a.path)}
                disabled={a.safety === "keep"}
                title={a.safety === "keep" ? `Kept: ${a.safety_reason}` : undefined}
                onchange={() => select(a.path)}
              />
            </li>
          {/each}
        </ol>
      </section>
    {/if}
  {/if}
</Page>

<style>
  .hero {
    padding: 20px 22px;
    border-radius: var(--r-panel);
    flex: none;
  }
  .hero-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
  }
  .eyebrow {
    font-size: 11px;
    font-weight: 500;
    color: var(--fg-secondary);
  }
  .total {
    margin: 2px 0;
    font-size: 34px;
    font-weight: 700;
    letter-spacing: -0.02em;
    line-height: 1.1;
    text-align: left;
  }
  .cta {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 10px;
    max-width: 300px;
    text-align: right;
  }
  .ring {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .ring svg {
    animation: spin 1.1s linear infinite;
  }
  .ring circle {
    fill: none;
    stroke-width: 3.5;
  }
  .ring .track {
    stroke: var(--bg-active);
  }
  .ring .arc {
    stroke: var(--accent);
    stroke-linecap: round;
    stroke-dasharray: 28 100;
  }
  .stack {
    display: flex;
    gap: 2px;
    height: 12px;
    margin-top: 18px;
    border-radius: 6px;
    overflow: hidden;
  }
  .stack span {
    min-width: 3px;
    flex-basis: 0;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    margin: 12px 0 0;
    padding: 0;
    list-style: none;
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 12px;
    margin: 12px 0;
    flex: none;
  }
  .stat {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 14px 16px;
  }
  .stat strong {
    font-size: 20px;
    font-weight: 600;
  }
  .stat .num {
    text-align: left;
  }
  .stat-icon {
    position: absolute;
    top: 12px;
    right: 12px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 8px;
    color: var(--fg-secondary);
    background: var(--bg-hover);
  }
  .reclaim {
    font: inherit;
    color: inherit;
    text-align: left;
    align-items: stretch;
    justify-content: flex-start;
    width: 100%;
    height: 100%;
    min-width: 0;
    margin: 0;
    background: var(--bg-card);
    appearance: none;
    cursor: pointer;
    border: none;
    transition:
      box-shadow 150ms ease-out,
      background-color 150ms ease-out;
  }
  .reclaim:hover:not(:disabled) {
    background: color-mix(in srgb, var(--accent-softer) 100%, var(--bg-card));
    box-shadow:
      0 0 0 1px var(--accent-fill),
      var(--shadow-sm);
  }
  .reclaim:focus-visible {
    outline: 2px solid var(--accent-fill);
    outline-offset: 2px;
  }
  .reclaim:disabled {
    cursor: default;
  }
  .reclaim:not(:disabled) .secondary {
    color: var(--accent-text);
  }
  .reclaim strong {
    color: var(--accent-text);
  }
  .reclaim .stat-icon {
    color: var(--accent-text);
    background: var(--accent-soft);
  }

  .top {
    padding: 6px 0;
    flex: none;
  }
  .list-title {
    padding: 8px 16px 6px;
    font-size: 13px;
  }
  ol {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .top li {
    display: grid;
    grid-template-columns: 16px 22px minmax(0, 1fr) auto minmax(60px, 140px) 64px 16px;
    align-items: center;
    gap: 10px;
    padding: 6px 16px;
    border-top: 0.5px solid var(--separator);
  }
  .top li:first-child {
    border-top: 0;
  }
  .rank {
    text-align: right;
  }
  .what {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .bar {
    height: 4px;
    border-radius: 2px;
    background: var(--bg-hover);
  }
  .bar span {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: var(--accent);
  }
  .size {
    font-weight: 500;
  }
</style>
