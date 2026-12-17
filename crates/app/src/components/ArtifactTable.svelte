<script lang="ts">
  // Sortable, filterable artifact table in the macOS list style. Only the visible rows are
  // rendered (fixed row height), so 10k+ items scroll smoothly.
  // Selection: click selects one row, Cmd/Ctrl-click toggles, Shift-click selects a range.
  // Keys: arrows move (Shift extends), Space toggles, Cmd/Ctrl+A selects all, Escape clears,
  // Enter reveals, Cmd/Ctrl+Backspace or Delete cleans the selection.
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Trash from "@lucide/svelte/icons/trash";
  import type { Artifact } from "../lib/api";
  import { revealPath } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { ago, bytes } from "../lib/format";
  import { providerStyle } from "../lib/providers";
  import ProviderIcon from "./ProviderIcon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";

  let {
    items,
    query = "",
    provider = "",
    staleOnly = false,
  }: { items: Artifact[]; query?: string; provider?: string; staleOnly?: boolean } = $props();

  const ROW = 28;
  const cols = [
    { key: "name", label: "Name" },
    { key: "provider", label: "Provider" },
    { key: "size", label: "Size" },
    { key: "version", label: "Version" },
    { key: "path", label: "Path" },
    { key: "last_used", label: "Last used" },
    { key: "stale", label: "Status" },
  ] as const;
  type Key = (typeof cols)[number]["key"];

  const REVEAL = navigator.userAgent.includes("Windows") ? "Show in Explorer" : "Reveal in Finder";
  const uid = Math.random().toString(36).slice(2, 8);

  let sortKey = $state<Key>("size");
  let desc = $state(true);
  let scrollTop = $state(0);
  let height = $state(400);
  let body: HTMLDivElement;
  let grid: HTMLDivElement;
  let anchor = -1;
  let cursor = $state(-1);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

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
  const someChecked = $derived(selectedHere.length > 0 && !allChecked);
  const sizeOf = (list: Artifact[]) => bytes(list.reduce((s, a) => s + a.size, 0));

  // Keep the cursor valid when filters change.
  $effect(() => {
    if (cursor >= rows.length) cursor = rows.length - 1;
  });

  function sort(k: Key) {
    if (sortKey === k) desc = !desc;
    else [sortKey, desc] = [k, k === "size" || k === "last_used" || k === "stale"];
  }

  const has = (i: number) => store.selected.has(rows[i].path);
  function setRange(from: number, to: number, on: boolean) {
    const [a, b] = [Math.min(from, to), Math.max(from, to)];
    for (let j = a; j <= b; j++) on ? store.selected.add(rows[j].path) : store.selected.delete(rows[j].path);
  }

  /** Toggle one row; Shift extends from the anchor (the checkbox behaviour). */
  function toggle(i: number, shift: boolean) {
    const on = !has(i);
    shift && anchor >= 0 ? setRange(anchor, i, on) : setRange(i, i, on);
    anchor = cursor = i;
  }

  /** Finder-style row click. */
  function click(i: number, e: MouseEvent) {
    grid.focus({ preventScroll: true });
    if (e.metaKey || e.ctrlKey) toggle(i, false);
    else if (e.shiftKey && anchor >= 0) {
      store.selected.clear();
      setRange(anchor, i, true);
      cursor = i;
    } else {
      store.selected.clear();
      store.selected.add(rows[i].path);
      anchor = cursor = i;
    }
  }

  function toggleAll() {
    const on = !allChecked;
    for (const a of rows) on ? store.selected.add(a.path) : store.selected.delete(a.path);
  }

  function moveTo(i: number, extend: boolean) {
    if (!rows.length) return;
    i = Math.max(0, Math.min(rows.length - 1, i));
    if (extend) {
      if (anchor < 0) anchor = cursor < 0 ? i : cursor;
      store.selected.clear();
      setRange(anchor, i, true);
    }
    cursor = i;
    // Scroll the cursor row into view.
    const y = i * ROW;
    if (y < body.scrollTop) body.scrollTop = y;
    else if (y + ROW > body.scrollTop + height) body.scrollTop = y + ROW - height;
  }

  const reveal = (a: Artifact) => revealPath(a.path).catch((e) => (store.error = String(e)));
  const clean = (paths: string[]) => paths.length && (store.cleaning = paths);

  function keydown(e: KeyboardEvent) {
    if (e.target !== grid) return; // header checkbox and sort buttons handle their own keys
    const mod = e.metaKey || e.ctrlKey;
    const page = Math.max(1, Math.floor(height / ROW) - 1);
    const go: Record<string, number> = {
      ArrowDown: cursor + 1,
      ArrowUp: cursor < 0 ? 0 : cursor - 1,
      PageDown: cursor + page,
      PageUp: cursor - page,
      Home: 0,
      End: rows.length - 1,
    };
    if (e.key in go) {
      e.preventDefault();
      moveTo(go[e.key], e.shiftKey);
    } else if (e.key === " " && cursor >= 0) {
      e.preventDefault();
      toggle(cursor, e.shiftKey);
    } else if (mod && e.key.toLowerCase() === "a") {
      e.preventDefault();
      for (const a of rows) store.selected.add(a.path);
    } else if (e.key === "Escape" && store.selected.size) {
      e.preventDefault();
      store.selected.clear();
    } else if (e.key === "Enter" && cursor >= 0) {
      e.preventDefault();
      reveal(rows[cursor]);
    } else if ((mod && e.key === "Backspace") || e.key === "Delete") {
      e.preventDefault();
      clean(selectedHere.map((a) => a.path));
    } else if (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10")) {
      e.preventDefault();
      if (cursor < 0) return;
      const r = body.getBoundingClientRect();
      openMenu(cursor, r.left + 40, r.top + (cursor + 1) * ROW - body.scrollTop);
    }
  }

  function openMenu(i: number, x: number, y: number) {
    const a = rows[i];
    // Like Finder: right-clicking outside the selection targets just that row.
    if (!has(i)) {
      store.selected.clear();
      store.selected.add(a.path);
      anchor = i;
    }
    cursor = i;
    const targets = selectedHere.length ? selectedHere : [a];
    const n = targets.length;
    menu = {
      x,
      y,
      items: [
        { label: REVEAL, onselect: () => reveal(a) },
        { label: "Copy Path", onselect: () => navigator.clipboard?.writeText(a.path) },
        { separator: true },
        {
          label: n > 1 ? `Clean ${n} Items…` : "Clean…",
          danger: true,
          onselect: () => clean(targets.map((t) => t.path)),
        },
      ],
    };
  }
</script>

<div
  class="table card"
  role="grid"
  tabindex="0"
  aria-rowcount={rows.length + 1}
  aria-multiselectable="true"
  aria-label="Artifacts"
  aria-activedescendant={cursor >= 0 ? `${uid}-r${cursor}` : undefined}
  bind:this={grid}
  onkeydown={keydown}
  onfocus={(e) => e.target === grid && cursor < 0 && rows.length && (cursor = 0)}
>
  <div class="row head" role="row" aria-rowindex="1">
    <span role="columnheader" class="check">
      <input
        type="checkbox"
        aria-label="Select all"
        checked={allChecked}
        indeterminate={someChecked}
        onchange={toggleAll}
      />
    </span>
    {#each cols as c}
      <span role="columnheader" aria-sort={sortKey === c.key ? (desc ? "descending" : "ascending") : "none"}>
        <button class="sort" class:right={c.key === "size"} class:on={sortKey === c.key} onclick={() => sort(c.key)}>
          {c.label}
          <span class="chev" aria-hidden="true">
            {#if sortKey === c.key}{#if desc}<ChevronDown size={12} strokeWidth={2.25} />{:else}<ChevronUp
                  size={12}
                  strokeWidth={2.25}
                />{/if}{/if}
          </span>
        </button>
      </span>
    {/each}
    <span role="columnheader"><span class="sr-only">Actions</span></span>
  </div>
  <div
    class="body"
    bind:this={body}
    bind:clientHeight={height}
    role="rowgroup"
    onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}
  >
    <div style:height="{rows.length * ROW}px" style:position="relative">
      {#each visible as a, k (a.path)}
        {@const i = start + k}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id="{uid}-r{i}"
          class="row"
          class:alt={i % 2 === 1}
          class:sel={store.selected.has(a.path)}
          class:cursor={cursor === i}
          role="row"
          tabindex="-1"
          aria-rowindex={i + 2}
          aria-selected={store.selected.has(a.path)}
          style:transform="translateY({i * ROW}px)"
          onclick={(e) => click(i, e)}
          oncontextmenu={(e) => {
            e.preventDefault();
            openMenu(i, e.clientX, e.clientY);
          }}
        >
          <span role="gridcell" class="check">
            <input
              type="checkbox"
              tabindex="-1"
              aria-label="Select {a.name}"
              checked={store.selected.has(a.path)}
              onclick={(e) => {
                e.preventDefault();
                e.stopPropagation();
                toggle(i, e.shiftKey);
              }}
            />
          </span>
          <span role="gridcell" class="name">
            <ProviderIcon provider={a.provider} size={18} />
            <span class="truncate" title={a.name}>{a.name}</span>
          </span>
          <span role="gridcell" class="truncate muted">{providerStyle(a.provider).label}</span>
          <span role="gridcell" class="num">{bytes(a.size)}</span>
          <span role="gridcell" class="truncate muted">{a.version ?? ""}</span>
          <span role="gridcell" class="truncate muted" title={a.path}>{a.path}</span>
          <span role="gridcell" class="muted">{ago(a.last_used)}</span>
          <span role="gridcell">{#if a.stale}<span class="capsule">Stale</span>{/if}</span>
          <span role="gridcell" class="actions">
            <button
              class="plain icon"
              tabindex="-1"
              aria-label="{REVEAL}: {a.name}"
              title={REVEAL}
              onclick={(e) => {
                e.stopPropagation();
                reveal(a);
              }}><FolderOpen size={15} /></button
            >
            <button
              class="plain icon"
              tabindex="-1"
              aria-label="Clean {a.name}"
              title="Clean…"
              onclick={(e) => {
                e.stopPropagation();
                clean([a.path]);
              }}><Trash size={15} /></button
            >
          </span>
        </div>
      {/each}
    </div>
    {#if !rows.length}
      <div class="empty">
        <p>{items.length ? "No matching items" : "Nothing here yet"}</p>
        <p class="secondary">{items.length ? "Try a different search or filter." : "Run a scan to fill this list."}</p>
      </div>
    {/if}
  </div>
  <footer class="secondary" role="status">
    {rows.length.toLocaleString()} items, {sizeOf(rows)}
    {#if selectedHere.length}· {selectedHere.length.toLocaleString()} selected, {sizeOf(selectedHere)}{/if}
  </footer>
</div>

{#if menu}
  <Menu label="Item actions" x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}

<style>
  .table {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 200px;
    overflow: hidden;
  }
  .row {
    display: grid;
    grid-template-columns: 20px minmax(140px, 2.2fr) 84px 72px 72px minmax(150px, 3fr) 72px 52px 60px;
    gap: 10px;
    align-items: center;
    height: 28px;
    padding: 0 10px;
  }
  .head {
    height: 28px;
    border-bottom: 0.5px solid var(--separator);
  }
  .body .row {
    position: absolute;
    left: 0;
    right: 0;
    top: 0;
  }
  .body .row.alt {
    background: var(--row-alt);
  }
  .body .row:hover {
    background: var(--bg-hover);
  }
  .body .row.sel {
    background: var(--accent-soft);
  }
  /* Focused list: selected rows turn solid accent like an active macOS table. */
  .table:focus .row.sel {
    background: color-mix(in srgb, var(--accent) 24%, transparent);
  }
  .table:focus-visible .row.cursor {
    box-shadow: inset 0 0 0 2px var(--focus-ring);
    border-radius: 6px;
  }
  .table:focus {
    outline: none;
  }
  .table:focus-visible {
    box-shadow:
      0 0 0 3px var(--focus-ring),
      var(--shadow-sm);
  }
  .check {
    display: flex;
    align-items: center;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }
  .sort {
    width: 100%;
    height: 22px;
    justify-content: flex-start;
    gap: 2px;
    padding: 0;
    background: none;
    box-shadow: none;
    font-size: 11px;
    font-weight: 500;
    color: var(--fg-secondary);
  }
  .sort.right {
    justify-content: flex-end;
  }
  .sort.on {
    color: var(--fg);
  }
  .sort:hover:not(:disabled) {
    background: none;
    color: var(--fg);
  }
  .sort:active:not(:disabled) {
    transform: none;
  }
  .chev {
    display: inline-grid;
    width: 12px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 2px;
    opacity: 0;
    transition: opacity var(--t-fast) var(--ease);
  }
  .actions button {
    width: 24px;
    height: 22px;
    border-radius: 6px;
  }
  .row:hover .actions,
  .table:focus .row.cursor .actions {
    opacity: 1;
  }
  .body {
    flex: 1;
    overflow-y: auto;
    position: relative;
  }
  .empty {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    color: var(--fg-secondary);
  }
  .empty p:first-child {
    font-size: 15px;
    font-weight: 600;
  }
  footer {
    padding: 6px 12px;
    border-top: 0.5px solid var(--separator);
    font-variant-numeric: tabular-nums;
  }
</style>
