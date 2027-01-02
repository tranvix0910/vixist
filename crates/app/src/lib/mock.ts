// Dev-only fake backend so `npm run dev` works in a plain browser. Never bundled in production
// builds: api.ts only imports it when import.meta.env.DEV is true and Tauri is absent.
// `?rows=10000` in the URL generates that many project artifacts; `?fda=0` simulates missing access.
// `?demo=1` is for recording the README GIFs: no clean fails and package jobs run faster.

import type {
  Artifact,
  ArtifactKind,
  CleanEvent,
  CleanPlan,
  CleanReport,
  InstalledPackage,
  Safety,
  ManagerInfo,
  Operation,
  OpKind,
  OpRecord,
  Outdated,
  SearchHit,
  Settings,
  UsageHistory,
  UsageRange,
  UsageTotals,
} from "./api";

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
  ignore: ["vendor"],
  stale_days: 90,
  protected_paths: [],
  delete_mode: "trash",
  theme: "system",
};

const projectKinds: [string, string, ArtifactKind, Safety, string][] = [
  ["npm", "node_modules", "dependencies", "review", "Reinstalled by npm install"],
  ["pnpm", "node_modules", "dependencies", "review", "Reinstalled by pnpm install"],
  ["cargo", "target", "build_output", "safe", "Rebuilt by cargo build"],
  ["python", ".venv", "dependencies", "review", "Recreate the virtualenv to restore"],
  ["python", "__pycache__", "build_output", "safe", "Recreated when Python runs"],
  ["terraform", ".terraform", "dependencies", "safe", "Recreated by terraform init"],
];

function projects(n: number): Artifact[] {
  const words = ["api", "web", "infra", "cli", "site", "worker", "demo", "lab", "tools", "core"];
  return Array.from({ length: n }, (_, i) => {
    const [provider, dir, kind, level, reason] = pick(projectKinds);
    const backup = rand() < 0.05;
    const root = `/Users/dev/${backup ? "Backups/2025-06" : "Projects"}/${pick(words)}-${pick(words)}-${i}`;
    const age = Math.floor(rand() * 300);
    const stale = age > settings.stale_days;
    // Mirrors vixist-core safety.rs: protected path, then stale review -> safe, then "changed N days ago".
    const [safety, safety_reason]: [Safety, string] = backup
      ? ["keep", "Inside a backup folder"]
      : level !== "review"
        ? [level, reason]
        : stale
          ? ["safe", `Project unused for ${age} days`]
          : ["review", `Project changed ${age === 0 ? "today" : age === 1 ? "1 day ago" : `${age} days ago`}`];
    return {
      provider,
      name: root.split("/").pop()!,
      version: null,
      path: `${root}/${dir}`,
      scope: { type: "project", path: root },
      kind,
      size: Math.floor(rand() ** 3 * 3e9),
      last_used: now - age * DAY,
      stale,
      safety,
      safety_reason,
    };
  });
}

const globals: Artifact[] = [
  ["npm", "typescript", "5.9.2", "/usr/local/lib/node_modules/typescript", "global", "package", 23e6, "review", "Installed globally, check nothing uses it"],
  ["npm", "_cacache", null, "/Users/dev/.npm/_cacache", "cache", "cache", 2.1e9, "safe", "Downloaded again by npm when needed"],
  ["pnpm", "store v10", null, "/Users/dev/Library/pnpm/store/v10", "cache", "cache", 4.4e9, "review", "Shared by every pnpm project, slow to refill"],
  ["yarn", "cache", null, "/Users/dev/Library/Caches/Yarn", "cache", "cache", 1.2e9, "safe", "Downloaded again by yarn when needed"],
  ["cargo", "registry", null, "/Users/dev/.cargo/registry", "cache", "cache", 1.8e9, "safe", "Downloaded again by cargo when needed"],
  ["cargo", "stable-aarch64-apple-darwin", "1.90.0", "/Users/dev/.rustup/toolchains/stable", "global", "toolchain", 1.3e9, "review", "Reinstall with rustup toolchain install"],
  ["python", "uv cache", null, "/Users/dev/.cache/uv", "cache", "cache", 3.1e9, "safe", "Downloaded again by python when needed"],
  ["python", "pip cache", null, "/Users/dev/Library/Caches/pip", "cache", "cache", 6e8, "safe", "Downloaded again by python when needed"],
  ["terraform", "plugin cache", null, "/Users/dev/.terraform.d/plugin-cache", "cache", "cache", 9e8, "safe", "Downloaded again by terraform when needed"],
  ["docker", "pgdata", null, "docker:volume/pgdata", "global", "other", 1.6e9, "keep", "Docker volume holds container data"],
  ["docker", "build cache", null, "docker:build-cache", "cache", "cache", 3.2e9, "safe", "Rebuilt by docker build"],
  ["homebrew", "downloads", null, "/Users/dev/Library/Caches/Homebrew", "cache", "cache", 2.5e9, "safe", "Downloaded again by homebrew when needed"],
  ["homebrew", "node", "24.1.0", "/opt/homebrew/Cellar/node/24.1.0", "global", "package", 8e7, "review", "Installed globally, check nothing uses it"],
].map(([provider, name, version, path, scope, kind, size, safety, safety_reason]) => ({
  provider: provider as string,
  name: name as string,
  version: version as string | null,
  path: path as string,
  scope: { type: scope as "global" | "cache" },
  kind: kind as ArtifactKind,
  size: size as number,
  last_used: now - Math.floor(rand() * 60) * DAY,
  stale: false,
  safety: safety as Safety,
  safety_reason: safety_reason as string,
}));

/** Python projects hold many small __pycache__ dirs; the table groups them per project. */
function pycaches(list: Artifact[]): Artifact[] {
  return list
    .filter((a) => a.provider === "python" && a.scope.type === "project")
    .flatMap((a) => {
      const root = (a.scope as { path: string }).path;
      return Array.from({ length: 2 + Math.floor(rand() * 60) }, (_, j) => ({
        ...a,
        name: "__pycache__",
        kind: "build_output" as ArtifactKind,
        path: `${root}/src/mod${j}/__pycache__`,
        size: Math.floor(rand() * 4e5),
        ...(a.safety === "keep" ? {} : { safety: "safe" as Safety, safety_reason: "Recreated when Python runs" }),
      }));
    });
}

const base = projects(Number(params.get("rows") ?? 300));
let found: Artifact[] = [...base, ...pycaches(base)];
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
  const want = new Set(paths);
  const all = [...found, ...globals].filter((a) => want.has(a.path));
  const items = all.filter((a) => a.safety !== "keep");
  const review = items.filter((a) => a.safety === "review");
  const refused = all.filter((a) => a.safety === "keep").map((a) => ({ path: a.path, error: `kept: ${a.safety_reason}` }));
  const sum = (xs: Artifact[]) => xs.reduce((s, a) => s + a.size, 0);
  return {
    items,
    total_bytes: sum(items),
    dry_run: false,
    permanent,
    refused,
    review_count: review.length,
    review_bytes: sum(review),
  };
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
    case "get_cached_global":
      return params.get("noglobal") ? null : { artifacts: globals, listed_at: now - 3 * 3600 };
    case "plan_clean":
      return plan(args.paths as string[], args.permanent as boolean);
    case "execute_clean": {
      const p = plan(args.paths as string[], args.permanent as boolean);
      // Stream progress like the real command: per item, then running file counts.
      let files = 0;
      let freedSoFar = 0;
      for (const [i, a] of p.items.entries()) {
        const n = Math.max(1, Math.round(a.size / 40_000));
        for (let k = 0; k <= 4; k++) {
          emit("clean://progress", {
            item: i + 1,
            items: p.items.length,
            path: a.path,
            files: files + Math.round((n * k) / 4),
            freed_bytes: freedSoFar + Math.round((a.size * k) / 4),
            total_bytes: p.total_bytes,
          });
          await new Promise((r) => setTimeout(r, Math.min(250, 1500 / p.items.length / 5)));
        }
        files += n;
        freedSoFar += a.size;
      }
      // Fail one item so the failure UI is exercisable.
      const [bad, ...ok] = p.items;
      const failed = p.items.length > 1 && !params.get("demo") ? [{ path: bad.path, error: "Permission denied (os error 13)" }] : [];
      const cleaned = (failed.length ? ok : p.items).map((a) => a.path);
      const gone = new Set(cleaned);
      found = found.filter((a) => !gone.has(a.path));
      cached = cached.filter((a) => !gone.has(a.path));
      const freed = p.items.filter((a) => gone.has(a.path)).reduce((s, a) => s + a.size, 0);
      liveCleans.push({ at: Math.floor(Date.now() / 1000), items: cleaned.length, files, freed_bytes: freed, permanent: args.permanent as boolean });
      return { cleaned, failed, freed_bytes: freed, files, dry_run: false } satisfies CleanReport;
    }
    case "usage_history":
      return usage(args.range as UsageRange);
    case "get_settings":
      return structuredClone(settings);
    case "save_settings":
      settings = structuredClone(args.settings as Settings);
      return;
    case "check_full_disk_access":
      return params.get("fda") !== "0";
    case "disk_space":
      if (params.get("nodisk")) throw "disk space unavailable";
      return { total: 994e9, free: 251e9 };
    case "list_managers":
      return managers;
    case "list_packages":
      return installed[args.manager as string] ?? [];
    case "list_outdated":
      return outdated(args.manager as string | undefined);
    case "search_packages":
      return search(args.manager as string, args.query as string);
    case "preview_operation":
      return preview(args.op as Operation);
    case "run_operation":
      return run(args.op as Operation);
    case "cancel_operation":
      return cancel(args.id as string);
    case "operation_history":
      return [...history];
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

// ---------- Package management ----------
// Jobs run one per manager, stream a line every 250 ms, and change the installed lists on
// success. `?fail=<name>` makes operations on that package fail.

const ALL_OPS: OpKind[] = ["install", "uninstall", "upgrade"];
const managers: ManagerInfo[] = [
  { id: "npm", display_name: "npm", available: true, ops: ALL_OPS, needs_elevation: false },
  { id: "brew", display_name: "Homebrew", available: true, ops: [...ALL_OPS, "purge"], needs_elevation: false },
  { id: "choco", display_name: "Chocolatey", available: true, ops: ALL_OPS, needs_elevation: true },
  { id: "pnpm", display_name: "pnpm", available: false, ops: ALL_OPS, needs_elevation: false },
];
const pkg = (manager: string, name: string, version: string, latest: string | null, size: number): InstalledPackage => ({
  manager,
  name,
  version,
  latest,
  size,
  path: manager === "npm" ? `/opt/homebrew/lib/node_modules/${name}` : null,
  cask: false,
});
const installed: Record<string, InstalledPackage[]> = {
  npm: [
    pkg("npm", "npm", "10.9.2", "11.4.0", 9.1e6),
    pkg("npm", "corepack", "0.32.0", null, 3.4e5),
    pkg("npm", "typescript", "5.9.2", null, 2.3e7),
    pkg("npm", "eslint", "9.10.0", "9.31.0", 4.2e6),
    pkg("npm", "@angular/cli", "18.2.0", "20.1.0", 6.8e7),
    pkg("npm", "vercel", "41.0.0", null, 1.1e8),
  ],
  brew: [
    pkg("brew", "git", "2.50.0", "2.51.1", 5.3e7),
    pkg("brew", "node", "24.1.0", null, 8e7),
    pkg("brew", "ripgrep", "14.1.1", null, 6.2e6),
    pkg("brew", "openssl@3", "3.5.0", "3.5.1", 3.4e7),
  ],
  choco: [pkg("choco", "7zip", "24.9.0", null, 5e6), pkg("choco", "git", "2.50.0", "2.51.1", 3e8)],
  pnpm: [],
};
const catalog: SearchHit[] = [
  { name: "is-number", version: "7.0.0", description: "Returns true if a number or string value is a finite number.", cask: false },
  { name: "is-odd", version: "3.0.1", description: "Returns true if the given number is odd.", cask: false },
  { name: "hello", version: "2.12.2", description: "Program providing model for GNU coding standards and practices", cask: false },
  { name: "prettier", version: "3.6.2", description: "Prettier is an opinionated code formatter", cask: false },
  { name: "jq", version: "1.8.1", description: "Lightweight and flexible command-line JSON processor", cask: false },
  { name: "firefox", version: "141.0", description: "Web browser (cask)", cask: true },
  { name: "httpie", version: "3.2.4", description: "User-friendly cURL replacement (command-line HTTP client)", cask: false },
];
const history: OpRecord[] = [
  {
    id: "h1",
    op: "install",
    package: { manager: "npm", name: "typescript", version: null, cask: false },
    command_line: "npm install -g typescript",
    outcome: "succeeded",
    exit_code: 0,
    duration_ms: 4200,
    started_at: now - DAY / 2,
    error: null,
  },
  {
    id: "h2",
    op: "upgrade",
    package: { manager: "brew", name: "git", version: null, cask: false },
    command_line: "brew upgrade git",
    outcome: "failed",
    exit_code: 1,
    duration_ms: 12800,
    started_at: now - DAY,
    error: "Error: git 2.51.1 is not available for your macOS version",
  },
];
const protectedNames: Record<string, string[]> = { npm: ["npm", "corepack"], pnpm: ["pnpm"] };

function outdated(manager?: string): Outdated[] {
  return Object.values(installed)
    .flat()
    .filter((p) => (!manager || p.manager === manager) && p.latest && p.latest !== p.version)
    .map((p) => ({ manager: p.manager, name: p.name, current: p.version!, latest: p.latest! }));
}

function search(manager: string, query: string): SearchHit[] {
  const q = query.trim().toLowerCase();
  const have = new Set((installed[manager] ?? []).map((p) => p.name));
  return q ? catalog.filter((h) => h.name.includes(q) && !have.has(h.name)) : [];
}

function argv(op: Operation): string[] {
  const { manager, name, version, cask } = op.package;
  const id = version ? (manager === "npm" ? `${name}@${version}` : name) : name;
  const c = cask ? ["--cask"] : [];
  switch (manager) {
    case "npm":
      return ["npm", { install: "install", uninstall: "uninstall", upgrade: "update", purge: "" }[op.op], "-g", id];
    case "brew":
      return op.op === "purge" ? ["brew", "uninstall", "--zap", ...c, name] : ["brew", op.op, ...c, id];
    case "choco":
      return ["choco", op.op, "-y", id, ...(version ? ["--version", version] : [])];
    default:
      return [manager, op.op, id];
  }
}

function preview(op: Operation): string {
  const { manager, name, version } = op.package;
  if (!/^[A-Za-z0-9@/._+~-]+$/.test(name) || name.startsWith("-") || (version && !/^[A-Za-z0-9._+~-]+$/.test(version)))
    throw `Invalid package "${name}": not a valid package name`;
  if ((op.op === "uninstall" || op.op === "purge") && protectedNames[manager]?.includes(name))
    throw `Refused: ${name} is needed by ${manager} itself`;
  if (!managers.find((m) => m.id === manager)?.ops.includes(op.op)) throw `Refused: ${manager} cannot ${op.op}`;
  return argv(op).join(" ");
}

type Job = { op: Operation; line: string; timer: number; started: number };
const queue = new Map<string, Job[]>();
const running = new Map<string, Job>();

function run(op: Operation) {
  const job = { op, line: preview(op), timer: 0, started: 0 };
  const q = queue.get(op.package.manager) ?? [];
  queue.set(op.package.manager, [...q, job]);
  if (!running.has(op.package.manager)) next(op.package.manager);
}

function next(manager: string) {
  const [job, ...rest] = queue.get(manager) ?? [];
  queue.set(manager, rest);
  if (!job) return void running.delete(manager);
  running.set(manager, job);
  job.started = Date.now();
  emit("op://started", { id: job.op.id });
  const { name } = job.op.package;
  const out = [
    `$ ${job.line}`,
    `Resolving ${name}…`,
    ...Array.from({ length: 40 }, (_, i) => `fetch ${name} chunk ${i + 1}/40 (${(i + 1) * 61} KB)`),
    `npm warn deprecated inflight@1.0.6: This module is not supported`,
    `${job.op.op} ${name}: done`,
  ];
  const fail = params.get("fail") === name;
  let i = 0;
  job.timer = window.setInterval(() => {
    if (i < out.length) {
      const stream = out[i].startsWith("npm warn") ? "stderr" : "stdout";
      emit("op://line", { id: job.op.id, stream, line: out[i++] });
      return;
    }
    finish(job, fail ? "failed" : "succeeded", fail ? 1 : 0, fail ? `E404 '${name}' is not in this registry` : null);
  }, params.get("demo") ? 90 : 250);
}

function finish(job: Job, outcome: OpRecord["outcome"], exit_code: number | null, error: string | null) {
  clearInterval(job.timer);
  const rec: OpRecord = {
    id: job.op.id,
    op: job.op.op,
    package: job.op.package,
    command_line: job.line,
    outcome,
    exit_code,
    duration_ms: job.started ? Date.now() - job.started : 0,
    started_at: Math.floor((job.started || Date.now()) / 1000),
    error,
  };
  if (outcome === "succeeded") apply(job.op);
  history.unshift(rec);
  emit("op://done", rec);
  if (running.get(job.op.package.manager) === job) next(job.op.package.manager);
}

function apply({ op, package: p }: Operation) {
  const list = installed[p.manager] ?? [];
  if (op === "uninstall" || op === "purge") installed[p.manager] = list.filter((x) => x.name !== p.name);
  else if (op === "upgrade") installed[p.manager] = list.map((x) => (x.name === p.name ? { ...x, version: x.latest ?? x.version, latest: null } : x));
  else {
    const hit = catalog.find((h) => h.name === p.name);
    installed[p.manager] = [...list, pkg(p.manager, p.name, p.version || hit?.version || "1.0.0", null, 1.2e6)];
  }
}

function cancel(id: string): boolean {
  for (const [manager, q] of queue) {
    const job = q.find((j) => j.op.id === id);
    if (job) {
      queue.set(manager, q.filter((j) => j !== job));
      finish(job, "cancelled", null, null);
      return true;
    }
  }
  const job = [...running.values()].find((j) => j.op.id === id);
  if (!job) return false;
  finish(job, "cancelled", null, "cancelled by user");
  return true;
}

// ---------- Usage history ----------
// A deterministic year shaped like the real retention: hourly points for 14 days, one a day
// before that. Values are relative and scaled so the newest point equals today's mock totals.
// `?history=0` gives no history, `?history=new` only a few hours (the empty state).

const HOUR = 3600;
const liveCleans: CleanEvent[] = [];
const pastCleans: { at: number; items: number; files: number; share: number }[] = [];
const usagePoints: [number, UsageTotals][] = (() => {
  const mode = params.get("history");
  if (mode === "0") return [];
  let r = 11;
  const rnd = () => ((r = (r * 16807) % 2147483647) / 2147483647);
  const pts: [number, UsageTotals][] = [];
  let [p, c, g] = [0.55, 0.5, 0.92];
  const from = mode === "new" ? now - 3 * HOUR : now - 366 * DAY;
  for (let t = from; t <= now; t += t < now - 14 * DAY ? DAY : HOUR) {
    const daily = t < now - 14 * DAY;
    const k = daily ? 1 : 1 / 24;
    p += 0.0016 * k + (rnd() - 0.5) * 0.008 * Math.sqrt(k) + (rnd() < 0.04 * k ? 0.02 : 0);
    c += 0.0006 * k + (rnd() - 0.5) * 0.004 * Math.sqrt(k);
    if (rnd() < 0.01 * k) g += 0.03;
    if (rnd() < 0.03 * k) {
      const before = p + c;
      p *= 0.88;
      c *= 0.6;
      pastCleans.push({ at: t, items: 40 + Math.floor(rnd() * 900), files: Math.floor(rnd() * 4e6), share: before - p - c });
    }
    pts.push([t, { project: p, cache: c, global: g }]);
  }
  return pts;
})();

function currentTotals(): UsageTotals {
  const t = { project: 0, cache: 0, global: 0 };
  for (const a of [...globals, ...found]) t[a.scope.type] += a.size;
  return t;
}

function usage(range: UsageRange): UsageHistory {
  const [len, step] = ({ "7d": [7 * DAY, HOUR], "30d": [30 * DAY, 4 * HOUR], "90d": [90 * DAY, 12 * HOUR], "1y": [366 * DAY, 2 * DAY] } as const)[range];
  const end = (Math.floor(now / step) + 1) * step;
  const start = end - len;
  const target = currentTotals();
  const last = usagePoints.at(-1)?.[1];
  const scale = (k: keyof UsageTotals) => (last?.[k] ? target[k] / last[k] : 0);
  const pts = usagePoints.map(([t, v]): [number, UsageTotals] => [
    t,
    { project: Math.round(v.project * scale("project")), cache: Math.round(v.cache * scale("cache")), global: Math.round(v.global * scale("global")) },
  ]);
  if (pts.length) pts[pts.length - 1][1] = target;
  const buckets = [];
  let i = -1;
  for (let b = start; b < end; b += step) {
    while (i + 1 < pts.length && pts[i + 1][0] < b + step) i++;
    buckets.push({ start: b, totals: i >= 0 ? pts[i][1] : null, measured: i >= 0 && pts[i][0] >= b });
  }
  const unit = (target.project + target.cache) / ((last?.project ?? 1) + (last?.cache ?? 1));
  const cleans = [
    ...pastCleans.map(({ share, ...c }) => ({ ...c, freed_bytes: Math.round(share * unit), permanent: false })),
    ...liveCleans,
  ].filter((c) => c.at >= start && c.at < end);
  return { range, step, buckets, cleans };
}
