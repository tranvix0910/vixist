<script lang="ts">
  // Horizontal meter in the style of the usage charts: dithered at the start, solid at the end.
  // Fills its container's width. Without a `value` a block of cells runs along the track.
  // Decorative: the caller carries the progressbar role or the value as text.
  import { devicePixelRatio } from "svelte/reactivity/window";
  import { CELL, GAP, meterPaths, SHADES } from "../lib/pixel";

  let { value, rows = 3 }: { value?: number; rows?: number } = $props();

  let width = $state(0);
  let tick = $state(0);
  const dpr = $derived(devicePixelRatio.current ?? 1);
  const pitch = $derived(Math.max(2, Math.round((CELL + GAP) * dpr)));
  const cell = $derived(pitch - Math.max(1, Math.round(GAP * dpr)));
  const cols = $derived(Math.max(0, Math.floor((width * dpr + pitch - cell) / pitch)));
  const run = $derived(Math.max(4, Math.round(cols * 0.3)));
  const range = $derived.by((): [number, number] => {
    if (value === undefined) {
      const end = tick % (cols + run);
      return [Math.max(0, end - run), Math.min(cols, end)];
    }
    return [0, value > 0 ? Math.max(1, Math.round(cols * Math.min(1, value))) : 0];
  });
  const paths = $derived(meterPaths(cols, rows, range[0], range[1], cell, pitch));

  $effect(() => {
    if (value !== undefined) return;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
      tick = Math.round(cols / 2 + run / 2);
      return;
    }
    const t = setInterval(() => tick++, 40);
    return () => clearInterval(t);
  });
</script>

<div class="meter" bind:clientWidth={width} style:height="{(rows * pitch - (pitch - cell)) / dpr}px" aria-hidden="true">
  <svg
    width={(cols * pitch) / dpr}
    height={(rows * pitch) / dpr}
    viewBox="0 0 {cols * pitch} {rows * pitch}"
    shape-rendering="crispEdges"
  >
    <path class="track" d={paths.track} />
    {#each SHADES as o, i}<path class="fill" d={paths.fill[i]} opacity={o} />{/each}
  </svg>
</div>

<style>
  .meter {
    width: 100%;
    min-width: 0;
    overflow: hidden;
  }
  svg {
    display: block;
  }
  .track {
    fill: var(--bg-active);
  }
  .fill {
    fill: var(--meter, var(--accent));
  }
</style>
