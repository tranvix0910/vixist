import type { Artifact } from "./api";

const UNITS = ["B", "KB", "MB", "GB", "TB"];

/** Decimal units, like Finder and the CLI. */
export function bytes(n: number): string {
  let i = 0;
  while (n >= 1000 && i < UNITS.length - 1) {
    n /= 1000;
    i++;
  }
  return `${i === 0 ? n : n.toFixed(n < 10 ? 1 : 0)} ${UNITS[i]}`;
}

export function ago(unix: number | null): string {
  if (unix == null) return "";
  const days = Math.floor((Date.now() / 1000 - unix) / 86400);
  if (days < 1) return "today";
  if (days < 30) return `${days}d ago`;
  if (days < 365) return `${Math.floor(days / 30)}mo ago`;
  return `${Math.floor(days / 365)}y ago`;
}

/** Short relative time for recent events: "just now", "5 min ago", "3 h ago", else ago(). */
export function since(unix: number): string {
  const s = Date.now() / 1000 - unix;
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return ago(unix);
}

export const scopeLabel = { global: "Global", cache: "Cache", project: "Project" } as const;

export function sumBy(items: Artifact[], key: (a: Artifact) => string): [string, number][] {
  const m = new Map<string, number>();
  for (const a of items) m.set(key(a), (m.get(key(a)) ?? 0) + a.size);
  return [...m].sort((x, y) => y[1] - x[1]);
}
