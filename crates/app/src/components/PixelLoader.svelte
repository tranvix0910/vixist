<script lang="ts">
  // Eight cells lighting up in a circle. Stands still with reduced motion.
  let { size = 15 }: { size?: number } = $props();
  const CELLS = [[1, 0], [2, 0], [3, 1], [3, 2], [2, 3], [1, 3], [0, 2], [0, 1]];
</script>

<svg width={size} height={size} viewBox="0 0 15 15" shape-rendering="crispEdges" aria-hidden="true">
  {#each CELLS as [x, y], i}
    <rect x={x * 4} y={y * 4} width="3" height="3" style:animation-delay="{(i - 8) * 100}ms" />
  {/each}
</svg>

<style>
  svg {
    display: block;
    flex: none;
  }
  rect {
    fill: var(--px-1);
    opacity: 0.2;
    animation: light 800ms steps(8, end) infinite;
  }
  @keyframes light {
    from {
      opacity: 1;
    }
    to {
      opacity: 0.12;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    rect {
      animation: none;
      opacity: 0.7;
    }
  }
</style>
