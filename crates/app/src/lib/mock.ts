// Dev-only fake backend so `npm run dev` works in a plain browser. Never bundled in production
// builds: api.ts only imports it when import.meta.env.DEV is true and Tauri is absent.
// `?rows=10000` in the URL generates that many project artifacts; `?fda=0` simulates missing access.
// Package operations stream fake output; a package named `fail-me` fails, `protected` is protected.

import type {
  Artifact,
  ArtifactKind,
  CleanPlan,
  CleanReport,
  InstalledPackage,
  ManagerInfo,
  OpPreview,
  OpRecord,
  OpRequest,
  OutdatedPackage,
  Settings,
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

const managers: ManagerInfo[] = [
  { id: "npm", display_name: "npm", available: true, supports: ["install", "uninstall", "upgrade"] },
  { id: "brew", display_name: "Homebrew", available: true, supports: ["install", "uninstall", "upgrade", "purge"] },
  { id: "pnpm", display_name: "pnpm", available: false, supports: ["install", "uninstall", "upgrade"] },
];

let installed: InstalledPackage[] = [
  ["npm", "typescript", "5.9.2", "5.9.3", 23e6],
  ["npm", "prettier", "3.6.2", null, 8e6],
  ["npm", "npm", "11.6.0", null, 1.2e7],
  ["brew", "node", "24.1.0", "24.2.0", 8e7],
  ["brew", "wget", "1.25.0", null, 4e6],
].map(([manager, name, version, latest, size]) => ({
  manager: manager as string,
  name: name as string,
  version: version as string,
  latest: latest as string | null,
  size: size as number,
  path: null,
}));

let history: OpRecord[] = [];
const running = new Map<string, () => void>();
let opSeq = 0;
const NAME = /^[A-Za-z0-9@/._+~-]+$/;

function opCommand({ op, package: p }: OpRequest): string {
  if (!NAME.test(p.name) || p.name.startsWith("-")) throw new Error(`invalid package "${p.name}"`);
  const at = p.version ? `@${p.version}` : "";
  if (p.manager === "npm") return { install: `npm install -g ${p.name}${at}`, uninstall: `npm uninstall -g ${p.name}`, upgrade: `npm update -g ${p.name}`, purge: "" }[op];
  const cask = p.cask ? " --cask" : "";
  return { install: `brew install${cask} ${p.name}`, uninstall: `brew uninstall${cask} ${p.name}`, upgrade: `brew upgrade${cask} ${p.name}`, purge: `brew uninstall --cask --zap ${p.name}` }[op];
}

function opPreview(req: OpRequest): OpPreview {
  const m = managers.find((m) => m.id === req.package.manager);
  if (!m) throw new Error(`unknown package manager "${req.package.manager}"`);
  if (!m.supports.includes(req.op)) throw new Error(`${m.display_name} cannot ${req.op} packages`);
  const removing = req.op === "uninstall" || req.op === "purge";
  if (removing && ["npm", "protected"].includes(req.package.name))
    return { command_line: "", needs_elevation: false, protected_reason: `${req.package.name} is needed by ${m.id} itself` };
  return { command_line: opCommand(req), needs_elevation: false, protected_reason: null };
}

function runOp(req: OpRequest): string {
  const pv = opPreview(req);
  if (pv.protected_reason) throw new Error(pv.protected_reason);
  const id = `op-mock-${++opSeq}`;
  const name = req.package.name;
  const lines: [string, "stdout" | "stderr"][] = [
    [`> ${pv.command_line}`, "stdout"],
    [`resolving ${name}...`, "stdout"],
    ["npm warn deprecated inflight@1.0.6: not supported", "stderr"],
    [`fetching ${name} (${(rand() * 900 + 100).toFixed(0)} kB)`, "stdout"],
    [`${req.op === "uninstall" || req.op === "purge" ? "removed" : "added"} 1 package in 2s`, "stdout"],
  ];
  const fail = name === "fail-me";
  if (fail) lines.splice(3, 2, ["npm error 404 Not Found - GET https://registry.npmjs.org/fail-me", "stderr"]);
  const t0 = Date.now();
  let i = 0;
  let timer = 0;
  const finish = (outcome: OpRecord["outcome"], exit_code: number | null, error: string | null) => {
    running.delete(id);
    const duration_ms = Date.now() - t0;
    const rec: OpRecord = { id, op: req.op, package: req.package, command_line: pv.command_line, outcome, exit_code, duration_ms, started_at: Math.floor(t0 / 1000), error };
    history = [rec, ...history];
    if (outcome === "succeeded") applyOp(req);
    emit("op://done", { id, exit_code, duration_ms, cancelled: outcome === "cancelled", timed_out: outcome === "timed_out", error });
  };
  const tick = () => {
    if (i < lines.length) {
      const [text, stream] = lines[i++];
      emit("op://line", { id, stream, text });
      timer = window.setTimeout(tick, 350 + rand() * 400);
    } else if (fail) finish("failed", 1, lines[lines.length - 1][0]);
    else finish("succeeded", 0, null);
  };
  running.set(id, () => {
    clearTimeout(timer);
    finish("cancelled", null, null);
  });
  timer = window.setTimeout(tick, 150);
  return id;
}

function applyOp({ op, package: p }: OpRequest) {
  const same = (x: InstalledPackage) => x.manager === p.manager && x.name === p.name;
  if (op === "uninstall" || op === "purge") installed = installed.filter((x) => !same(x));
  else if (op === "upgrade") installed = installed.map((x) => (same(x) && x.latest ? { ...x, version: x.latest, latest: null } : x));
  else if (!installed.some(same))
    installed = [...installed, { manager: p.manager, name: p.name, version: p.version ?? "1.0.0", latest: null, size: 2e6, path: null }];
}

function outdatedList(manager?: string): OutdatedPackage[] {
  return installed
    .filter((x) => x.latest && x.version && (!manager || x.manager === manager))
    .map((x) => ({ manager: x.manager, name: x.name, current: x.version!, latest: x.latest! }));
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
    case "list_managers":
      return managers;
    case "list_packages":
      return installed.filter((x) => x.manager === args.manager);
    case "list_outdated":
      return outdatedList(args.manager as string | undefined);
    case "search_packages": {
      const q = String(args.query);
      return ["", "-cli", "-utils"].map((suffix, i) => ({ name: `${q}${suffix}`, version: `${i + 1}.0.0`, description: `Mock result for ${q}` }));
    }
    case "preview_operation":
      return opPreview(args.op as OpRequest);
    case "run_operation":
      return runOp(args.op as OpRequest);
    case "cancel_operation": {
      const cancel = running.get(args.id as string);
      cancel?.();
      return !!cancel;
    }
    case "operation_history":
      return history;
    default:
      throw new Error(`mock: unknown command ${cmd}`);
  }
}

export async function listen(event: string, cb: Handler): Promise<() => void> {
  if (!listeners.has(event)) listeners.set(event, new Set());
  listeners.get(event)!.add(cb);
  return () => listeners.get(event)?.delete(cb);
}
