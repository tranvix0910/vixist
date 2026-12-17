<script lang="ts">
  // One view: unified toolbar (drag region, title, view controls, Scan), banners, then content.
  import type { Snippet } from "svelte";
  import CircleAlert from "@lucide/svelte/icons/circle-exclamation-point";
  import X from "@lucide/svelte/icons/x";
  import { store } from "../lib/store.svelte";
  import FullDiskAccess from "./FullDiskAccess.svelte";
  import ScanButton from "./ScanButton.svelte";
  import ActivityButton from "./ActivityButton.svelte";

  let {
    title,
    subtitle,
    tools,
    children,
    scan = true,
    scroll = true,
  }: {
    title: string;
    subtitle?: string;
    tools?: Snippet;
    children: Snippet;
    scan?: boolean;
    /** false: the content manages its own scrolling (tables, treemap). */
    scroll?: boolean;
  } = $props();
</script>

<header class="toolbar" data-tauri-drag-region>
  <div class="title" data-tauri-drag-region>
    <h1 data-tauri-drag-region>{title}</h1>
    {#if subtitle}<span class="secondary" data-tauri-drag-region>{subtitle}</span>{/if}
  </div>
  <div class="tools">
    {@render tools?.()}
    {#if store.jobs.size || store.history?.length || store.view === "Packages"}<ActivityButton />{/if}
    {#if scan}<ScanButton />{/if}
  </div>
</header>

<div class="content" class:scroll>
  <FullDiskAccess />
  {#if store.error}
    <div class="alert" role="alert">
      <CircleAlert size={16} />
      <span class="truncate" title={store.error}>{store.error}</span>
      <button class="plain icon" aria-label="Dismiss error" onclick={() => (store.error = null)}><X size={14} /></button>
    </div>
  {/if}
  {@render children()}
</div>

<style>
  .toolbar {
    display: flex;
    align-items: center;
    gap: 12px;
    height: var(--toolbar-h);
    padding: 0 16px 0 20px;
    flex: none;
    border-bottom: 0.5px solid var(--separator);
  }
  .title {
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
    margin-right: auto;
  }
  h1 {
    font-size: 15px;
    line-height: 1.2;
    white-space: nowrap;
  }
  .title .secondary {
    white-space: nowrap;
  }
  .tools {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .content {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
    padding: 16px 20px 20px;
  }
  .content.scroll {
    overflow-y: auto;
  }
  .alert {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
    padding: 6px 6px 6px 12px;
    border-radius: var(--r-control);
    background: var(--danger-soft);
    color: var(--danger);
    flex: none;
  }
  .alert span {
    flex: 1;
  }
</style>
