// Run with `npm test` (Node strips the types).
import { artPaths, bucketAt, bucketCols, cellsFor, densityAt, grid, lit, meterPaths, shareCells, sliceAt } from "./pixel.ts";

function ok(cond: unknown, msg = "assertion failed"): asserts cond {
  if (!cond) throw new Error(msg);
}
const eq = (a: unknown, b: unknown, msg?: string) => ok(a === b, msg ?? `${a} !== ${b}`);

// Dither: the share of lit cells in a 4×4 tile follows the density.
for (const d of [0, 0.25, 0.5, 0.75, 1]) {
  let n = 0;
  for (let y = 0; y < 4; y++) for (let x = 0; x < 4; x++) n += +lit(x, y, d);
  eq(n, Math.round(d * 16), `density ${d}`);
}

// Density: full at the top, about 0.45 at the base.
eq(densityAt(0, 20), 1);
eq(densityAt(1, 20), 1);
ok(Math.abs(densityAt(19, 20) - 0.45) < 1e-9);

// Grid: 4 px pitch at 1x; whole cells only; snapped to device pixels at 1.25x.
const g = grid(100, 50, { left: 10, right: 6, top: 4, bottom: 6 }, 1);
eq(g.pitch, 4);
eq(g.cell, 3);
eq(g.cols, 21);
eq(g.rows, 10);
const g125 = grid(100, 50, { left: 0, right: 0, top: 0, bottom: 0 }, 1.25);
eq(g125.pitch, 5);
eq(g125.cell, 4);

// Values to rows: zero is empty, tiny values still show, the max fills the plot.
eq(cellsFor(0, 100, 40), 0);
eq(cellsFor(0.1, 100, 40), 1);
eq(cellsFor(100, 100, 40), 40);
eq(cellsFor(50, 0, 40), 0);

// Buckets map to columns and back.
const n = 7;
for (let i = 0; i < n; i++) {
  const [c] = bucketCols(g, i, n);
  eq(bucketAt(g, (g.left + c * g.pitch + 1) / g.dpr, n), i, `bucket ${i}`);
}
eq(bucketAt(g, 0, n), -1);
eq(bucketAt(g, 1000, n), -1);

// Ring hit test: 12 o'clock is the first slice, clockwise after that, holes miss.
const slices = [
  { value: 1, color: "" },
  { value: 1, color: "" },
  { value: 2, color: "" },
];
eq(sliceAt(slices, 0.1, -80, 100, 60), 0);
eq(sliceAt(slices, 80, 10, 100, 60), 1);
eq(sliceAt(slices, -80, 0, 100, 60), 2);
eq(sliceAt(slices, 0, 0, 100, 60), -1);
eq(sliceAt(slices, 0, -120, 100, 60), -1);

// Art: the top is solid, the base dithered, empty cells stay empty.
const art = artPaths(["##", "##", "##", "o."]);
const at = (d: string, x: number, y: number) => d.includes(`M${x * 4} ${y * 4}h`);
ok([0, 1, 2, 3].every((x) => at(art.main[0], x, 0) && at(art.main[0], x, 1)));
ok(!art.main.concat(art.second).some((d) => at(d, 3, 7)));

// Disk map: cells add up, and nothing non-zero disappears.
eq(shareCells([32, 24, 44], 200).join(), "64,48,88");
eq(shareCells([1, 1, 1], 200).reduce((a, b) => a + b), 200);
eq(shareCells([1, 0, 99999], 200).join(), "1,0,199");
eq(shareCells([0, 0], 200).join(), "0,0");

// Meter: solid at the end of the fill, empty cells only outside it.
const cells = (d: string) => d.split("M").length - 1;
const m = meterPaths(20, 3, 0, 10, 3, 4);
eq(cells(m.track), 30);
ok(m.fill[0].includes("M36 0h3") && m.fill[0].includes("M32 8h3"));
ok(cells(m.fill.join("")) < 30, "dithered");
eq(cells(meterPaths(20, 3, 0, 0, 3, 4).track), 60);
eq(meterPaths(20, 3, 0, 20, 3, 4).track, "");

console.log("pixel tests passed");
