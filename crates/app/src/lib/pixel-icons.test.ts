// Run with `npm test` (Node strips the types).
import { ICON_GRID, ICONS, iconPath, snapSize, type IconName } from "./pixel-icons.ts";

function ok(cond: unknown, msg = "assertion failed"): asserts cond {
  if (!cond) throw new Error(msg);
}

for (const [name, rows] of Object.entries(ICONS)) {
  ok(rows.length === ICON_GRID, `${name}: ${rows.length} rows`);
  for (const r of rows) ok(/^[#o.]{12}$/.test(r), `${name}: bad row "${r}"`);
  // The two paths cover exactly the drawn cells.
  const area = (d: string) => [...d.matchAll(/h(\d+)v1/g)].reduce((s, m) => s + Number(m[1]), 0);
  const cells = (c: string) => rows.join("").split(c).length - 1;
  ok(area(iconPath(name as IconName, "#")) === cells("#"), `${name}: main path`);
  ok(area(iconPath(name as IconName, "o")) === cells("o"), `${name}: second path`);
}

// Every size lands on whole device pixels.
for (const dpr of [1, 1.25, 1.5, 2, 3])
  for (const size of [12, 18, 24]) {
    const cell = (snapSize(size, dpr) * dpr) / ICON_GRID;
    ok(Math.abs(cell - Math.round(cell)) < 1e-9 && cell >= 1, `${size} px at ${dpr}`);
  }
ok(snapSize(18, 2) === 18);
ok(snapSize(24, 1) === 24);

console.log("pixel icon tests passed");
