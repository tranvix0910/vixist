<script lang="ts">
  const views = ["Overview", "Projects", "Global & caches", "Treemap", "Settings"] as const;
  type View = (typeof views)[number];
  let current: View = $state("Overview");
</script>

<div class="shell">
  <nav aria-label="Main">
    <div class="brand">Vixist</div>
    {#each views as view}
      <button class:active={current === view} aria-current={current === view ? "page" : undefined} onclick={() => (current = view)}>
        {view}
      </button>
    {/each}
  </nav>
  <main>
    <h1>{current}</h1>
    <p>Coming soon.</p>
  </main>
</div>

<style>
  :global(html, body) {
    margin: 0;
    height: 100%;
    font-family: system-ui, -apple-system, "Segoe UI", sans-serif;
    color-scheme: light dark;
  }
  :global(#app) {
    height: 100%;
  }
  .shell {
    display: grid;
    grid-template-columns: 200px 1fr;
    height: 100%;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 16px 8px;
    border-right: 1px solid color-mix(in srgb, currentColor 15%, transparent);
  }
  .brand {
    font-weight: 700;
    padding: 0 12px 16px;
  }
  nav button {
    text-align: left;
    padding: 8px 12px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  nav button:hover,
  nav button.active {
    background: color-mix(in srgb, currentColor 10%, transparent);
  }
  main {
    padding: 24px 32px;
    overflow: auto;
  }
</style>
