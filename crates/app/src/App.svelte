<script lang="ts">
  import { onMount } from "svelte";
  import { setLucideProps } from "@lucide/svelte/context";
  import ChartPie from "@lucide/svelte/icons/chart-pie";
  import FolderCode from "@lucide/svelte/icons/folder-code";
  import HardDrive from "@lucide/svelte/icons/hard-drive";
  import LayoutGrid from "@lucide/svelte/icons/layout-grid";
  import Package from "@lucide/svelte/icons/package";
  import Settings from "@lucide/svelte/icons/settings";
  import X from "@lucide/svelte/icons/x";
  import { isTauri } from "./lib/api";
  import { store, type View } from "./lib/store.svelte";
  import Overview from "./views/Overview.svelte";
  import ListView from "./views/ListView.svelte";
  import Treemap from "./views/Treemap.svelte";
  import SettingsView from "./views/Settings.svelte";
  import Packages from "./views/Packages.svelte";
  import CleanDialog from "./components/CleanDialog.svelte";
  import ActivityPanel from "./components/ActivityPanel.svelte";
  import ActivityToast from "./components/ActivityToast.svelte";
  import { bytes } from "./lib/format";

  // SF Symbols "regular" weight is close to a 1.75 stroke at 16px.
  setLucideProps({ size: 16, strokeWidth: 1.75 });

  const sections: { title: string; items: { view: View; icon: typeof ChartPie }[] }[] = [
    {
      title: "Library",
      items: [
        { view: "Overview", icon: ChartPie },
        { view: "Projects", icon: FolderCode },
        { view: "Global & caches", icon: HardDrive },
        { view: "Packages", icon: Package },
      ],
    },
    {
      title: "Tools",
      items: [
        { view: "Treemap", icon: LayoutGrid },
        { view: "Settings", icon: Settings },
      ],
    },
  ];

  const sizeOf = (v: View) =>
    v === "Projects"
      ? store.projects.reduce((s, a) => s + a.size, 0)
      : v === "Global & caches"
        ? store.global.reduce((s, a) => s + a.size, 0)
        : 0;

  const selectedBytes = $derived(store.all.reduce((s, a) => (store.selected.has(a.path) ? s + a.size : s), 0));

  const ua = navigator.userAgent;
  const root = document.documentElement;
  root.classList.toggle("native", isTauri);
  root.classList.toggle("mac", ua.includes("Mac"));
  root.classList.toggle("win", ua.includes("Windows"));

  onMount(() => void store.init());
  $effect(() => {
    const theme = store.settings?.theme;
    if (theme === "system" || !theme) delete root.dataset.theme;
    else root.dataset.theme = theme;
    // Keep the native sidebar material in step with a forced theme.
    if (isTauri)
      import("@tauri-apps/api/window").then(({ getCurrentWindow }) =>
        getCurrentWindow()
          .setTheme(theme === "light" || theme === "dark" ? theme : null)
          .catch(() => {}),
      );
  });
</script>

<div class="shell">
  <nav class="sidebar" aria-label="Main">
    <div class="titlebar" data-tauri-drag-region="deep">
      <img src="/mark.svg" alt="" width="18" height="18" />
      <span>Vixist</span>
    </div>
    {#each sections as section}
      <h2 class="section">{section.title}</h2>
      <ul>
        {#each section.items as { view, icon: Icon }}
          {@const size = sizeOf(view)}
          <li>
            <button
              class="item"
              class:active={store.view === view}
              aria-current={store.view === view ? "page" : undefined}
              onclick={() => (store.view = view)}
            >
              <span class="glyph"><Icon size={17} /></span>
              <span class="label truncate">{view}</span>
              {#if size}<span class="trail num">{bytes(size)}</span>{/if}
            </button>
          </li>
        {/each}
      </ul>
    {/each}
  </nav>

  <main>
    {#key store.view}
      {#if store.view === "Overview"}
        <Overview />
      {:else if store.view === "Projects"}
        <ListView title="Projects" items={store.projects} />
      {:else if store.view === "Global & caches"}
        <ListView title="Global & caches" items={store.global} />
      {:else if store.view === "Packages"}
        <Packages />
      {:else if store.view === "Treemap"}
        <Treemap />
      {:else if store.settings}
        <SettingsView />
      {/if}
    {/key}

    {#if store.activityOpen}<ActivityPanel />{/if}
    {#if store.toast && !store.activityOpen}<ActivityToast />{/if}

    {#if store.selected.size}
      <div class="selbar glass" role="region" aria-label="Selection">
        <button class="plain icon" aria-label="Clear selection" onclick={() => store.selected.clear()}>
          <X size={15} />
        </button>
        <span>
          <strong class="num">{store.selected.size.toLocaleString()}</strong> selected
          <span class="muted num">· {bytes(selectedBytes)}</span>
        </span>
        <button class="primary" onclick={() => (store.cleaning = [...store.selected])}>Clean…</button>
      </div>
    {/if}
  </main>

  {#if store.cleaning}<CleanDialog paths={store.cleaning} onclose={() => (store.cleaning = null)} />{/if}
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: var(--sidebar-w) 1fr;
    height: 100%;
  }

  /* Sidebar: solid grey in a browser, native vibrancy (macOS) or Mica (Windows) in the app. */
  .sidebar {
    display: flex;
    flex-direction: column;
    padding: 0 10px 12px;
    background: var(--bg-sidebar);
    overflow-y: auto;
  }
  /* The native material follows the system appearance, not a theme forced in Settings, so a
     forced theme gets the solid sidebar; otherwise dark text can land on a dark material. */
  :global(.native:not([data-theme])) .sidebar {
    background: transparent;
  }
  .titlebar {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--toolbar-h);
    padding: 0 8px;
    font-weight: 600;
    flex: none;
  }
  /* Traffic lights sit in the sidebar's top row on macOS; push the brand below them. */
  :global(.native.mac) .titlebar {
    height: calc(var(--toolbar-h) + 14px);
    align-items: flex-end;
    padding-bottom: 10px;
  }
  .titlebar img {
    pointer-events: none;
  }
  .section {
    padding: 14px 8px 4px;
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-tertiary);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .item {
    width: 100%;
    height: 30px;
    justify-content: flex-start;
    gap: 8px;
    padding: 0 8px;
    border-radius: 8px;
    background: transparent;
    box-shadow: none;
    font-weight: 400;
    text-align: left;
  }
  .item:hover:not(:disabled) {
    background: var(--bg-hover);
  }
  .item:active:not(:disabled) {
    transform: none;
  }
  .item.active {
    background: var(--bg-active);
  }
  .glyph {
    display: grid;
    place-items: center;
    width: 20px;
    color: var(--accent-text);
  }
  .label {
    flex: 1;
  }
  .trail {
    font-size: 11px;
    color: var(--fg-secondary);
  }

  main {
    position: relative;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--bg-content);
    box-shadow: -0.5px 0 0 var(--separator);
  }

  .selbar {
    position: absolute;
    left: 50%;
    bottom: 16px;
    z-index: 20;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 6px 6px 8px;
    border-radius: var(--r-capsule);
    transform: translateX(-50%);
    animation: rise var(--t-med) var(--ease);
  }
  .selbar button.primary {
    border-radius: var(--r-capsule);
    padding: 0 16px;
  }
  .selbar button.icon {
    border-radius: var(--r-capsule);
  }
  @keyframes rise {
    from {
      opacity: 0;
      transform: translate(-50%, 8px);
    }
  }
</style>
