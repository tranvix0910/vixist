<script lang="ts">
  // Disk usage over time as a pixel column chart: Usage (stacked by type) or Change (growth up,
  // shrink down), with clean markers under the axis, a tooltip and keyboard navigation.
  import type { UsageRange, UsageTotals } from "../lib/api";
  import { bytes } from "../lib/format";
  import { bucketAt, bucketCols, cellsFor, column, grid, resolveColor, setup, type Grid } from "../lib/pixel";
  import { store } from "../lib/store.svelte";
  import PixelIcon from "./PixelIcon.svelte";

  const RANGES: UsageRange[] = ["7d", "30d", "90d", "1y"];
  const HEIGHT = 180;
  const PAD = { left: 58, right: 6, top: 12, bottom: 30 };
  const MONO = 'ui-monospace, "SF Mono", "Cascadia Mono", Menlo, Consolas, monospace';
  const DAY = 86400;
  // Same hues as the pnpm and Python badges, so the types read apart from the accent.
  const CACHE = "#d97706";
  const GLOBAL = "#3776ab";

  let mode = $state<"usage" | "change">("usage");
  let hover = $state(-1);
  let width = $state(0);
  let reveal = $state(1);
  let theme = $state(0);
  let canvas: HTMLCanvasElement;
  let wrap: HTMLDivElement;

  const h = $derived(store.usage);
  const buckets = $derived(h?.buckets ?? []);
  const sum = (t: UsageTotals) => t.project + t.cache + t.global;
  const values = $derived(buckets.map((b) => (b.totals ? sum(b.totals) : null)));
  const deltas = $derived(
    values.map((v, i) => (v != null && i > 0 && values[i - 1] != null ? v - values[i - 1]! : null)),
  );
  const known = $derived(values.filter((v): v is number => v != null));
  // Less than a day of data: no trend to read yet, so no average line and an explanation.
  const empty = $derived.by(() => {
    const first = buckets.find((b) => b.totals);
    return !first || buckets[buckets.length - 1].start - first.start < DAY;
  });
  const sparse = $derived(buckets.filter((b) => b.totals).length < 3);
  const cleansAt = $derived.by(() => {
    const m = new Map<number, { freed: number; count: number }>();
    if (!h || !buckets.length) return m;
    for (const c of h.cleans) {
      const i = Math.floor((c.at - buckets[0].start) / h.step);
      if (i < 0 || i >= buckets.length) continue;
      const e = m.get(i) ?? { freed: 0, count: 0 };
      m.set(i, { freed: e.freed + c.freed_bytes, count: e.count + 1 });
    }
    return m;
  });
  const stats = $derived.by(() => {
    if (!known.length || !h) return null;
    return {
      now: known[known.length - 1],
      peak: Math.max(...known),
      change: known[known.length - 1] - known[0],
      freed: h.cleans.reduce((s, c) => s + c.freed_bytes, 0),
      cleans: h.cleans.length,
    };
  });
  const scale = $derived.by(() => {
    if (mode === "usage") return niceMax(Math.max(1, ...known));
    return niceMax(Math.max(1, ...deltas.map((d) => Math.abs(d ?? 0))));
  });

  /** A round axis maximum a little above `v` (300 GB for 280 GB), so columns use the height. */
  function niceMax(v: number) {
    const p = 10 ** Math.floor(Math.log10(v * 1.05));
    return ([1, 1.2, 1.5, 2, 2.5, 3, 4, 5, 6, 8, 10].find((m) => m * p >= v * 1.05) ?? 10) * p;
  }

  const signed = (n: number) => (n > 0 ? "+" : n < 0 ? "−" : "") + bytes(Math.abs(n));
  const label = (unix: number, withTime: boolean) =>
    new Date(unix * 1000).toLocaleString(undefined, {
      month: "short",
      day: "numeric",
      ...(withTime ? { hour: "numeric", minute: "2-digit" } : {}),
    });
  const axisLabel = (unix: number) =>
    new Date(unix * 1000).toLocaleDateString(undefined, h?.range === "1y" ? { month: "short", year: "numeric" } : { month: "short", day: "numeric" });

  const tip = $derived.by(() => {
    if (hover < 0 || !buckets[hover] || !h) return null;
    const b = buckets[hover];
    const lines: { label: string; value: string; color?: string }[] = [];
    if (mode === "usage" && b.totals) {
      lines.push(
        { label: "Projects", value: bytes(b.totals.project), color: "var(--accent)" },
        { label: "Caches", value: bytes(b.totals.cache), color: CACHE },
        { label: "Global", value: bytes(b.totals.global), color: GLOBAL },
      );
    }
    const c = cleansAt.get(hover);
    if (c) lines.push({ label: c.count > 1 ? `${c.count} cleans` : "Cleaned", value: bytes(c.freed), color: "var(--success)" });
    const head =
      mode === "usage"
        ? b.totals
          ? bytes(sum(b.totals))
          : "No data yet"
        : deltas[hover] != null
          ? signed(deltas[hover]!)
          : "No change data";
    return { when: label(b.start, h.step < DAY), head, lines };
  });
  const tipX = $derived.by(() => {
    if (hover < 0 || !width) return 0;
    const g = grid(width, HEIGHT, PAD, 1);
    const [c, span] = bucketCols(g, hover, buckets.length);
    return g.left + (c + span / 2) * g.pitch;
  });

  const summary = $derived(
    stats
      ? `Disk usage over the last ${h?.range}: ${bytes(stats.now)} now, peak ${bytes(stats.peak)}, ${signed(stats.change)} in this range, ${bytes(stats.freed)} freed by Vixist.`
      : "Disk usage history. No data yet.",
  );

  function draw() {
    void theme;
    if (!canvas || !width) return;
    const { ctx, dpr } = setup(canvas, width, HEIGHT);
    const g = grid(width, HEIGHT, PAD, dpr);
    const css = (v: string) => resolveColor(wrap, v);
    const ink = css("var(--fg-secondary)");
    const accent = css("var(--accent)");
    const good = css("var(--success)");
    const n = buckets.length;
    if (!n) return;
    const half = Math.floor(g.rows / 2);
    const zero = mode === "usage" ? g.base : g.base - half * g.pitch;
    const yOf = (v: number) => (mode === "usage" ? g.base - (v / scale) * g.rows * g.pitch : zero - (v / scale) * half * g.pitch);

    // Guides and y labels.
    ctx.font = `${11 * dpr}px ${MONO}`;
    ctx.textBaseline = "middle";
    ctx.lineWidth = Math.max(1, Math.round(dpr));
    const ticks = mode === "usage" ? [0, scale / 2, scale] : [-scale, 0, scale];
    for (const t of ticks) {
      const y = Math.round(yOf(t)) + 0.5;
      ctx.strokeStyle = css("var(--separator)");
      ctx.setLineDash([2 * dpr, 3 * dpr]);
      ctx.beginPath();
      ctx.moveTo(g.left, y);
      ctx.lineTo(width * dpr, y);
      ctx.stroke();
      ctx.fillStyle = ink;
      ctx.textAlign = "right";
      ctx.fillText(t === 0 ? "0" : mode === "usage" ? bytes(t) : signed(t), g.left - 8 * dpr, y);
    }
    ctx.setLineDash([]);

    // Columns, revealed left to right.
    const shown = Math.ceil(n * reveal);
    const zg: Grid = { ...g, base: zero };
    for (let i = 0; i < shown; i++) {
      const [c, span] = bucketCols(g, i, n);
      // More buckets than columns: draw only the last bucket of each column, or dithers stack up.
      if (i + 1 < n && bucketCols(g, i + 1, n)[0] === c && i + 1 !== hover) continue;
      // One or two columns have no gradient to read: draw them solid.
      const focus = i === hover || sparse;
      if (mode === "usage") {
        const t = buckets[i].totals;
        if (!t) continue;
        const r1 = cellsFor(t.project, scale, g.rows);
        const r2 = cellsFor(t.project + t.cache, scale, g.rows) - r1;
        const r3 = cellsFor(sum(t), scale, g.rows) - r1 - r2;
        const parts = [
          { rows: r1, color: accent },
          { rows: r2, color: CACHE },
          { rows: r3, color: GLOBAL },
        ].filter((p) => p.rows > 0);
        column(ctx, g, c, span, parts, { focus });
      } else {
        const d = deltas[i];
        if (!d) continue;
        const rows = cellsFor(Math.abs(d), scale, half);
        column(ctx, zg, c, span, [{ rows, color: d > 0 ? accent : good }], { focus, down: d < 0 });
      }
    }

    // Average line, with its label above the right end.
    if (mode === "usage" && !empty) {
      const avg = known.reduce((s, v) => s + v, 0) / known.length;
      const y = Math.round(yOf(avg)) + 0.5;
      ctx.strokeStyle = css("var(--fg-tertiary)");
      ctx.setLineDash([6 * dpr, 4 * dpr]);
      ctx.beginPath();
      ctx.moveTo(g.left, y);
      ctx.lineTo(width * dpr, y);
      ctx.stroke();
      ctx.setLineDash([]);
      // Label on a panel-colored plate so the columns behind it do not cut through the text.
      const text = `avg ${bytes(avg)}`;
      const tw = ctx.measureText(text).width;
      const x = width * dpr - 2 * dpr;
      ctx.fillStyle = css("var(--bg-card)");
      ctx.fillRect(x - tw - 6 * dpr, y - 16 * dpr, tw + 8 * dpr, 15 * dpr);
      ctx.fillStyle = ink;
      ctx.textAlign = "right";
      ctx.fillText(text, x, y - 8 * dpr);
    }

    // Clean markers, one row under the plot.
    ctx.fillStyle = good;
    for (const i of cleansAt.keys()) {
      if (i >= shown) continue;
      const [c, span] = bucketCols(g, i, n);
      const x = g.left + Math.floor(c + (span - 1) / 2) * g.pitch;
      ctx.fillRect(x, g.base + 4 * dpr, g.cell, g.cell);
    }

    // Date labels.
    ctx.fillStyle = ink;
    ctx.textBaseline = "alphabetic";
    for (let k = 0; k <= 4; k++) {
      const i = Math.round((k * (n - 1)) / 4);
      const [c] = bucketCols(g, i, n);
      ctx.textAlign = k === 0 ? "left" : k === 4 ? "right" : "center";
      const x = k === 4 ? width * dpr - 2 * dpr : g.left + c * g.pitch;
      ctx.fillText(axisLabel(buckets[i].start), x, HEIGHT * dpr - 4 * dpr);
    }

    // Crosshair on the hovered column.
    if (hover >= 0) {
      const [c, span] = bucketCols(g, hover, n);
      const x = Math.round(g.left + (c + span / 2) * g.pitch - (g.pitch - g.cell) / 2) + 0.5;
      ctx.strokeStyle = ink;
      ctx.globalAlpha = 0.5;
      ctx.setLineDash([2 * dpr, 2 * dpr]);
      ctx.beginPath();
      ctx.moveTo(x, PAD.top * dpr);
      ctx.lineTo(x, g.base);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.globalAlpha = 1;
    }
  }

  $effect(draw);

  // Redraw when the theme flips: canvas colors are resolved at draw time.
  $effect(() => {
    const bump = () => theme++;
    const mq = matchMedia("(prefers-color-scheme: dark)");
    mq.addEventListener("change", bump);
    const mo = new MutationObserver(bump);
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "class"] });
    const ro = new ResizeObserver(([e]) => (width = e.contentRect.width));
    ro.observe(wrap);
    return () => {
      mq.removeEventListener("change", bump);
      mo.disconnect();
      ro.disconnect();
    };
  });

  // Build the columns up when the range or mode changes.
  $effect(() => {
    void store.usageRange;
    void mode;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    const t0 = performance.now();
    let raf = 0;
    const step = (t: number) => {
      reveal = Math.min(1, (t - t0) / 450);
      if (reveal < 1) raf = requestAnimationFrame(step);
    };
    reveal = 0;
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });

  function move(e: PointerEvent) {
    const g = grid(width, HEIGHT, PAD, 1);
    hover = bucketAt(g, e.offsetX, buckets.length);
  }

  function key(e: KeyboardEvent) {
    const n = buckets.length;
    if (!n) return;
    const next =
      e.key === "ArrowLeft"
        ? Math.max(0, (hover < 0 ? n : hover) - 1)
        : e.key === "ArrowRight"
          ? Math.min(n - 1, hover + 1)
          : e.key === "Home"
            ? 0
            : e.key === "End"
              ? n - 1
              : e.key === "Escape"
                ? -1
                : null;
    if (next === null) return;
    e.preventDefault();
    hover = next;
  }
</script>

<section class="panel card" aria-labelledby="history-title">
  <header>
    <div>
      <h2 id="history-title"><PixelIcon name="bars" size={18} /> Disk usage over time</h2>
      <p class="muted">Space used by your projects, caches and global packages.</p>
    </div>
    <div class="controls">
      <div class="segmented" role="radiogroup" aria-label="Chart mode">
        {#each [["usage", "Usage"], ["change", "Change"]] as [m, text]}
          <button role="radio" aria-checked={mode === m} onclick={() => (mode = m as typeof mode)}>{text}</button>
        {/each}
      </div>
      <div class="segmented" role="radiogroup" aria-label="Time range">
        {#each RANGES as r}
          <button role="radio" aria-checked={store.usageRange === r} onclick={() => store.loadUsage(r)}>{r}</button>
        {/each}
      </div>
    </div>
  </header>

  <ul class="legend mono" aria-hidden="true">
    {#if mode === "usage"}
      <li><span style:background="var(--accent)"></span>Projects</li>
      <li><span style:background={CACHE}></span>Caches</li>
      <li><span style:background={GLOBAL}></span>Global</li>
    {:else}
      <li><span style:background="var(--accent)"></span>Grew</li>
      <li><span style:background="var(--success)"></span>Shrank</li>
    {/if}
    <li><span style:background="var(--success)"></span>Cleaned by Vixist</li>
  </ul>

  <div class="plot" bind:this={wrap}>
    <!-- Arrow keys step through the columns, so it is exposed as a slider over time. -->
    <canvas
      bind:this={canvas}
      style:height="{HEIGHT}px"
      tabindex="0"
      role="slider"
      aria-label={summary}
      aria-valuemin={0}
      aria-valuemax={Math.max(0, buckets.length - 1)}
      aria-valuenow={Math.max(0, hover)}
      aria-valuetext={tip ? `${tip.when}: ${tip.head}` : "Use the arrow keys to read each column"}
      onpointermove={move}
      onpointerleave={() => (hover = -1)}
      onkeydown={key}
      onblur={() => (hover = -1)}
    ></canvas>
    {#if tip}
      <div class="tip mono" style:left="{Math.min(Math.max(tipX - 80, 0), Math.max(0, width - 170))}px" aria-hidden="true">
        <span class="when">{tip.when}</span>
        <strong>{tip.head}</strong>
        {#each tip.lines as l}
          <span class="line"><i style:background={l.color}></i>{l.label}<b>{l.value}</b></span>
        {/each}
      </div>
    {/if}
    {#if empty && !store.loading}
      <p class="empty"><span>History starts with your first scan. Check back tomorrow to see the trend.</span></p>
    {/if}
  </div>

  <dl class="stats mono">
    <div><dt>Now</dt><dd>{stats ? bytes(stats.now) : "–"}</dd></div>
    <div><dt>Peak</dt><dd>{stats ? bytes(stats.peak) : "–"}</dd></div>
    <div>
      <dt>Change</dt>
      <dd class:up={stats && stats.change > 0} class:down={stats && stats.change < 0}>{stats ? signed(stats.change) : "–"}</dd>
    </div>
    <div><dt>Freed by Vixist</dt><dd class:down={stats && stats.freed > 0}>{stats ? bytes(stats.freed) : "–"}</dd></div>
    <div><dt>Cleans</dt><dd>{stats ? stats.cleans.toLocaleString() : "–"}</dd></div>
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
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    flex-wrap: wrap;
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
  header p {
    margin-top: 2px;
  }
  .controls {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .mono {
    font-family: var(--font-mono);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin: 12px 0 4px;
    padding: 0;
    list-style: none;
    font-size: 11px;
    color: var(--fg-secondary);
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .legend span {
    width: 7px;
    height: 7px;
  }
  .plot {
    position: relative;
  }
  canvas {
    display: block;
    width: 100%;
    border-radius: 4px;
    cursor: crosshair;
  }
  canvas:focus-visible {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  .tip {
    position: absolute;
    top: 0;
    width: 170px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 7px 9px;
    font-size: 11px;
    pointer-events: none;
    border-radius: 8px;
    background: var(--glass-bg-strong);
    -webkit-backdrop-filter: var(--glass-blur);
    backdrop-filter: var(--glass-blur);
    box-shadow:
      0 0 0 0.5px var(--glass-border),
      var(--shadow-md);
  }
  .tip .when {
    color: var(--fg-secondary);
  }
  .tip strong {
    font-size: 13px;
    font-weight: 600;
  }
  .tip .line {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--fg-secondary);
  }
  .tip .line b {
    margin-left: auto;
    font-weight: 500;
    color: var(--fg);
  }
  .tip i {
    width: 7px;
    height: 7px;
  }
  .empty {
    position: absolute;
    inset: 0 0 30px 58px;
    display: grid;
    place-items: center;
    margin: 0;
    pointer-events: none;
  }
  .empty span {
    padding: 6px 12px;
    border-radius: var(--r-capsule);
    color: var(--fg-secondary);
    background: var(--bg-card);
    box-shadow: 0 0 0 0.5px var(--separator);
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(96px, 1fr));
    gap: 8px 12px;
    margin: 12px 0 0;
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
  dd.up {
    color: var(--accent-text);
  }
  dd.down {
    color: var(--safe-text);
  }
</style>
