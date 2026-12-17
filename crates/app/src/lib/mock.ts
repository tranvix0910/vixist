// Dev-only fake backend so `npm run dev` works in a plain browser. Never bundled in production
// builds: api.ts only imports it when import.meta.env.DEV is true and Tauri is absent.
// `?rows=10000` in the URL generates that many project artifacts; `?fda=0` simulates missing access.

import type { Artifact, ArtifactKind, CleanPlan, CleanReport, Settings } from "./api";

type Handler = (e: { payload: unknown }) => void;
const listeners = new Map<string, Set<Handler>>();
const params = new URLSearchParams(location.search);
const DAY = 86400;
const now = Math.floor(Date.now() / 1000);

let seed = 7;
const rand = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
const pick = <T>(xs: T[]) => xs[Math.floor(rand() * xs.length)];

let settings: Settings = {
  scan_roots: ["/Users/dev"],
  ignore: ["**/Library/**"],
  stale_days: 90,
  delete_mode: "trash",
  theme: "system",
};

const projectKinds: [string, string, ArtifactKind][] = [
  ["npm", "node_modules", "dependencies"],
  ["pnpm", "node_modules", "dependencies"],
  ["cargo", "target", "build_output"],
  ["python", ".venv", "dependencies"],
  ["terraform", ".terraform", "dependencies"],
];

function projects(n: number): Artifact[] {
  const words = ["api", "web", "infra", "cli", "site", "worker", "demo", "lab", "tools", "core"];
  return Array.from({ length: n }, (_, i) => {
    const [provider, dir, kind] = pick(projectKinds);
    const root = `/Users/dev/Projects/${pick(words)}-${pick(words)}-${i}`;
    const age = Math.floor(rand() * 300);
    return {
      provider,
      name: root.split("/").pop()!,
      version: null,
      path: `${root}/${dir}`,
      scope: { type: "project", path: root },
      kind,
      size: Math.floor(rand() ** 3 * 3e9),
      last_used: now - age * DAY,
      stale: age > settings.stale_days,
    };
  });
}

const globals: Artifact[] = [
  ["npm", "typescript", "5.9.2", "/usr/local/lib/node_modules/typescript", "global", "package", 23e6],
  ["npm", "_cacache", null, "/Users/dev/.npm/_cacache", "cache", "cache", 2.1e9],
  ["pnpm", "store v10", null, "/Users/dev/Library/pnpm/store/v10", "cache", "cache", 4.4e9],
  ["yarn", "cache", null, "/Users/dev/Library/Caches/Yarn", "cache", "cache", 1.2e9],
  ["cargo", "registry", null, "/Users/dev/.cargo/registry", "cache", "cache", 1.8e9],
  ["cargo", "stable-aarch64-apple-darwin", "1.90.0", "/Users/dev/.rustup/toolchains/stable", "global", "toolchain", 1.3e9],
  ["python", "uv cache", null, "/Users/dev/.cache/uv", "cache", "cache", 3.1e9],
  ["python", "pip cache", null, "/Users/dev/Library/Caches/pip", "cache", "cache", 6e8],
  ["terraform", "plugin cache", null, "/Users/dev/.terraform.d/plugin-cache", "cache", "cache", 9e8],
  ["docker", "Docker.raw", null, "/Users/dev/Library/Containers/com.docker.docker/Data/vms/0/data", "cache", "other", 1.6e10],
  ["homebrew", "downloads", null, "/Users/dev/Library/Caches/Homebrew", "cache", "cache", 2.5e9],
  ["homebrew", "node", "24.1.0", "/opt/homebrew/Cellar/node/24.1.0", "global", "package", 8e7],
].map(([provider, name, version, path, scope, kind, size]) => ({
  provider: provider as string,
  name: name as string,
  version: version as string | null,
  path: path as string,
  scope: { type: scope as "global" | "cache" },
  kind: kind as ArtifactKind,
  size: size as number,
  last_used: now - Math.floor(rand() * 60) * DAY,
  stale: false,
}));

let found: Artifact[] = projects(Number(params.get("rows") ?? 300));
let cached: Artifact[] = [];

function emit(event: string, payload: unknown) {
  listeners.get(event)?.forEach((cb) => cb({ payload }));
}

function scan() {
  const t0 = performance.now();
  const items = found;
  let i = 0;
  let bytes = 0;
  const tick = () => {
    const batch = items.slice(i, i + Math.max(5, Math.ceil(items.length / 40)));
    for (const a of batch) {
      bytes += a.size;
      emit("scan://found", a);
    }
    i += batch.length;
    emit("scan://progress", { dirs_seen: i * 37, bytes });
    if (i < items.length) return void setTimeout(tick, 40);
    cached = [...items];
    emit("scan://done", {
      artifacts: items.length,
      bytes,
      dirs_seen: i * 37,
      elapsed_ms: Math.round(performance.now() - t0),
      errors: 0,
    });
  };
  setTimeout(tick, 100);
}

function plan(paths: string[], permanent: boolean): CleanPlan {
  const all = [...found, ...globals];
  const items = all.filter((a) => paths.includes(a.path));
  return { items, total_bytes: items.reduce((s, a) => s + a.size, 0), dry_run: false, permanent, refused: [] };
}

export async function invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
  await new Promise((r) => setTimeout(r, 80));
  switch (cmd) {
    case "start_scan":
      return scan();
    case "list_global":
      return globals;
    case "get_cached":
      return cached;
    case "plan_clean":
      return plan(args.paths as string[], args.permanent as boolean);
    case "execute_clean": {
      await new Promise((r) => setTimeout(r, 900));
      const p = plan(args.paths as string[], args.permanent as boolean);
      // Fail one item so the failure UI is exercisable.
      const [bad, ...ok] = p.items;
      const failed = p.items.length > 1 ? [{ path: bad.path, error: "Permission denied (os error 13)" }] : [];
      const cleaned = (failed.length ? ok : p.items).map((a) => a.path);
      found = found.filter((a) => !cleaned.includes(a.path));
      cached = cached.filter((a) => !cleaned.includes(a.path));
      const freed = p.items.filter((a) => cleaned.includes(a.path)).reduce((s, a) => s + a.size, 0);
      return { cleaned, failed, freed_bytes: freed, dry_run: false } satisfies CleanReport;
    }
    case "get_settings":
      return structuredClone(settings);
    case "save_settings":
      settings = structuredClone(args.settings as Settings);
      return;
    case "check_full_disk_access":
      return params.get("fda") !== "0";
    case "reveal_path":
      console.info("[mock] reveal", args.path);
      return;
    default:
      throw new Error(`mock: unknown command ${cmd}`);
  }
}

export async function listen(event: string, cb: Handler): Promise<() => void> {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event)!.add(cb);
  return () => listeners.get(event)?.delete(cb);
}
