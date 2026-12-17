<script lang="ts">
  import { onMount } from "svelte";
  import { store, views } from "./lib/store.svelte";
  import Overview from "./views/Overview.svelte";
  import ListView from "./views/ListView.svelte";
  import Treemap from "./views/Treemap.svelte";

  onMount(() => void store.init());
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
    {#if store.error}<p class="error" role="alert">{store.error}</p>{/if}
    {#if store.view === "Overview"}
      <Overview />
    {:else if store.view === "Projects"}
      <ListView title="Projects" items={store.projects} />
    {:else if store.view === "Global & caches"}
      <ListView title="Global & caches" items={store.global} />
    {:else if store.view === "Treemap"}
      <Treemap />
    {:else}
      <h1>{store.view}</h1>
      <p class="muted">Coming soon.</p>
    {/if}
  </main>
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
  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    padding: 16px 20px;
    overflow: auto;
  }
</style>
