<script lang="ts">
  import { onMount } from "svelte";
  import { store, views } from "./lib/store.svelte";
  import Overview from "./views/Overview.svelte";
  import ListView from "./views/ListView.svelte";
  import Treemap from "./views/Treemap.svelte";
  import SettingsView from "./views/Settings.svelte";
  import FullDiskAccess from "./components/FullDiskAccess.svelte";
  import CleanDialog from "./components/CleanDialog.svelte";
  import { bytes } from "./lib/format";

  let cleaning = $state<string[] | null>(null);
  const selectedBytes = $derived(
    store.all.reduce((s, a) => (store.selected.has(a.path) ? s + a.size : s), 0),
  );

  onMount(() => void store.init());
  $effect(() => {
    const theme = store.settings?.theme;
    if (theme === "system" || !theme) delete document.documentElement.dataset.theme;
    else document.documentElement.dataset.theme = theme;
  });
</script>

<div class="shell">
  <nav aria-label="Main">
    <div class="brand"><img src="/mark.svg" alt="" width="18" height="18" /> Vixist</div>
    {#each views as view}
      <button
        class:active={store.view === view}
        aria-current={store.view === view ? "page" : undefined}
        onclick={() => (store.view = view)}
      >
        {view}
      </button>
    {/each}
  </nav>
  <main>
    <FullDiskAccess />
    {#if store.error}<p class="error" role="alert">{store.error}</p>{/if}
    {#if store.view === "Overview"}
      <Overview />
    {:else if store.view === "Projects"}
      <ListView title="Projects" items={store.projects} />
    {:else if store.view === "Global & caches"}
      <ListView title="Global & caches" items={store.global} />
    {:else if store.view === "Treemap"}
      <Treemap />
    {:else if store.settings}
      <SettingsView />
    {/if}
    {#if store.selected.size}
      <div class="selbar" role="region" aria-label="Selection">
        <span>{store.selected.size.toLocaleString()} selected, {bytes(selectedBytes)}</span>
        <button onclick={() => store.selected.clear()}>Clear</button>
        <button class="primary" onclick={() => (cleaning = [...store.selected])}>Clean...</button>
      </div>
    {/if}
  </main>
  {#if cleaning}<CleanDialog paths={cleaning} onclose={() => (cleaning = null)} />{/if}
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 188px 1fr;
    height: 100%;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 12px 8px;
    background: var(--bg-side);
    border-right: 1px solid var(--border);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
    padding: 0 8px 12px;
  }
  nav button {
    text-align: left;
    padding: 5px 8px;
    border: 0;
    background: none;
  }
  nav button.active {
    background: var(--bg-active);
    font-weight: 500;
  }
  .selbar {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--bg-side);
  }
  .selbar span {
    margin-right: auto;
  }
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    padding: 16px 20px;
    overflow: auto;
  }
</style>
