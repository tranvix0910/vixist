<script lang="ts">
  // Large illustration of an icon for empty and finished states: each icon cell becomes 2 × 2
  // cells, dithered toward the base, with loose cells around it. Decorative.
  import { ICON_GRID, ICONS, type IconName } from "../lib/pixel-icons";
  import { artPaths, SHADES } from "../lib/pixel";

  let { name, tone = "accent", scatter = true }: { name: IconName; tone?: "accent" | "ok" | "warn"; scatter?: boolean } = $props();

  const W = 40;
  const H = 30;
  const size = ICON_GRID * 2;
  const art = $derived(artPaths(ICONS[name]));
  // Fixed positions so the picture does not change between renders.
  const LOOSE = [
    [1, 8], [3, 3], [4, 20], [2, 26], [6, 12], [9, 0], [16, 1], [27, 0], [33, 4], [36, 9], [38, 2], [35, 16],
    [38, 22], [34, 26], [28, 29], [12, 29], [6, 24], [5, 15], [37, 13], [32, 21], [20, 29], [3, 11],
  ];
</script>

<svg
  class={tone}
  width={(scatter ? W : size) * 4}
  height={(scatter ? H : size) * 4}
  viewBox={scatter ? `-32 -12 ${W * 4} ${H * 4}` : `0 0 ${size * 4} ${size * 4}`}
  shape-rendering="crispEdges"
  aria-hidden="true"
>
  {#each SHADES as o, i}<path class="one" d={art.main[i]} opacity={o} />{/each}
  <path class="two" d={art.second} />
  {#if scatter}
    {#each LOOSE as [x, y], i}
      <rect class={i % 2 ? "one" : "two"} x={x * 4 - 32} y={y * 4 - 12} width="3" height="3" opacity={SHADES[1 + (i % 3)]} />
    {/each}
  {/if}
</svg>

<style>
  svg {
    display: block;
    flex: none;
    --a: var(--px-1);
    --b: var(--px-soft);
  }
  .ok {
    --a: var(--success);
    --b: light-dark(#7cc78d, #a6f0b8);
  }
  .warn {
    --a: light-dark(#b26a00, #ffb340);
    --b: light-dark(#d9a55a, #ffd796);
  }
  .one {
    fill: var(--a);
  }
  .two {
    fill: var(--b);
  }
</style>
