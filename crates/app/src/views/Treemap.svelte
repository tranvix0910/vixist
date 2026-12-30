<script lang="ts">
  import { hierarchy, treemap, treemapSquarify, type HierarchyRectangularNode } from "d3-hierarchy";
  import type { Artifact } from "../lib/api";
  import { revealPath } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { ago, bytes, scopeLabel } from "../lib/format";
  import { providerStyle } from "../lib/providers";
  import Page from "../components/Page.svelte";
  import ProviderIcon from "../components/ProviderIcon.svelte";
  import PixelIcon from "../components/PixelIcon.svelte";
  import StatusLabel from "../components/StatusLabel.svelte";
  import PixelArt from "../components/PixelArt.svelte";

  type Node = { name: string; children?: Node[]; artifact?: Artifact; size?: number };
  type Cell = HierarchyRectangularNode<Node>;

  const GAP = 3;
  const HEAD = 22;
  const REVEAL = navigator.userAgent.includes("Windows") ? "Show in Explorer" : "Reveal in Finder";

  let width = $state(0);
  let height = $state(0);
  let provider = $state<string | null>(null);
  let detail = $state<Artifact | null>(null);
  let hover = $state<{ cell: Cell; x: number; y: number } | null>(null);

  const tree = $derived.by((): Node => {
    const groups = new Map<string, Node[]>();
    for (const a of store.all) {
      if (provider && a.provider !== provider) continue;
      if (!groups.has(a.provider)) groups.set(a.provider, []);
      groups.get(a.provider)!.push({ name: a.name, artifact: a, size: a.size });
    }
    const children = [...groups].map(([name, children]) => ({ name, children }));
    return provider ? (children[0] ?? { name: provider, children: [] }) : { name: "All", children };
  });

  const cells = $derived.by(() => {
    if (!width || !height) return [];
    const root = hierarchy(tree)
      .sum((d) => d.size ?? 0)
      .sort((a, b) => (b.value ?? 0) - (a.value ?? 0));
    treemap<Node>()
      .tile(treemapSquarify)
      .size([width, height])
      .paddingInner(GAP)
      .paddingOuter((d) => (d.depth === 1 ? 2 : 0))
      .paddingTop((d) => (d.depth === 1 && !provider ? HEAD : d.depth === 1 ? 2 : 0))
      .round(true)(root);
    // Sub-pixel cells are invisible anyway; skipping them keeps full scans fast.
    return (root.descendants() as Cell[]).filter((c) => c.depth > 0 && c.x1 - c.x0 >= 2 && c.y1 - c.y0 >= 2);
  });

  function open(c: Cell) {
    if (c.data.artifact) detail = c.data.artifact;
    else provider = c.data.name;
  }

  function key(e: KeyboardEvent, c: Cell) {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      open(c);
    }
  }

  const providerOf = (c: Cell) => (c.data.artifact ? c.data.artifact.provider : c.data.name);
  /** Leaf tint: selected = accent, reclaimable (cache or stale) = stronger provider tint. */
  const fill = (c: Cell) => {
    const a = c.data.artifact;
    if (!a) return "var(--bg-hover)";
    if (store.selected.has(a.path)) return "var(--accent)";
    const pct = a.stale || a.scope.type === "cache" ? 58 : 32;
    return `color-mix(in srgb, ${providerStyle(a.provider).color} ${pct}%, var(--bg-content))`;
  };
  const radius = (w: number, h: number, depth: number) => Math.min(depth === 1 ? 12 : 8, w / 3, h / 3);
</script>

<Page title="Treemap" scroll={false}>
  {#snippet tools()}
    <nav class="crumbs glass" aria-label="Breadcrumb">
      <button class="crumb" onclick={() => (provider = null)} aria-current={provider ? undefined : "page"}>
        All items
      </button>
      {#if provider}
        <PixelIcon name="chevron-right" size={12} class="sep" />
        <span class="crumb current" aria-current="page">
          <ProviderIcon {provider} size={16} />
          {providerStyle(provider).label}
        </span>
      {/if}
    </nav>
  {/snippet}

  <p class="hint secondary">
    Brighter tiles are caches and stale projects. Click a group to drill down, an item for details.
  </p>
  <div class="wrap">
    <div
      class="map"
      bind:clientWidth={width}
      bind:clientHeight={height}
      role="presentation"
      onmouseleave={() => (hover = null)}
    >
      <svg {width} {height} role="tree" aria-label="Disk usage treemap">
        {#each cells as c}
          {@const w = c.x1 - c.x0}
          {@const h = c.y1 - c.y0}
          {@const group = !c.data.artifact}
          {@const label = group ? !provider && w > 60 : w > 56 && h > 34}
          <g
            transform="translate({c.x0},{c.y0})"
            role="treeitem"
            aria-selected={c.data.artifact ? detail === c.data.artifact : undefined}
            aria-label="{group ? providerStyle(c.data.name).label : c.data.name}, {bytes(c.value ?? 0)}"
            tabindex={w > 40 && h > 20 ? 0 : -1}
            class:group
            onclick={(e) => {
              e.stopPropagation();
              open(c);
            }}
            onkeydown={(e) => key(e, c)}
            onmousemove={(e) => {
              e.stopPropagation();
              hover = { cell: c, x: e.offsetX, y: e.offsetY };
            }}
          >
            <rect width={w} height={h} rx={radius(w, h, c.depth)} fill={fill(c)} />
            {#if label}
              <clipPath id="clip-{c.x0}-{c.y0}-{c.depth}">
                <rect width={w - 8} height={h} />
              </clipPath>
              <text
                x="8"
                y={group ? 15 : 17}
                class:head={group}
                class:on-accent={c.data.artifact && store.selected.has(c.data.artifact.path)}
                clip-path="url(#clip-{c.x0}-{c.y0}-{c.depth})"
              >
                {group ? providerStyle(c.data.name).label : c.data.name}
                {#if group || h > 48}<tspan class="size" x={group ? undefined : 8} dy={group ? 0 : 15}
                    >{group ? "  " : ""}{bytes(c.value ?? 0)}</tspan
                  >{/if}
              </text>
            {/if}
          </g>
        {/each}
      </svg>
      {#if !cells.length && !store.all.length && (store.loading || store.loadingGlobal)}
        <div class="empty" role="status" aria-live="polite">
          <PixelArt name="hourglass" />
          <p class="secondary">Listing global packages and caches…</p>
        </div>
      {:else if !cells.length}
        <div class="empty">
          <PixelArt name="treemap" />
          <p>Nothing to show</p>
          <p class="secondary">Run a scan first.</p>
        </div>
      {/if}
      {#if hover}
        {@const hp = providerOf(hover.cell)}
        <div
          class="tip glass"
          role="tooltip"
          style:left="{Math.max(4, Math.min(hover.x + 14, width - 270))}px"
          style:top="{Math.max(4, Math.min(hover.y + 14, height - 70))}px"
        >
          <div class="tip-head">
            <ProviderIcon provider={hp} size={16} />
            <strong class="truncate">{hover.cell.data.artifact ? hover.cell.data.name : providerStyle(hp).label}</strong>
            <span class="num">{bytes(hover.cell.value ?? 0)}</span>
          </div>
          {#if hover.cell.data.artifact}
            <div class="secondary truncate">{hover.cell.data.artifact.path}</div>
          {:else}
            <div class="secondary">{(hover.cell.children?.length ?? 0).toLocaleString()} items</div>
          {/if}
        </div>
      {/if}
    </div>

    {#if detail}
      {@const a = detail}
      <aside class="card" aria-label="Details">
        <div class="aside-head">
          <ProviderIcon provider={a.provider} size={28} />
          <h2>{a.name}</h2>
          <button class="plain icon" aria-label="Close details" onclick={() => (detail = null)}><PixelIcon name="x" size={12} /></button>
        </div>
        <p class="big num">{bytes(a.size)}</p>
        <dl>
          <dt>Provider</dt>
          <dd>{providerStyle(a.provider).label}</dd>
          <dt>Scope</dt>
          <dd>{scopeLabel[a.scope.type]}</dd>
          <dt>Kind</dt>
          <dd>{a.kind.replace("_", " ")}</dd>
          {#if a.version}<dt>Version</dt>
            <dd>{a.version}</dd>{/if}
          {#if a.last_used}<dt>Last used</dt>
            <dd>{ago(a.last_used)} {#if a.stale}<StatusLabel level="stale" />{/if}</dd>{/if}
          <dt>Path</dt>
          <dd class="path">{a.path}</dd>
        </dl>
        <div class="aside-actions">
          <button onclick={() => revealPath(a.path).catch((e) => (store.error = String(e)))}>
            <PixelIcon name="folder-open" size={12} />
            {REVEAL}
          </button>
          <button
            class:primary={!store.selected.has(a.path)}
            disabled={a.safety === "keep" && !store.selected.has(a.path)}
            title={a.safety === "keep" ? `Kept: ${a.safety_reason}` : undefined}
            onclick={() => (store.selected.has(a.path) ? store.selected.delete(a.path) : store.selected.add(a.path))}
          >
            {store.selected.has(a.path) ? "Deselect" : "Select"}
          </button>
        </div>
      </aside>
    {/if}
  </div>
</Page>

<style>
  .crumbs {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 28px;
    padding: 0 4px;
    border-radius: var(--r-capsule);
    box-shadow:
      inset 0 1px 0 var(--glass-highlight),
      0 0 0 0.5px var(--glass-border),
      var(--shadow-sm);
  }
  .crumbs :global(.sep) {
    color: var(--fg-tertiary);
  }
  .crumb {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 22px;
    padding: 0 10px;
    border-radius: var(--r-capsule);
    background: none;
    box-shadow: none;
    font-weight: 500;
    color: var(--accent-text);
  }
  .crumb[aria-current="page"],
  .crumb.current {
    color: var(--fg);
  }
  .hint {
    margin: -4px 0 10px;
    flex: none;
  }
  .wrap {
    display: flex;
    gap: 12px;
    flex: 1;
    min-height: 300px;
  }
  .map {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
  }
  svg {
    position: absolute;
    inset: 0;
    display: block;
  }
  g {
    outline: none;
  }
  g rect {
    transition: filter var(--t-fast) var(--ease);
  }
  g:focus-visible > rect:first-child {
    stroke: var(--accent);
    stroke-width: 3;
  }
  g:not(.group):hover > rect:first-child {
    filter: brightness(1.08) saturate(1.1);
  }
  text {
    font-size: 11px;
    font-weight: 500;
    fill: var(--fg);
    pointer-events: none;
  }
  text.head {
    font-weight: 600;
  }
  text.on-accent {
    fill: #fff;
  }
  .size {
    fill: var(--fg);
    fill-opacity: 0.72;
    font-weight: 400;
    font-variant-numeric: tabular-nums;
  }
  text.on-accent .size {
    fill: rgb(255 255 255 / 85%);
  }
  .tip {
    position: absolute;
    z-index: 5;
    width: 260px;
    padding: 8px 10px;
    border-radius: 12px;
    background: var(--glass-bg-strong);
    pointer-events: none;
  }
  .tip-head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .tip-head strong {
    flex: 1;
  }
  .empty {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    color: var(--fg-secondary);
  }
  .empty p:first-of-type {
    margin-top: 14px;
    font-size: 15px;
    font-weight: 600;
  }
  aside {
    width: 260px;
    flex: none;
    padding: 14px;
    overflow: auto;
    animation: in var(--t-med) var(--ease);
  }
  @keyframes in {
    from {
      opacity: 0;
      transform: translateX(8px);
    }
  }
  .aside-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .aside-head h2 {
    flex: 1;
    font-size: 13px;
    word-break: break-all;
  }
  .big {
    margin: 10px 0 4px;
    font-size: 22px;
    font-weight: 700;
    text-align: left;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 10px;
    margin: 8px 0 14px;
  }
  dt {
    color: var(--fg-secondary);
  }
  dd {
    margin: 0;
  }
  .path {
    word-break: break-all;
    -webkit-user-select: text;
    user-select: text;
  }
  .aside-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
