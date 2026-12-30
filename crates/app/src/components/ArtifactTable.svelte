<script lang="ts">
  // Sortable artifact table in the macOS list style. Only the visible rows are rendered (fixed
  // row height), so 10k+ items scroll smoothly. Repeated hits per project collapse into an
  // expandable group row; `byProject` shows one expandable row per project root.
  // Selection: click selects one row, Cmd/Ctrl-click toggles, Shift-click selects a range.
  // A group row selects all its items. Keep items can never be selected.
  // Keys: arrows move (Shift extends), Right/Left expand/collapse, Space toggles, Cmd/Ctrl+A
  // selects all, Escape clears, Enter reveals (or expands a group), Cmd/Ctrl+Backspace or
  // Delete cleans the selection.
  import { SvelteSet } from "svelte/reactivity";
  import ChevronDown from "@lucide/svelte/icons/chevron-down";
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import ChevronUp from "@lucide/svelte/icons/chevron-up";
  import FolderCode from "@lucide/svelte/icons/folder-code";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Trash from "@lucide/svelte/icons/trash";
  import type { Artifact } from "../lib/api";
  import { revealPath } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { ago, bytes } from "../lib/format";
  import { byProject as groupByProject, flatten, isGroup, repeats, sortEntries, type Entry, type SortKey } from "../lib/group";
  import { providerStyle } from "../lib/providers";
  import ProviderIcon from "./ProviderIcon.svelte";
  import Menu, { type MenuItem } from "./Menu.svelte";

  let {
    items,
    total = items.length,
    byProject = false,
    loading,
  }: {
    items: Artifact[];
    total?: number;
    byProject?: boolean;
    /** Shown instead of the empty state while the list is still loading. */
    loading?: string;
  } = $props();

  const ROW = 28;
  const cols: { key: SortKey; label: string }[] = [
    { key: "name", label: "Name" },
    { key: "provider", label: "Provider" },
    { key: "size", label: "Size" },
    { key: "version", label: "Version" },
    { key: "path", label: "Path" },
    { key: "last_used", label: "Last used" },
    { key: "safety", label: "Status" },
  ];
  const SAFETY = { safe: "Safe", review: "Review", keep: "Keep" } as const;

  const REVEAL = navigator.userAgent.includes("Windows") ? "Show in Explorer" : "Reveal in Finder";
  const uid = Math.random().toString(36).slice(2, 8);

  let sortKey = $state<SortKey>("size");
  let desc = $state(true);
  let scrollTop = $state(0);
  let height = $state(400);
  let body: HTMLDivElement;
  let grid: HTMLDivElement;
  let anchor = -1;
  let cursor = $state(-1);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  const expanded = new SvelteSet<string>();

  const entries = $derived(sortEntries(byProject ? groupByProject(items) : repeats(items), sortKey, desc));
  const rows = $derived(flatten(entries, expanded));
  const start = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 5));
  const visible = $derived(rows.slice(start, start + Math.ceil(height / ROW) + 10));
  const selectable = $derived(items.filter((a) => a.safety !== "keep"));
  const selectedHere = $derived(selectable.filter((a) => store.selected.has(a.path)));
  const allChecked = $derived(selectable.length > 0 && selectedHere.length === selectable.length);
  const someChecked = $derived(selectedHere.length > 0 && !allChecked);
  const sizeOf = (list: Artifact[]) => bytes(list.reduce((s, a) => s + a.size, 0));

  /** Artifacts a row stands for that may be selected (never Keep). */
  const targets = (e: Entry) => (isGroup(e) ? e.items : [e]).filter((a) => a.safety !== "keep");
  const isSel = (e: Entry) => {
    const t = targets(e);
    return t.length > 0 && t.every((a) => store.selected.has(a.path));
  };
  const isPartial = (e: Entry) => isGroup(e) && !isSel(e) && e.items.some((a) => store.selected.has(a.path));

  // Keep the cursor valid when filters change.
  $effect(() => {
    if (cursor >= rows.length) cursor = rows.length - 1;
  });

  function sort(k: SortKey) {
    if (sortKey === k) desc = !desc;
    else [sortKey, desc] = [k, k === "size" || k === "last_used" || k === "safety"];
  }

  function setRange(from: number, to: number, on: boolean) {
    const [a, b] = [Math.min(from, to), Math.max(from, to)];
    for (let j = a; j <= b; j++)
      for (const t of targets(rows[j].e)) on ? store.selected.add(t.path) : store.selected.delete(t.path);
  }

  /** Toggle one row; Shift extends from the anchor (the checkbox behaviour). */
  function toggle(i: number, shift: boolean) {
    const on = !isSel(rows[i].e);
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
      setRange(i, i, true);
      anchor = cursor = i;
    }
  }

  function toggleAll() {
    const on = !allChecked;
    for (const a of selectable) on ? store.selected.add(a.path) : store.selected.delete(a.path);
  }

  function expand(i: number, open: boolean) {
    const e = rows[i]?.e;
    if (e && isGroup(e)) open ? expanded.add(e.key) : expanded.delete(e.key);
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

  const reveal = (path: string) => revealPath(path).catch((e) => (store.error = String(e)));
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
    const cur = rows[cursor]?.e;
    if (e.key in go) {
      e.preventDefault();
      moveTo(go[e.key], e.shiftKey);
    } else if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && cur) {
      e.preventDefault();
      if (isGroup(cur)) expand(cursor, e.key === "ArrowRight");
      else if (e.key === "ArrowLeft" && rows[cursor].depth > 0) {
        // Jump to the parent group row.
        let j = cursor;
        while (j > 0 && rows[j].depth >= rows[cursor].depth) j--;
        moveTo(j, false);
      }
    } else if (e.key === " " && cursor >= 0) {
      e.preventDefault();
      toggle(cursor, e.shiftKey);
    } else if (mod && e.key.toLowerCase() === "a") {
      e.preventDefault();
      for (const a of selectable) store.selected.add(a.path);
    } else if (e.key === "Escape" && store.selected.size) {
      e.preventDefault();
      store.selected.clear();
    } else if (e.key === "Enter" && cur) {
      e.preventDefault();
      isGroup(cur) ? expand(cursor, !expanded.has(cur.key)) : reveal(cur.path);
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
    const e = rows[i].e;
    // Like Finder: right-clicking outside the selection targets just that row.
    if (!isSel(e)) {
      store.selected.clear();
      setRange(i, i, true);
      anchor = i;
    }
    cursor = i;
    const paths = selectedHere.map((a) => a.path);
    const n = paths.length;
    menu = {
      x,
      y,
      items: [
        { label: REVEAL, onselect: () => reveal(e.path) },
        { label: "Copy Path", onselect: () => navigator.clipboard?.writeText(e.path) },
        ...(n
          ? [
              { separator: true } as const,
              { label: n > 1 ? `Clean ${n} Items…` : "Clean…", danger: true, onselect: () => clean(paths) },
            ]
          : []),
      ],
    };
  }
</script>

<div
  class="table card"
  role="treegrid"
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
        disabled={!selectable.length}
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
      {#each visible as { e: a, depth }, k (isGroup(a) ? a.key : a.path)}
        {@const i = start + k}
        {@const g = isGroup(a) ? a : null}
        {@const sel = isSel(a)}
        {@const canClean = targets(a).length > 0}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div
          id="{uid}-r{i}"
          class="row"
          class:alt={i % 2 === 1}
          class:sel
          class:cursor={cursor === i}
          role="row"
          tabindex="-1"
          aria-rowindex={i + 2}
          aria-level={depth + 1}
          aria-expanded={g ? expanded.has(g.key) : undefined}
          aria-selected={sel}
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
              checked={sel}
              indeterminate={isPartial(a)}
              disabled={!canClean}
              title={canClean ? undefined : "Kept items cannot be cleaned"}
              onclick={(e) => {
                // No preventDefault: the browser would then restore the old tick over the new state.
                e.stopPropagation();
                toggle(i, e.shiftKey);
              }}
            />
          </span>
          <span role="gridcell" class="name" style:padding-left="{depth * 18}px">
            {#if g}
              <button
                class="plain disclose"
                tabindex="-1"
                aria-label="{expanded.has(g.key) ? 'Collapse' : 'Expand'} {g.name}"
                onclick={(e) => {
                  e.stopPropagation();
                  expand(i, !expanded.has(g.key));
                }}
                ><ChevronRight size={13} strokeWidth={2.25} class={expanded.has(g.key) ? "open" : ""} /></button
              >
            {/if}
            {#if g?.project}<FolderCode size={18} class="folder" />{:else}<ProviderIcon provider={a.provider} size={18} />{/if}
            <span class="truncate" title={a.name}>{a.name}</span>
          </span>
          <span role="gridcell" class="truncate muted"
            >{g && !g.provider ? `${g.items.length.toLocaleString()} items` : providerStyle(a.provider).label}</span
          >
          <span role="gridcell" class="num">{bytes(a.size)}</span>
          <span role="gridcell" class="truncate muted">{isGroup(a) ? "" : (a.version ?? "")}</span>
          <span role="gridcell" class="truncate muted" title={a.path}>{a.path}</span>
          <span role="gridcell" class="muted">{ago(a.last_used)}</span>
          <span role="gridcell" class="status">
            {#if g}
              <span class="capsule {a.safety}" title="Worst level in this group">{SAFETY[a.safety]}</span>
            {:else if !isGroup(a)}
              <span class="capsule {a.safety}" title={a.safety_reason} {...{ "aria-description": a.safety_reason }}
                >{SAFETY[a.safety]}</span
              >
            {/if}
            {#if a.stale}<span class="capsule">Stale</span>{/if}
          </span>
          <span role="gridcell" class="actions">
            <button
              class="plain icon"
              tabindex="-1"
              aria-label="{REVEAL}: {a.name}"
              title={REVEAL}
              onclick={(e) => {
                e.stopPropagation();
                reveal(a.path);
              }}><FolderOpen size={15} /></button
            >
            {#if canClean}
              <button
                class="plain icon"
                tabindex="-1"
                aria-label="Clean {a.name}"
                title="Clean…"
                onclick={(e) => {
                  e.stopPropagation();
                  clean(targets(a).map((t) => t.path));
                }}><Trash size={15} /></button
              >
            {/if}
          </span>
        </div>
      {/each}
    </div>
    {#if !rows.length && !total && loading}
      <div class="empty" role="status" aria-live="polite">
        <LoaderCircle size={20} class="spin" />
        <p class="secondary">{loading}</p>
      </div>
    {:else if !rows.length}
      <div class="empty">
        <p>{total ? "No matching items" : "Nothing here yet"}</p>
        <p class="secondary">{total ? "Try a different search or filter." : "Run a scan to fill this list."}</p>
      </div>
    {/if}
  </div>
  <footer class="secondary" role="status">
    {items.length.toLocaleString()} items, {sizeOf(items)}
    {#if items.length < total}({(total - items.length).toLocaleString()} hidden by filters){/if}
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
    grid-template-columns: 20px minmax(140px, 2.2fr) 84px 72px 72px minmax(150px, 3fr) 72px 104px 60px;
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
  .status {
    display: flex;
    gap: 4px;
  }
  .disclose {
    display: grid;
    place-items: center;
    width: 16px;
    height: 18px;
    margin-right: -4px;
    padding: 0;
    color: var(--fg-secondary);
  }
  .disclose :global(svg) {
    transition: transform var(--t-fast) var(--ease);
  }
  .disclose :global(svg.open) {
    transform: rotate(90deg);
  }
  .name :global(.folder) {
    flex: none;
    color: var(--fg-secondary);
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
