<script lang="ts">
  import FolderTree from "@lucide/svelte/icons/folder-tree";
  import ListFilter from "@lucide/svelte/icons/list-filter";
  import Search from "@lucide/svelte/icons/search";
  import ShieldCheck from "@lucide/svelte/icons/shield-check";
  import type { Artifact, ArtifactKind, Safety } from "../lib/api";
  import { since } from "../lib/format";
  import { atLeast } from "../lib/group";
  import { providerStyle } from "../lib/providers";
  import { store } from "../lib/store.svelte";
  import ArtifactTable from "../components/ArtifactTable.svelte";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Page from "../components/Page.svelte";

  let { title, items }: { title: string; items: Artifact[] } = $props();

  const SAFETY: [Safety, string][] = [
    ["safe", "Safe"],
    ["review", "Review"],
    ["keep", "Keep"],
  ];
  const SIZES: [number, string][] = [
    [0, "Any size"],
    [1e6, "1 MB or more"],
    [1e7, "10 MB or more"],
    [1e8, "100 MB or more"],
    [1e9, "1 GB or more"],
  ];
  const KINDS: Record<ArtifactKind, string> = {
    dependencies: "Dependencies",
    build_output: "Build output",
    cache: "Cache",
    toolchain: "Toolchain",
    package: "Package",
    other: "Other",
  };

  // Empty lists mean "all". Persisted per view.
  interface Filters {
    safety: Safety[];
    minSize: number;
    kinds: ArtifactKind[];
    provider: string;
    staleOnly: boolean;
    byProject: boolean;
  }
  const DEFAULTS: Filters = { safety: [], minSize: 1e6, kinds: [], provider: "", staleOnly: false, byProject: false };
  const key = () => `vixist.filters.${title}`;
  function load(): Filters {
    try {
      return { ...DEFAULTS, ...JSON.parse(localStorage.getItem(key()) ?? "{}") };
    } catch {
      return { ...DEFAULTS };
    }
  }

  let f = $state<Filters>(load());
  let query = $state("");
  let menu = $state<{ x: number; y: number } | null>(null);
  let filterBtn: HTMLButtonElement;

  $effect(() => localStorage.setItem(key(), JSON.stringify(f)));

  const providers = $derived([...new Set(items.map((a) => a.provider))].sort());
  const kinds = $derived((Object.keys(KINDS) as ArtifactKind[]).filter((k) => items.some((a) => a.kind === k)));
  const filtered = $derived(
    f.safety.length > 0 || f.minSize !== DEFAULTS.minSize || f.kinds.length > 0 || !!f.provider || f.staleOnly,
  );
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const safety = new Set(f.safety);
    const kinds = new Set(f.kinds);
    const out = items.filter(
      (a) =>
        (!safety.size || safety.has(a.safety)) &&
        (!kinds.size || kinds.has(a.kind)) &&
        (!f.provider || a.provider === f.provider) &&
        (!f.staleOnly || a.stale) &&
        (!q || a.name.toLowerCase().includes(q) || a.path.toLowerCase().includes(q)),
    );
    return atLeast(out, f.minSize);
  });
  const isGlobal = $derived(title === "Global & caches");
  const loading = $derived(isGlobal ? store.loadingGlobal : store.loading);
  const subtitle = $derived.by(() => {
    if (!isGlobal) return undefined;
    const at = store.globalAt == null ? "" : `last updated ${since(store.globalAt)}`;
    if (store.loadingGlobal) return at ? `Updating…, ${at}` : "Updating…";
    return at ? at[0].toUpperCase() + at.slice(1) : undefined;
  });
  const safeShown = $derived(shown.filter((a) => a.safety === "safe"));

  const toggle = <T,>(list: T[], v: T) => (list.includes(v) ? list.filter((x) => x !== v) : [...list, v]);
  const menuItems = $derived<MenuItem[]>([
    { heading: "Safety" },
    ...SAFETY.map(([s, label]) => ({
      label,
      checked: f.safety.includes(s),
      keep: true,
      onselect: () => (f.safety = toggle(f.safety, s)),
    })),
    { separator: true },
    { heading: "Minimum size" },
    ...SIZES.map(([n, label]) => ({ label, checked: f.minSize === n, keep: true, onselect: () => (f.minSize = n) })),
    ...(kinds.length > 1
      ? [
          { separator: true } as const,
          { heading: "Kind" },
          ...kinds.map((k) => ({
            label: KINDS[k],
            checked: f.kinds.includes(k),
            keep: true,
            onselect: () => (f.kinds = toggle(f.kinds, k)),
          })),
        ]
      : []),
    { separator: true },
    { heading: "Provider" },
    { label: "All providers", checked: !f.provider, keep: true, onselect: () => (f.provider = "") },
    ...providers.map((p) => ({
      label: providerStyle(p).label,
      checked: f.provider === p,
      keep: true,
      onselect: () => (f.provider = p),
    })),
    { separator: true },
    { label: "Stale only", checked: f.staleOnly, keep: true, onselect: () => (f.staleOnly = !f.staleOnly) },
    { separator: true },
    { label: "Reset filters", disabled: !filtered, onselect: () => (f = { ...DEFAULTS, byProject: f.byProject }) },
  ]);

  function openFilter() {
    const r = filterBtn.getBoundingClientRect();
    menu = { x: r.right - 200, y: r.bottom + 6 };
  }

  function selectSafe() {
    for (const a of safeShown) store.selected.add(a.path);
  }
</script>

<Page {title} {subtitle} scroll={false}>
  {#snippet tools()}
    <label class="search">
      <Search size={14} />
      <input type="search" placeholder="Search" aria-label="Search name or path" bind:value={query} />
    </label>
    <button
      class="plain icon"
      aria-label="Select all safe"
      title="Select all safe ({safeShown.length.toLocaleString()})"
      disabled={!safeShown.length}
      onclick={selectSafe}
    >
      <ShieldCheck size={18} />
    </button>
    {#if title === "Projects"}
      <button
        class="plain icon"
        class:on={f.byProject}
        aria-label="By project"
        aria-pressed={f.byProject}
        title="By project"
        onclick={() => (f.byProject = !f.byProject)}
      >
        <FolderTree size={18} />
      </button>
    {/if}
    <button
      bind:this={filterBtn}
      class="plain icon filter"
      class:on={filtered}
      aria-label={filtered ? "Filter, active" : "Filter"}
      aria-haspopup="menu"
      aria-expanded={!!menu}
      title="Filter"
      onclick={openFilter}
    >
      <ListFilter size={18} />
      {#if filtered}<span class="dot" aria-hidden="true"></span>{/if}
    </button>
  {/snippet}
  <ArtifactTable
    items={shown}
    total={items.length}
    byProject={f.byProject && title === "Projects"}
    loading={loading ? (isGlobal ? "Listing global packages and caches…" : "Loading…") : undefined}
  />
</Page>

{#if menu}
  <Menu label="Filter" x={menu.x} y={menu.y} items={menuItems} onclose={() => (menu = null)} />
{/if}

<style>
  .search {
    position: relative;
    display: flex;
    align-items: center;
    color: var(--fg-tertiary);
  }
  .search :global(svg) {
    position: absolute;
    left: 9px;
    pointer-events: none;
  }
  .search input {
    width: 220px;
    padding-left: 28px;
  }
  button.on {
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .filter {
    position: relative;
  }
  .dot {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
  }
</style>
