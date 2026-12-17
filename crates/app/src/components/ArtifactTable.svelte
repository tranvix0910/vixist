<script lang="ts">
  // Sortable, filterable artifact table. Only the visible rows are rendered (fixed row height),
  // so 10k+ items scroll smoothly.
  import type { Artifact } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { ago, bytes } from "../lib/format";

  let { items }: { items: Artifact[] } = $props();

  const ROW = 26;
  const cols = [
    { key: "name", label: "Name" },
    { key: "provider", label: "Provider" },
    { key: "size", label: "Size" },
    { key: "version", label: "Version" },
    { key: "path", label: "Path" },
    { key: "last_used", label: "Last used" },
    { key: "stale", label: "Stale" },
  ] as const;
  type Key = (typeof cols)[number]["key"];

  let query = $state("");
  let provider = $state("");
  let staleOnly = $state(false);
  let sortKey = $state<Key>("size");
  let desc = $state(true);
  let scrollTop = $state(0);
  let height = $state(400);
  let anchor = -1;

  const providers = $derived([...new Set(items.map((a) => a.provider))].sort());
  const rows = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const out = items.filter(
      (a) =>
        (!provider || a.provider === provider) &&
        (!staleOnly || a.stale) &&
        (!q || a.name.toLowerCase().includes(q) || a.path.toLowerCase().includes(q)),
    );
    const k = sortKey;
    const dir = desc ? -1 : 1;
    return out.sort((a, b) => {
      const x = a[k] ?? "";
      const y = b[k] ?? "";
      return (x < y ? -1 : x > y ? 1 : 0) * dir;
    });
  });
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 5));
  const visible = $derived(rows.slice(start, start + Math.ceil(height / ROW) + 10));
  const selectedHere = $derived(rows.filter((a) => store.selected.has(a.path)));
  const allChecked = $derived(rows.length > 0 && selectedHere.length === rows.length);

  function sort(k: Key) {
    if (sortKey === k) desc = !desc;
    else [sortKey, desc] = [k, k === "size" || k === "last_used" || k === "stale"];
  }

  function toggle(i: number, e: MouseEvent | KeyboardEvent) {
    const on = !store.selected.has(rows[i].path);
    // Shift extends the selection from the last clicked row.
    const [from, to] = e.shiftKey && anchor >= 0 ? [Math.min(anchor, i), Math.max(anchor, i)] : [i, i];
    for (let j = from; j <= to; j++) on ? store.selected.add(rows[j].path) : store.selected.delete(rows[j].path);
    anchor = i;
  }

  function toggleAll() {
    const on = !allChecked;
    for (const a of rows) on ? store.selected.add(a.path) : store.selected.delete(a.path);
  }

  const sizeOf = (list: Artifact[]) => bytes(list.reduce((s, a) => s + a.size, 0));
</script>

<div class="toolbar">
  <input type="search" placeholder="Search name or path" aria-label="Search" bind:value={query} />
  <select aria-label="Provider" bind:value={provider}>
    <option value="">All providers</option>
    {#each providers as p}<option value={p}>{p}</option>{/each}
  </select>
  <label><input type="checkbox" bind:checked={staleOnly} /> Stale only</label>
  <span class="muted count">
    {rows.length.toLocaleString()} items, {sizeOf(rows)}
    {#if selectedHere.length}· {selectedHere.length.toLocaleString()} selected, {sizeOf(selectedHere)}{/if}
  </span>
</div>

<div class="table" role="grid" aria-rowcount={rows.length + 1}>
  <div class="row head" role="row">
    <span role="columnheader">
      <input type="checkbox" aria-label="Select all" checked={allChecked} onchange={toggleAll} />
    </span>
    {#each cols as c}
      <span role="columnheader" aria-sort={sortKey === c.key ? (desc ? "descending" : "ascending") : "none"}>
        <button class="sort" class:num={c.key === "size"} onclick={() => sort(c.key)}>
          {c.label}{sortKey === c.key ? (desc ? " ↓" : " ↑") : ""}
        </button>
      </span>
    {/each}
  </div>
  <div class="body" bind:clientHeight={height} onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}>
    <div style:height="{rows.length * ROW}px" style:position="relative">
      {#each visible as a, k (a.path)}
        {@const i = start + k}
        <div
          class="row"
          class:sel={store.selected.has(a.path)}
          role="row"
          aria-rowindex={i + 2}
          style:transform="translateY({i * ROW}px)"
        >
          <span role="gridcell">
            <input
              type="checkbox"
              aria-label="Select {a.name}"
              checked={store.selected.has(a.path)}
              onclick={(e) => {
                e.preventDefault();
                toggle(i, e);
              }}
            />
          </span>
          <span role="gridcell" class="truncate" title={a.name}>{a.name}</span>
          <span role="gridcell">{a.provider}</span>
          <span role="gridcell" class="num">{bytes(a.size)}</span>
          <span role="gridcell" class="truncate muted">{a.version ?? ""}</span>
          <span role="gridcell" class="truncate muted" title={a.path}>{a.path}</span>
          <span role="gridcell" class="muted">{ago(a.last_used)}</span>
          <span role="gridcell">{#if a.stale}<span class="tag">stale</span>{/if}</span>
        </div>
      {/each}
    </div>
    {#if !rows.length}<p class="muted empty">No items.</p>{/if}
  </div>
</div>

<style>
  .toolbar {
    display: flex;
    gap: 8px;
    align-items: center;
    margin: 12px 0 8px;
  }
  .toolbar input[type="search"] {
    width: 240px;
  }
  .toolbar label {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .count {
    margin-left: auto;
  }
  .table {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 200px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .row {
    display: grid;
    grid-template-columns: 28px minmax(120px, 2fr) 84px 76px 80px minmax(160px, 3fr) 76px 52px;
    gap: 8px;
    align-items: center;
    height: 26px;
    padding: 0 8px;
  }
  .body .row {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
  }
  .body .row:hover {
    background: var(--bg-hover);
  }
  .row.sel {
    background: var(--accent-soft);
  }
  .row.sel:hover {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .head {
    border-bottom: 1px solid var(--border);
    background: var(--bg-side);
  }
  .sort {
    width: 100%;
    padding: 0;
    border: 0;
    background: none;
    text-align: left;
    font-weight: 600;
    color: var(--fg-muted);
  }
  .sort.num {
    text-align: right;
  }
  .sort:hover:not(:disabled) {
    background: none;
    color: var(--fg);
  }
  .body {
    flex: 1;
    overflow-y: auto;
    position: relative;
  }
  .empty {
    position: absolute;
    top: 0;
    padding: 0 12px;
  }
  .tag {
    padding: 0 6px;
    border-radius: 9px;
    font-size: 11px;
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  input[type="checkbox"] {
    margin: 0;
    accent-color: var(--accent);
  }
</style>
