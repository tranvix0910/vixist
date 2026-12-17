// Run with `npm test` (Node strips the types).
import type { Artifact } from "./api";
import { atLeast, byProject, flatten, isGroup, repeats } from "./group.ts";

function ok(cond: unknown, msg = "assertion failed"): asserts cond {
  if (!cond) throw new Error(msg);
}
const eq = (a: unknown, b: unknown, msg?: string) => ok(a === b, msg ?? `${a} !== ${b}`);

const art = (root: string, name: string, size: number, safety: Artifact["safety"] = "safe"): Artifact => ({
  provider: "python",
  name,
  version: null,
  path: `${root}/${name}/${size}`,
  scope: { type: "project", path: root },
  kind: "build_output",
  size,
  last_used: null,
  stale: false,
  safety,
  safety_reason: "",
});

const pyc = Array.from({ length: 340 }, (_, i) => art("/p/a", "__pycache__", 1e4 + i));
const items = [...pyc, art("/p/a", ".venv", 5e8, "review"), art("/p/b", "__pycache__", 10), art("/p/b", "__pycache__", 20)];

const g = repeats(items);
eq(g.length, 3, "two __pycache__ groups and the .venv");
const big = g.find((e) => isGroup(e) && e.items.length === 340)!;
ok(isGroup(big) && big.name === "__pycache__ × 340");

// 340 tiny dirs pass a 1 MB minimum as a group; /p/b's 30 bytes do not.
const kept = atLeast(items, 1e6);
eq(kept.length, 341);

const p = byProject(items);
eq(p.length, 2);
const a = p.find((e) => e.path === "/p/a")!;
ok(isGroup(a) && a.safety === "review" && a.children.length === 2);
eq(flatten(p, new Set()).length, 2);
eq(flatten(p, new Set([isGroup(a) ? a.key : ""])).length, 4);
console.log("group.ts ok");
