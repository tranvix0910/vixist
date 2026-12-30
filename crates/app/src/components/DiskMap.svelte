<script lang="ts">
  // The whole disk as 200 cells of 0.5 %: what Vixist tracks, what it can reclaim, everything
  // else, and free space.
  import { bytes } from "../lib/format";
  import { shareCells } from "../lib/pixel";
  import PixelIcon from "./PixelIcon.svelte";

  let { total, free, tracked, reclaimable }: { total: number; free: number; tracked: number; reclaimable: number } = $props();

  const COLS = 40;
  const ROWS = 5;
  const PITCH = 10;

  const parts = $derived.by(() => {
    // Tracked items can sit on another disk, so never claim more than this one has in use.
    const used = Math.max(0, total - free);
    const mine = Math.min(tracked, used);
    const safe = Math.min(reclaimable, mine);
    return [
      { id: "safe", label: "Reclaimable", size: safe },
      { id: "mine", label: "Other tracked", size: mine - safe },
      { id: "other", label: "Everything else", size: used - mine },
      { id: "free", label: "Free", size: total - used },
    ];
  });
  // One path per part, filled column by column.
  const paths = $derived.by(() => {
    let at = 0;
    return shareCells(parts.map((p) => p.size), COLS * ROWS).map((n) => {
      let d = "";
      for (const end = at + n; at < end; at++) d += `M${Math.floor(at / ROWS) * PITCH} ${(at % ROWS) * PITCH}h8v8h-8z`;
      return d;
    });
  });
</script>

<div class="map">
  <h3><PixelIcon name="drive" size={18} /> Disk map <span class="secondary">{bytes(total)}, one cell is 0.5%</span></h3>
  <div class="body">
    <svg
      width={COLS * PITCH - 2}
      height={ROWS * PITCH - 2}
      viewBox="0 0 {COLS * PITCH - 2} {ROWS * PITCH - 2}"
      shape-rendering="crispEdges"
      aria-hidden="true"
    >
      {#each parts as p, i (p.id)}<path class={p.id} d={paths[i]} />{/each}
    </svg>
    <ul>
      {#each parts as p (p.id)}
        <li><span class="swatch {p.id}"></span><span class="name">{p.label}</span><span class="num">{bytes(p.size)}</span></li>
      {/each}
    </ul>
  </div>
</div>

<style>
  .map {
    margin-top: 16px;
    padding-top: 14px;
    border-top: 0.5px solid var(--separator);
  }
  h3 {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-bottom: 10px;
    font-size: 13px;
  }
  h3 :global(svg) {
    color: var(--px-1);
    --px-2: var(--px-soft);
  }
  h3 .secondary {
    font-weight: 400;
  }
  .body {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 14px 32px;
  }
  svg {
    display: block;
    flex: none;
  }
  ul {
    display: grid;
    grid-template-columns: repeat(2, auto);
    gap: 8px 28px;
    list-style: none;
    margin: 0;
    padding: 0;
    font-family: var(--font-mono);
    font-size: 12px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .name {
    flex: 1;
    white-space: nowrap;
  }
  .num {
    color: var(--fg-secondary);
  }
  .swatch {
    width: 8px;
    height: 8px;
    background: currentColor;
  }
  path {
    fill: currentColor;
  }
  .safe {
    color: var(--px-soft);
  }
  .mine {
    color: var(--px-1);
  }
  .other {
    color: light-dark(#8e8e93, #7c7c80);
  }
  .free {
    color: light-dark(#dcdce0, #414145);
  }
</style>
