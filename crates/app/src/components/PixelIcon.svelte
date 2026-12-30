<script lang="ts">
  // Two-tone pixel icon in the current text color. `size` is a hint: the icon snaps to whole
  // device pixels per cell (18 px stays 18 on Retina, becomes 24 at 100 %).
  // Set --px-2 to override the second tone.
  import { devicePixelRatio } from "svelte/reactivity/window";
  import { ICON_GRID, iconPath, snapSize, type IconName } from "../lib/pixel-icons";

  let { name, size = 18, class: cls = "" }: { name: IconName; size?: number; class?: string } = $props();
  const px = $derived(snapSize(size, devicePixelRatio.current ?? 1));
</script>

<svg class="px {cls}" width={px} height={px} viewBox="0 0 {ICON_GRID} {ICON_GRID}" shape-rendering="crispEdges" aria-hidden="true">
  <path d={iconPath(name, "#")} fill="currentColor" />
  <path class="two" d={iconPath(name, "o")} />
</svg>

<style>
  .px {
    display: block;
    flex: none;
  }
  .two {
    fill: var(--px-2, color-mix(in srgb, currentColor 60%, transparent));
  }
</style>
