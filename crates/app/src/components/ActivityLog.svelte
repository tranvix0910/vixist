<script lang="ts">
  // Live terminal-style log of one job. Follows new output until the user scrolls up, and
  // resumes when they scroll back to the bottom.
  import { tick } from "svelte";
  import { store } from "../lib/store.svelte";

  let { id }: { id: string } = $props();

  let el: HTMLPreElement;
  let follow = $state(true);
  const lines = $derived((void store.logTick, [...(store.logs.get(id) ?? [])]));

  $effect(() => {
    void lines;
    if (follow) tick().then(() => el && (el.scrollTop = el.scrollHeight));
  });

  function onscroll() {
    follow = el.scrollHeight - el.scrollTop - el.clientHeight < 8;
  }
</script>

<div class="wrap">
  <!-- Focusable so keyboard users can scroll the log. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <pre bind:this={el} {onscroll} tabindex="0" role="log" aria-label="Output" aria-live="off">{#each lines as l}<span
        class:err={l.stream === "stderr"}>{l.line}
</span>{/each}</pre>
  {#if !follow}
    <button class="resume" onclick={() => ((follow = true), (el.scrollTop = el.scrollHeight))}>Jump to latest</button>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
    margin-top: 8px;
  }
  pre {
    height: 160px;
    margin: 0;
    padding: 8px 10px;
    overflow: auto;
    border-radius: var(--r-control);
    font-family: ui-monospace, "SF Mono", "Cascadia Mono", Menlo, Consolas, monospace;
    font-size: 11px;
    line-height: 1.45;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: light-dark(#1d1d1f, #e5e5ea);
    background: light-dark(#f5f5f7, #111113);
    box-shadow: inset 0 0 0 0.5px var(--separator);
    -webkit-user-select: text;
    user-select: text;
  }
  .err {
    color: light-dark(#a05a00, #ffd60a);
  }
  .resume {
    position: absolute;
    right: 8px;
    bottom: 8px;
    height: 22px;
    padding: 0 10px;
    border-radius: var(--r-capsule);
    font-size: 11px;
  }
</style>
