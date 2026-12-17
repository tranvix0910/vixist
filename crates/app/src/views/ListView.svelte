<script lang="ts">
  import ListFilter from "@lucide/svelte/icons/list-filter";
  import Search from "@lucide/svelte/icons/search";
  import type { Artifact } from "../lib/api";
  import { providerStyle } from "../lib/providers";
  import ArtifactTable from "../components/ArtifactTable.svelte";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Page from "../components/Page.svelte";

  let { title, items }: { title: string; items: Artifact[] } = $props();

  let query = $state("");
  let provider = $state("");
  let staleOnly = $state(false);
  let menu = $state<{ x: number; y: number } | null>(null);
  let filterBtn: HTMLButtonElement;

  const providers = $derived([...new Set(items.map((a) => a.provider))].sort());
  const filtered = $derived(!!provider || staleOnly);
  const menuItems = $derived<MenuItem[]>([
    { label: "All providers", checked: !provider, onselect: () => (provider = "") },
    ...providers.map((p) => ({ label: providerStyle(p).label, checked: provider === p, onselect: () => (provider = p) })),
    { separator: true },
    { label: "Stale only", checked: staleOnly, onselect: () => (staleOnly = !staleOnly) },
  ]);

  function openFilter() {
    const r = filterBtn.getBoundingClientRect();
    menu = { x: r.right - 200, y: r.bottom + 6 };
  }
</script>

<Page {title} scroll={false}>
  {#snippet tools()}
    <label class="search">
      <Search size={14} />
      <input type="search" placeholder="Search" aria-label="Search name or path" bind:value={query} />
    </label>
    <button
      bind:this={filterBtn}
      class="plain icon"
      class:on={filtered}
      aria-label="Filter"
      aria-haspopup="menu"
      aria-expanded={!!menu}
      title="Filter"
      onclick={openFilter}
    >
      <ListFilter size={18} />
    </button>
  {/snippet}
  <ArtifactTable {items} {query} {provider} {staleOnly} />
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
</style>
