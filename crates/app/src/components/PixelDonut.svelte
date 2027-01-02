<script lang="ts">
  // Space by tool as a pixel ring: top 7 providers plus Other, a monospace legend with two-way
  // hover, and click-through to the list filtered to that provider.
  import type { Artifact } from "../lib/api";
  import { bytes, sumBy } from "../lib/format";
  import { resolveColor, ring, setup, sliceAt } from "../lib/pixel";
  import { providerStyle } from "../lib/providers";
  import { store } from "../lib/store.svelte";
  import PixelIcon from "./PixelIcon.svelte";

  const SIZE = 168;
  const INNER = 0.62;

  let focus = $state(-1);
  let sweep = $state(1);
  let theme = $state(0);
  let canvas: HTMLCanvasElement;

  const total = $derived(store.all.reduce((s, a) => s + a.size, 0));
  const slices = $derived.by(() => {
    const by = sumBy(store.all, (a) => a.provider);
    const top = by.slice(0, 7).map(([id, size]) => ({ id, size, ...providerStyle(id) }));
    const rest = by.slice(7).reduce((s, [, n]) => s + n, 0);
    return rest ? [...top, { id: "", size: rest, ...providerStyle("other"), label: "Other" }] : top;
  });
  const scopeSize = (t: Artifact["scope"]["type"]) => store.all.reduce((s, a) => (a.scope.type === t ? s + a.size : s), 0);
  const pct = (n: number) => (!total ? "0%" : n / total < 0.01 ? "<1%" : `${Math.round((n / total) * 100)}%`);

  $effect(() => {
    void theme;
    if (!canvas) return;
    const { ctx, dpr } = setup(canvas, SIZE, SIZE);
    const css = (v: string) => (v.startsWith("#") ? v : resolveColor(canvas.parentElement!, v));
    ring(
      ctx,
      slices.map((s) => ({ value: s.size, color: css(s.color) })),
      SIZE,
      dpr,
      { inner: INNER, focus, sweep },
    );
  });

  $effect(() => {
    const bump = () => theme++;
    const mq = matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", bump);
    const mo = new MutationObserver(bump);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "class"] });
    return () => {
      mq.removeEventListener("change", bump);
      mo.disconnect();
    };
  });

  // Fill clockwise once the first data arrives.
  let swept = false;
  $effect(() => {
    if (swept || !total || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    swept = true;
    const t0 = performance.now();
    const step = (t: number) => {
      sweep = Math.min(1, (t - t0) / 600);
      if (sweep < 1) requestAnimationFrame(step);
    };
    sweep = 0;
    requestAnimationFrame(step);
  });

  function point(e: PointerEvent) {
    const r = SIZE / 2;
    focus = sliceAt(
      slices.map((s) => ({ value: s.size, color: "" })),
      e.offsetX - r,
      e.offsetY - r,
      r,
      r * INNER,
    );
  }

  /** Open the list where most of this provider's space is, filtered to it. */
  function open(id: string) {
    if (!id) return;
    const inProjects = store.projects.filter((a) => a.provider === id).reduce((s, a) => s + a.size, 0);
    const inGlobal = store.global.filter((a) => a.provider === id).reduce((s, a) => s + a.size, 0);
    const view = inProjects > inGlobal ? "Projects" : "Global & caches";
    // ListView reads its filters from this key when it mounts.
    const key = `vixist.filters.${view}`;
    let saved = {};
    try {
      saved = JSON.parse(localStorage.getItem(key) ?? "{}");
    } catch {
      // Unreadable filters fall back to the defaults.
    }
    localStorage.setItem(key, JSON.stringify({ ...saved, provider: id }));
    store.view = view;
  }
</script>

<section class="panel card" aria-labelledby="tools-title">
  <h2 id="tools-title"><PixelIcon name="pie" size={18} /> Space by tool</h2>
  <p class="muted">Where the space goes. Pick a tool to see its items.</p>

  <div class="body">
    <div class="ring" style:width="{SIZE}px" style:height="{SIZE}px">
      <canvas
        bind:this={canvas}
        style:width="{SIZE}px"
        style:height="{SIZE}px"
        aria-hidden="true"
        onpointermove={point}
        onpointerleave={() => (focus = -1)}
        onclick={() => focus >= 0 && open(slices[focus].id)}
        class:link={focus >= 0 && !!slices[focus]?.id}
      ></canvas>
      <div class="center">
        <strong class="num">{bytes(focus >= 0 ? slices[focus].size : total)}</strong>
        <span class="mono">{focus >= 0 ? slices[focus].label : "total"}</span>
      </div>
    </div>

    <ul class="legend mono" aria-label="Space by tool">
      {#each slices as s, i (s.id || "other")}
        <li>
          <button
            class:on={focus === i}
            disabled={!s.id}
            onpointerenter={() => (focus = i)}
            onpointerleave={() => (focus = -1)}
            onfocus={() => (focus = i)}
            onblur={() => (focus = -1)}
            onclick={() => open(s.id)}
            aria-label="{s.label}: {bytes(s.size)}, {pct(s.size)}{s.id ? '. Show items' : ''}"
          >
            <span class="swatch" style:background={s.color}></span>
            <span class="name">{s.label}</span>
            <span class="size">{bytes(s.size)}</span>
            <span class="pct">{pct(s.size)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </div>

  <dl class="stats mono">
    <div><dt>Projects</dt><dd>{bytes(scopeSize("project"))}</dd></div>
    <div><dt>Caches</dt><dd>{bytes(scopeSize("cache"))}</dd></div>
    <div><dt>Global</dt><dd>{bytes(scopeSize("global"))}</dd></div>
  </dl>
</section>

<style>
  .panel {
    display: flex;
    flex-direction: column;
    min-width: 0;
    padding: 16px 18px 14px;
    border-radius: var(--r-panel);
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 14px;
    font-weight: 600;
  }
  h2 :global(svg) {
    color: var(--px-1);
    --px-2: var(--px-soft);
  }
  .panel > p {
    margin-top: 2px;
  }
  .mono {
    font-family: var(--font-mono);
  }
  .body {
    display: flex;
    align-items: center;
    gap: 18px;
    flex: 1;
    margin: 14px 0 0;
  }
  .ring {
    position: relative;
    flex: none;
  }
  canvas {
    display: block;
  }
  canvas.link {
    cursor: pointer;
  }
  .center {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }
  .center strong {
    font-size: 19px;
    font-weight: 600;
    text-align: center;
  }
  .center span {
    font-size: 11px;
    color: var(--fg-secondary);
  }
  .legend {
    flex: 1;
    min-width: 0;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: 12px;
  }
  .legend button {
    all: unset;
    box-sizing: border-box;
    display: grid;
    grid-template-columns: 10px minmax(0, 1fr) auto 38px;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 3px 6px;
    border-radius: 6px;
    cursor: pointer;
  }
  .legend button:disabled {
    cursor: default;
  }
  .legend button.on {
    background: var(--bg-hover);
  }
  .legend button:focus-visible {
    outline: 2px solid var(--focus-ring);
  }
  .swatch {
    width: 7px;
    height: 7px;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .size {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .pct {
    text-align: right;
    color: var(--fg-secondary);
    font-variant-numeric: tabular-nums;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px 12px;
    margin: 14px 0 0;
    padding-top: 12px;
    border-top: 0.5px solid var(--separator);
  }
  dt {
    font-size: 11px;
    color: var(--fg-secondary);
  }
  dd {
    margin: 2px 0 0;
    font-size: 14px;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
</style>
