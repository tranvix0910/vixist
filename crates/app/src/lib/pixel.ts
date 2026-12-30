// Pixel (dot-matrix) chart drawing on a 2D canvas: square cells on a fixed grid, full at the
// top of a mark and dithered toward its base. Everything is in device pixels so cells stay
// sharp at any display scale (Retina, Windows 125 % / 150 %).

/** Cell size and gap in CSS px. */
export const CELL = 3;
export const GAP = 1;

/** 4 × 4 ordered-dither thresholds in (0, 1). */
const BAYER = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5].map((v) => (v + 0.5) / 16);

/** True when cell (x, y) is drawn at `density` (0 to 1). */
export const lit = (x: number, y: number, density: number) => density >= 1 || BAYER[(y & 3) * 4 + (x & 3)] < density;

/** Opacity steps over the panel: the top of a mark is solid, lower cells fade. */
export const SHADES = [1, 0.72, 0.48, 0.28];
export const shadeAt = (density: number) => (density >= 0.95 ? 0 : density > 0.8 ? 1 : density > 0.62 ? 2 : 3);
export const shade = (density: number) => SHADES[shadeAt(density)];

/** Density from the top (1) to the base (0.45) of a mark; the top 2 cells are always full. */
export const densityAt = (fromTop: number, height: number) =>
  fromTop < 2 ? 1 : 0.45 + 0.55 * (1 - fromTop / Math.max(1, height - 1));

export interface Grid {
  /** Device pixels per CSS px. */
  dpr: number;
  /** Cell and cell + gap, in device px. */
  cell: number;
  pitch: number;
  /** Plot origin (left, baseline) in device px; rows grow upward from `base`. */
  left: number;
  base: number;
  cols: number;
  rows: number;
}

/** Plot area of `width` × `height` CSS px minus padding, as whole cells. */
export function grid(
  width: number,
  height: number,
  pad: { left: number; right: number; top: number; bottom: number },
  dpr: number,
): Grid {
  const pitch = Math.max(2, Math.round((CELL + GAP) * dpr));
  const cell = pitch - Math.max(1, Math.round(GAP * dpr));
  const w = (width - pad.left - pad.right) * dpr;
  const h = (height - pad.top - pad.bottom) * dpr;
  const cols = Math.max(0, Math.floor((w + pitch - cell) / pitch));
  const rows = Math.max(0, Math.floor((h + pitch - cell) / pitch));
  return { dpr, cell, pitch, left: Math.round(pad.left * dpr), base: Math.round((height - pad.bottom) * dpr), cols, rows };
}

/** Rows a value takes out of `rows` for a scale of `max`. Any non-zero value shows at least one. */
export const cellsFor = (value: number, max: number, rows: number) =>
  max <= 0 || value <= 0 ? 0 : Math.max(1, Math.min(rows, Math.round((value / max) * rows)));

/** Column (0 … n-1) of `n` buckets spread over the grid at CSS x, or -1 outside it. */
export function bucketAt(g: Grid, cssX: number, n: number): number {
  const col = Math.floor((cssX * g.dpr - g.left) / g.pitch);
  if (col < 0 || col >= g.cols || n === 0) return -1;
  return Math.min(n - 1, Math.floor((col * n) / g.cols));
}

/** First grid column of bucket `i` of `n`, and how many columns it spans (at least 1). */
export function bucketCols(g: Grid, i: number, n: number): [number, number] {
  const a = Math.floor((i * g.cols) / n);
  const b = Math.floor(((i + 1) * g.cols) / n);
  return [a, Math.max(1, b - a - (b - a > 2 ? 1 : 0))];
}

export interface Part {
  rows: number;
  color: string;
}

/**
 * Paint a column of stacked `parts` from `g.base` up (or down when `down`), across `span`
 * grid columns starting at `col`. Density runs over the whole stack so it reads as one mark;
 * one empty row separates parts. `focus` draws it full and bright (the hovered column).
 */
export function column(
  ctx: CanvasRenderingContext2D,
  g: Grid,
  col: number,
  span: number,
  parts: Part[],
  opts: { down?: boolean; focus?: boolean } = {},
) {
  const total = parts.reduce((s, p) => s + p.rows, 0);
  let row = 0;
  parts.forEach((p, k) => {
    for (let r = k && p.rows > 1 ? 1 : 0; r < p.rows; r++) {
      const at = row + r;
      const d = opts.focus ? 1 : densityAt(total - 1 - at, total);
      for (let c = col; c < col + span; c++) {
        if (!lit(c, at, d)) continue;
        ctx.globalAlpha = opts.focus ? 1 : shade(d);
        ctx.fillStyle = p.color;
        const y = opts.down ? g.base + at * g.pitch + (g.pitch - g.cell) : g.base - (at + 1) * g.pitch + (g.pitch - g.cell);
        ctx.fillRect(g.left + c * g.pitch, y, g.cell, g.cell);
      }
    }
    row += p.rows;
  });
  ctx.globalAlpha = 1;
}

/**
 * SVG paths of a horizontal meter of `cols` × `rows` cells with columns `from` to `to` filled:
 * one path per opacity step (see SHADES), and the empty track. The last 2 columns are solid.
 */
export function meterPaths(cols: number, rows: number, from: number, to: number, cell: number, pitch: number) {
  const fill = SHADES.map(() => "");
  let track = "";
  for (let x = 0; x < cols; x++) {
    const d = densityAt(to - 1 - x, to - from);
    for (let y = 0; y < rows; y++) {
      const rect = `M${x * pitch} ${y * pitch}h${cell}v${cell}h-${cell}z`;
      if (x < from || x >= to) track += rect;
      else if (lit(x, y, d)) fill[shadeAt(d)] += rect;
    }
  }
  return { fill, track };
}

/**
 * SVG paths of icon art at double size (2 × 2 cells of 3 px per icon cell): the main tone split
 * by opacity step, dithered from the upper third down to the base, and the second tone.
 */
export function artPaths(rows: readonly string[]) {
  const main = SHADES.map(() => "");
  let second = "";
  const h = rows.length * 2;
  for (let y = 0; y < h; y++) {
    const d = y < h / 3 ? 1 : 1 - 0.55 * ((y - h / 3) / (h - h / 3));
    for (let x = 0; x < rows[0].length * 2; x++) {
      const c = rows[y >> 1][x >> 1];
      if (c === "." || !lit(x, y, d)) continue;
      const rect = `M${x * 4} ${y * 4}h3v3h-3z`;
      if (c === "#") main[shadeAt(d)] += rect;
      else second += rect;
    }
  }
  return { main, second };
}

/**
 * Share `n` cells among `sizes`, in order, by cumulative rounding so they always add up to `n`.
 * Any non-zero size gets at least one cell, taken from the largest.
 */
export function shareCells(sizes: number[], n: number): number[] {
  const total = sizes.reduce((s, x) => s + x, 0);
  if (total <= 0) return sizes.map(() => 0);
  let acc = 0;
  let used = 0;
  const out = sizes.map((x) => {
    acc += x;
    const end = Math.round((acc / total) * n);
    const k = end - used;
    used = end;
    return k;
  });
  sizes.forEach((x, i) => {
    if (x > 0 && !out[i]) {
      out[out.indexOf(Math.max(...out))]--;
      out[i] = 1;
    }
  });
  return out;
}

export interface Slice {
  value: number;
  color: string;
}

/** Angle from 12 o'clock, clockwise, in [0, 2π). */
const angleOf = (dx: number, dy: number) => {
  const a = Math.atan2(dx, -dy);
  return a < 0 ? a + 2 * Math.PI : a;
};

/** Slice under the point (dx, dy) from the ring center, or -1 off the ring. */
export function sliceAt(slices: Slice[], dx: number, dy: number, outer: number, inner: number): number {
  const r = Math.hypot(dx, dy);
  const total = slices.reduce((s, x) => s + x.value, 0);
  if (r > outer || r < inner || total <= 0) return -1;
  const f = angleOf(dx, dy) / (2 * Math.PI);
  let acc = 0;
  for (let i = 0; i < slices.length; i++) {
    acc += slices[i].value / total;
    if (f < acc) return i;
  }
  return slices.length - 1;
}

/**
 * Paint a ring of cells of `size` CSS px square. Shade runs from full at the outer edge to
 * dithered at the inner edge; a thin gap separates slices. `focus` is the highlighted slice
 * (-1 for none); the others dim while one is focused. `sweep` (0 to 1) reveals it clockwise.
 */
export function ring(
  ctx: CanvasRenderingContext2D,
  slices: Slice[],
  size: number,
  dpr: number,
  opts: { inner?: number; focus?: number; sweep?: number } = {},
) {
  const pitch = Math.max(2, Math.round((CELL + GAP) * dpr));
  const cell = pitch - Math.max(1, Math.round(GAP * dpr));
  const px = size * dpr;
  const outer = px / 2;
  const inner = outer * (opts.inner ?? 0.62);
  const total = slices.reduce((s, x) => s + x.value, 0);
  if (total <= 0) return;
  const ends: number[] = [];
  slices.reduce((acc, s) => (ends.push(acc + s.value / total), acc + s.value / total), 0);
  const focus = opts.focus ?? -1;
  const n = Math.floor(px / pitch);
  for (let y = 0; y < n; y++) {
    for (let x = 0; x < n; x++) {
      const dx = (x + 0.5) * pitch - outer;
      const dy = (y + 0.5) * pitch - outer;
      const r = Math.hypot(dx, dy);
      if (r > outer || r < inner) continue;
      const f = angleOf(dx, dy) / (2 * Math.PI);
      if (f > (opts.sweep ?? 1)) continue;
      const i = ends.findIndex((e) => f < e);
      const k = i < 0 ? slices.length - 1 : i;
      // Leave about one cell of arc empty at the start of each slice that has room for it.
      const start = k ? ends[k - 1] : 0;
      if (slices.length > 1 && (f - start) * 2 * Math.PI * r < pitch * 0.9 && (ends[k] - start) * 2 * Math.PI * r > pitch * 3) continue;
      const d = k === focus ? 1 : 0.45 + 0.55 * ((r - inner) / (outer - inner));
      if (!lit(x, y, d)) continue;
      ctx.globalAlpha = focus >= 0 && k !== focus ? 0.22 : shade(d);
      ctx.fillStyle = slices[k].color;
      ctx.fillRect(x * pitch, y * pitch, cell, cell);
    }
  }
  ctx.globalAlpha = 1;
}

/** Size a canvas for `w` × `h` CSS px at the display scale and return its context (device px). */
export function setup(canvas: HTMLCanvasElement, w: number, h: number) {
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(w * dpr);
  canvas.height = Math.round(h * dpr);
  const ctx = canvas.getContext("2d")!;
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  return { ctx, dpr };
}

/** Resolve a CSS color expression (`var(--accent)`, `light-dark(…)`) to `rgb(…)` for canvas. */
export function resolveColor(el: Element, css: string): string {
  const probe = document.createElement("span");
  probe.style.color = css;
  probe.style.display = "none";
  el.appendChild(probe);
  const c = getComputedStyle(probe).color;
  probe.remove();
  return c;
}
