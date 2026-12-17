<script lang="ts">
  import { hierarchy, treemap, treemapSquarify, type HierarchyRectangularNode } from "d3-hierarchy";
  import type { Artifact } from "../lib/api";
  import { revealPath } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { ago, bytes, scopeLabel } from "../lib/format";

  type Node = { name: string; children?: Node[]; artifact?: Artifact; size?: number };
  type Cell = HierarchyRectangularNode<Node>;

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
      .paddingInner(1)
      .paddingTop((d) => (d.depth === 1 && !provider ? 18 : 0))
      .round(true)(root);
    // Sub-pixel cells are invisible anyway; skipping them keeps full scans fast.
    return (root.descendants() as Cell[]).filter((c) => c.depth > 0 && c.x1 - c.x0 >= 1 && c.y1 - c.y0 >= 1);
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

  const fill = (c: Cell) =>
    c.data.artifact
      ? store.selected.has(c.data.artifact.path)
        ? "var(--accent)"
        : c.data.artifact.stale || c.data.artifact.scope.type === "cache"
          ? "color-mix(in srgb, var(--accent) 45%, var(--bg))"
          : "color-mix(in srgb, var(--accent) 22%, var(--bg))"
      : "var(--bg-side)";
</script>

<header>
  <h1>Treemap</h1>
  <nav class="crumbs" aria-label="Breadcrumb">
    <button class="link" onclick={() => (provider = null)} aria-current={provider ? undefined : "page"}>All</button>
    {#if provider}<span class="muted">/</span><span aria-current="page">{provider}</span>{/if}
  </nav>
  <span class="muted legend">Darker: caches and stale projects. Click a group to drill down, an item for details.</span>
</header>

<div class="wrap">
  <div class="map" bind:clientWidth={width} bind:clientHeight={height} role="presentation" onmouseleave={() => (hover = null)}>
    <svg {width} {height} role="tree" aria-label="Disk usage treemap">
      {#each cells as c}
        {@const w = c.x1 - c.x0}
        {@const h = c.y1 - c.y0}
        {@const big = w > 48 && h > 16}
        <g
          transform="translate({c.x0},{c.y0})"
          role="treeitem"
          aria-selected={c.data.artifact ? detail === c.data.artifact : undefined}
          aria-label="{c.data.name}, {bytes(c.value ?? 0)}"
          tabindex={big ? 0 : -1}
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
          <rect width={w} height={h} fill={fill(c)} class:group={!c.data.artifact} />
          {#if big}
            <text x="4" y="13" class:head={!c.data.artifact}>
              {c.data.name} <tspan class="size">{bytes(c.value ?? 0)}</tspan>
            </text>
          {/if}
        </g>
      {/each}
    </svg>
    {#if !cells.length}<p class="muted empty">Nothing to show. Run a scan first.</p>{/if}
    {#if hover}
      <div
        class="tip"
        role="tooltip"
        style:left="{Math.min(hover.x + 12, width - 260)}px"
        style:top="{Math.min(hover.y + 12, height - 60)}px"
      >
        <strong>{hover.cell.data.name}</strong>
        {bytes(hover.cell.value ?? 0)}
        {#if hover.cell.data.artifact}<div class="muted truncate">{hover.cell.data.artifact.path}</div>{/if}
      </div>
    {/if}
  </div>

  {#if detail}
    {@const a = detail}
    <aside aria-label="Details">
      <div class="aside-head">
        <h2>{a.name}</h2>
        <button class="link" aria-label="Close details" onclick={() => (detail = null)}>✕</button>
      </div>
      <dl>
        <dt>Size</dt>
        <dd>{bytes(a.size)}</dd>
        <dt>Provider</dt>
        <dd>{a.provider}</dd>
        <dt>Scope</dt>
        <dd>{scopeLabel[a.scope.type]}</dd>
        <dt>Kind</dt>
        <dd>{a.kind.replace("_", " ")}</dd>
        {#if a.version}<dt>Version</dt>
          <dd>{a.version}</dd>{/if}
        {#if a.last_used}<dt>Last used</dt>
          <dd>{ago(a.last_used)}{a.stale ? " (stale)" : ""}</dd>{/if}
        <dt>Path</dt>
        <dd class="path">{a.path}</dd>
      </dl>
      <div class="aside-actions">
        <button onclick={() => revealPath(a.path).catch((e) => (store.error = String(e)))}>Reveal</button>
        <button onclick={() => (store.selected.has(a.path) ? store.selected.delete(a.path) : store.selected.add(a.path))}>
          {store.selected.has(a.path) ? "Deselect" : "Select"}
        </button>
      </div>
    </aside>
  {/if}
</div>

<style>
  header {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 12px;
  }
  .crumbs {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .legend {
    margin-left: auto;
  }
  .link {
    border: 0;
    padding: 0 2px;
    background: none;
    color: var(--accent-text);
  }
  .link[aria-current="page"] {
    color: inherit;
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
    cursor: pointer;
    outline: none;
  }
  g:focus-visible rect {
    stroke: var(--fg);
    stroke-width: 2;
  }
  rect.group {
    stroke: var(--border);
  }
  g:hover > rect:not(.group) {
    filter: brightness(1.1);
  }
  text {
    font-size: 11px;
    fill: var(--fg);
    pointer-events: none;
  }
  text.head {
    font-weight: 600;
  }
  .size {
    fill: var(--fg-muted);
  }
  .tip {
    position: absolute;
    max-width: 260px;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg);
    box-shadow: 0 2px 8px rgb(0 0 0 / 15%);
    pointer-events: none;
  }
  .empty {
    position: absolute;
    inset: 0;
    margin: 0;
  }
  aside {
    width: 240px;
    flex: none;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: auto;
  }
  .aside-head {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }
  .aside-head h2 {
    color: var(--fg);
    font-size: 13px;
    word-break: break-all;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 8px;
    margin: 8px 0 12px;
  }
  dt {
    color: var(--fg-muted);
  }
  dd {
    margin: 0;
  }
  .path {
    word-break: break-all;
  }
  .aside-actions {
    display: flex;
    gap: 8px;
  }
</style>
