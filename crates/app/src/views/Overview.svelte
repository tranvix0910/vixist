<script lang="ts">
  import { store } from "../lib/store.svelte";
  import { bytes, since, sumBy } from "../lib/format";
  import DiskMap from "../components/DiskMap.svelte";
  import Page from "../components/Page.svelte";
  import PixelDonut from "../components/PixelDonut.svelte";
  import PixelHistory from "../components/PixelHistory.svelte";
  import ProviderIcon from "../components/ProviderIcon.svelte";
  import { providerStyle } from "../lib/providers";
  import PixelIcon from "../components/PixelIcon.svelte";
  import StatusLabel from "../components/StatusLabel.svelte";
  import PixelArt from "../components/PixelArt.svelte";
  import PixelLoader from "../components/PixelLoader.svelte";
  import PixelMeter from "../components/PixelMeter.svelte";

  const total = $derived(store.all.reduce((s, a) => s + a.size, 0));
  const byProvider = $derived(sumBy(store.all, (a) => a.provider));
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
    </div>
    <div class="panels">
      {#each { length: 2 } as _}<div class="card skel"><div class="skeleton" style="height: 220px"></div></div>{/each}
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
        <div class="side">
          {#if store.scanning}
            <div class="ring" role="status" aria-live="polite">
              <PixelLoader size={30} />
              <div class="scan-info">
                <span class="muted num">Scanning {(store.progress?.dirs_seen ?? 0).toLocaleString()} folders</span>
                <PixelMeter />
              </div>
            </div>
          {:else if neverScanned}
            <div class="cta">
              <p class="muted">Scan your projects to find node_modules, target, .venv and more.</p>
              <button class="primary large" onclick={() => store.scan()}>
                <PixelIcon name="search" size={18} /> Scan now
              </button>
            </div>
          {/if}
          {#if store.summary && !store.scanning && !safeItems.length}
            <div class="clean">
              <PixelArt name="sparkle" tone="ok" scatter={false} />
              <div>
                <strong>All clean</strong>
                <p class="muted">No safe items left to reclaim.</p>
              </div>
            </div>
          {/if}
          {#if safeItems.length}
            <button
              type="button"
              class="reclaim"
              onclick={reclaim}
              aria-label="Reclaimable {bytes(reclaimBytes)}: select {safeItems.length} safe items and review the clean"
            >
              <span class="reclaim-icon"><PixelIcon name="sparkle" size={18} /></span>
              <span class="reclaim-text">
                <span class="eyebrow">Reclaimable</span>
                <strong class="num">{bytes(reclaimBytes)}</strong>
              </span>
              <span class="reclaim-action">Clean {safeItems.length.toLocaleString()} safe items…</span>
            </button>
          {/if}
        </div>
      </div>
      {#if store.disk}
        <DiskMap total={store.disk.total} free={store.disk.free} tracked={total} reclaimable={reclaimBytes} />
      {/if}
    </section>

    <div class="panels">
      <PixelHistory />
      <PixelDonut />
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
              <span>{#if a.stale}<StatusLabel level="stale" />{/if}</span>
              <span style:--meter={providerStyle(a.provider).color}><PixelMeter value={a.size / top[0].size} /></span>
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
  .scan-info {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 190px;
  }
  .scan-info .num {
    text-align: left;
  }
  .side {
    display: flex;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .panels {
    display: grid;
    grid-template-columns: minmax(0, 3fr) minmax(320px, 2fr);
    gap: 12px;
    margin: 12px 0;
    flex: none;
  }
  /* The sidebar takes 220 px; below ~1100 px of window the panels get too narrow side by side. */
  @media (max-width: 1100px) {
    .panels {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  .skel {
    padding: 16px;
    border-radius: var(--r-panel);
  }
  .clean {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .reclaim {
    display: flex;
    height: auto;
    align-items: center;
    gap: 12px;
    padding: 10px 14px 10px 10px;
    font: inherit;
    color: inherit;
    text-align: left;
    border-radius: var(--r-card);
    background: var(--accent-softer);
    box-shadow: inset 0 0 0 0.5px color-mix(in srgb, var(--accent) 35%, transparent);
    cursor: pointer;
    transition:
      box-shadow var(--t-fast) ease-out,
      background-color var(--t-fast) ease-out;
  }
  .reclaim:hover {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 1px var(--accent-fill);
  }
  .reclaim:focus-visible {
    outline: 2px solid var(--accent-fill);
    outline-offset: 2px;
  }
  .reclaim-icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 9px;
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .reclaim-text {
    display: flex;
    flex-direction: column;
  }
  .reclaim-text strong {
    font-size: 18px;
    font-weight: 600;
    line-height: 1.15;
    text-align: left;
    color: var(--accent-text);
  }
  .reclaim-action {
    padding-left: 12px;
    border-left: 0.5px solid color-mix(in srgb, var(--accent) 30%, transparent);
    color: var(--accent-text);
    font-weight: 500;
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
  .size {
    font-weight: 500;
  }
</style>
