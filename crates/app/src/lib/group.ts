// Grouping for the artifact table: repeated small hits per project ("__pycache__ × 340") and the
// optional one-row-per-project view. Pure functions so the table only renders the result.

import type { Artifact, Safety } from "./api";

export interface Group {
  group: true;
  /** Stable id for the expanded state. */
  key: string;
  /** Project group: one row per project root. Otherwise a run of repeated hits. */
  project: boolean;
  name: string;
  /** Provider id; "" when a project mixes several. */
  provider: string;
  /** Project root. */
  path: string;
  items: Artifact[];
  children: Entry[];
  size: number;
  last_used: number | null;
  safety: Safety;
  stale: boolean;
}
export type Entry = Artifact | Group;
export interface Row {
  e: Entry;
  depth: number;
}

export const isGroup = (e: Entry): e is Group => "group" in e;
export const RANK: Record<Safety, number> = { safe: 0, review: 1, keep: 2 };
export const worst = (xs: Artifact[]): Safety =>
  xs.reduce<Safety>((w, a) => (RANK[a.safety] > RANK[w] ? a.safety : w), "safe");
const rootOf = (a: Artifact) => (a.scope.type === "project" ? a.scope.path : null);

function makeGroup(key: string, project: boolean, name: string, path: string, items: Artifact[], children: Entry[]): Group {
  const providers = new Set(items.map((a) => a.provider));
  return {
    group: true,
    key,
    project,
    name,
    provider: providers.size === 1 ? items[0].provider : "",
    path,
    items,
    children,
    size: items.reduce((s, a) => s + a.size, 0),
    last_used: items.reduce<number | null>((m, a) => (a.last_used != null && (m == null || a.last_used > m) ? a.last_used : m), null),
    safety: worst(items),
    stale: items.every((a) => a.stale),
  };
}

/** Bucket project artifacts by root; artifacts without one come back in `rest`. */
function byRoot(items: Artifact[], key: (a: Artifact, root: string) => string) {
  const m = new Map<string, Artifact[]>();
  const rest: Artifact[] = [];
  for (const a of items) {
    const r = rootOf(a);
    if (r == null) rest.push(a);
    else {
      const k = key(a, r);
      const list = m.get(k);
      list ? list.push(a) : m.set(k, [a]);
    }
  }
  return { m, rest };
}

/** Collapse more than 3 hits with the same name and provider under one project root
 * (any 2 or more for __pycache__) into one group. */
export function repeats(items: Artifact[]): Entry[] {
  const { m, rest } = byRoot(items, (a, r) => `${r}\0${a.provider}\0${a.name}`);
  const out: Entry[] = rest;
  for (const [k, list] of m) {
    const a = list[0];
    if (list.length > 3 || (list.length > 1 && a.name === "__pycache__"))
      out.push(makeGroup(k, false, `${a.name} × ${list.length.toLocaleString()}`, rootOf(a)!, list, list));
    else out.push(...list);
  }
  return out;
}

/** One group per project root; repeated hits inside it are grouped again. */
export function byProject(items: Artifact[]): Entry[] {
  const { m, rest } = byRoot(items, (_, r) => r);
  const out: Entry[] = rest;
  for (const [r, list] of m)
    out.push(makeGroup(`p\0${r}`, true, r.split(/[\\/]/).filter(Boolean).pop() ?? r, r, list, repeats(list)));
  return out;
}

/** Artifacts at least `minSize`, where a run of repeated hits counts by its total, so 340 tiny
 * __pycache__ dirs still show as one group row. */
export const atLeast = (items: Artifact[], minSize: number): Artifact[] =>
  minSize ? repeats(items).flatMap((e) => (e.size < minSize ? [] : isGroup(e) ? e.items : [e])) : items;

export type SortKey = "name" | "provider" | "size" | "version" | "path" | "last_used" | "safety";

const val = (e: Entry, k: SortKey): string | number =>
  k === "safety" ? RANK[e.safety] : k === "version" ? (isGroup(e) ? "" : (e.version ?? "")) : (e[k] ?? "");

/** Sort entries in place, children too. */
export function sortEntries(entries: Entry[], k: SortKey, desc: boolean): Entry[] {
  const dir = desc ? -1 : 1;
  entries.sort((a, b) => {
    const x = val(a, k);
    const y = val(b, k);
    return (x < y ? -1 : x > y ? 1 : 0) * dir;
  });
  for (const e of entries) if (isGroup(e) && e.children.length > 1) sortEntries(e.children, k, desc);
  return entries;
}

/** Display rows: each entry, then the children of expanded groups. */
export function flatten(entries: Entry[], expanded: Set<string>, depth = 0, out: Row[] = []): Row[] {
  for (const e of entries) {
    out.push({ e, depth });
    if (isGroup(e) && expanded.has(e.key)) flatten(e.children, expanded, depth + 1, out);
  }
  return out;
}
