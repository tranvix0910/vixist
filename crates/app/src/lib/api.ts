// Typed contract between the frontend and the Tauri commands in src-tauri.
// Types mirror the serde JSON of vixist-core; keep both sides in sync.

import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen, type UnlistenFn } from "@tauri-apps/api/event";

/** True inside the Tauri webview. Outside it (plain `npm run dev`) a dev-only mock answers commands. */
export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const mock = import.meta.env.DEV && !isTauri ? import("./mock") : null;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return mock ? ((await mock).invoke(cmd, args) as Promise<T>) : tauriInvoke<T>(cmd, args);
}

async function listen<T>(event: string, cb: (e: { payload: T }) => void): Promise<UnlistenFn> {
  return mock ? (await mock).listen(event, cb as (e: { payload: unknown }) => void) : tauriListen<T>(event, cb);
}

export type Scope = { type: "global" } | { type: "cache" } | { type: "project"; path: string };

export type ArtifactKind =
  | "package"
  | "dependencies"
  | "cache"
  | "build_output"
  | "toolchain"
  | "other";

export interface Artifact {
  provider: string;
  name: string;
  version: string | null;
  path: string;
  scope: Scope;
  kind: ArtifactKind;
  /** On-disk bytes, hardlinks counted once. */
  size: number;
  /** Unix seconds. */
  last_used: number | null;
  stale: boolean;
}

export interface ScanProgress {
  dirs_seen: number;
  bytes: number;
}

export interface ScanSummary {
  artifacts: number;
  bytes: number;
  dirs_seen: number;
  elapsed_ms: number;
  errors: number;
}

export interface CleanPlan {
  items: Artifact[];
  total_bytes: number;
  dry_run: boolean;
  permanent: boolean;
  /** Requested paths that will not be touched, with the reason. */
  refused: CleanFailure[];
}

export interface CleanFailure {
  path: string;
  error: string;
}

export interface CleanReport {
  cleaned: string[];
  failed: CleanFailure[];
  freed_bytes: number;
  dry_run: boolean;
}

export type DeleteMode = "trash" | "permanent";
export type Theme = "system" | "light" | "dark";

export interface Settings {
  scan_roots: string[];
  ignore: string[];
  stale_days: number;
  delete_mode: DeleteMode;
  theme: Theme;
}

export const EVENTS = {
  found: "scan://found",
  progress: "scan://progress",
  done: "scan://done",
} as const;

/** Start a scan; results stream through the scan:// events. Uses settings roots when omitted. */
export const startScan = (roots?: string[]) => invoke<void>("start_scan", { roots });
export const listGlobal = () => invoke<Artifact[]>("list_global");
export const getCached = () => invoke<Artifact[]>("get_cached");
export const planClean = (paths: string[], permanent: boolean) =>
  invoke<CleanPlan>("plan_clean", { paths, permanent });
export const executeClean = (paths: string[], permanent: boolean) =>
  invoke<CleanReport>("execute_clean", { paths, permanent });
export const getSettings = () => invoke<Settings>("get_settings");
export const saveSettings = (settings: Settings) => invoke<void>("save_settings", { settings });
export const checkFullDiskAccess = () => invoke<boolean>("check_full_disk_access");
export const revealPath = (path: string) => invoke<void>("reveal_path", { path });

export const onFound = (cb: (a: Artifact) => void): Promise<UnlistenFn> =>
  listen<Artifact>(EVENTS.found, (e) => cb(e.payload));
export const onProgress = (cb: (p: ScanProgress) => void): Promise<UnlistenFn> =>
  listen<ScanProgress>(EVENTS.progress, (e) => cb(e.payload));
export const onDone = (cb: (s: ScanSummary) => void): Promise<UnlistenFn> =>
  listen<ScanSummary>(EVENTS.done, (e) => cb(e.payload));

// ---------- Package management (M6) ----------
// Mirrors src-tauri/src/packages.rs and vixist-core package.rs and job.rs.

export type OpKind = "install" | "uninstall" | "upgrade" | "purge";

export interface PackageRef {
  manager: string;
  name: string;
  version?: string | null;
  cask?: boolean;
}

export interface ManagerInfo {
  id: string;
  display_name: string;
  available: boolean;
  /** Operations this manager supports. */
  ops: OpKind[];
  /** Chocolatey: operations run elevated through UAC. */
  needs_elevation: boolean;
}

export interface InstalledPackage {
  manager: string;
  name: string;
  version: string | null;
  latest: string | null;
  size: number;
  path: string | null;
  /** Homebrew cask; only casks can be purged. */
  cask: boolean;
}

/** One row of list_outdated. */
export interface Outdated {
  manager: string;
  name: string;
  current: string;
  latest: string;
}

export interface SearchHit {
  name: string;
  version: string | null;
  description: string | null;
  /** Homebrew cask; install it with `cask: true`. */
  cask: boolean;
}

export interface Operation {
  id: string;
  op: OpKind;
  package: PackageRef;
}

export type Stream = "stdout" | "stderr";
export type Outcome = "succeeded" | "failed" | "cancelled" | "timed_out";

export interface OpRecord {
  id: string;
  op: OpKind;
  package: PackageRef;
  command_line: string;
  outcome: Outcome;
  exit_code: number | null;
  duration_ms: number;
  /** Unix seconds. */
  started_at: number;
  error: string | null;
}

export interface OpLine {
  id: string;
  stream: Stream;
  line: string;
}

export const OP_EVENTS = { started: "op://started", line: "op://line", done: "op://done" } as const;

export const listManagers = () => invoke<ManagerInfo[]>("list_managers");
export const listPackages = (manager: string) => invoke<InstalledPackage[]>("list_packages", { manager });
export const listOutdated = (manager?: string) => invoke<Outdated[]>("list_outdated", { manager });
export const searchPackages = (manager: string, query: string) =>
  invoke<SearchHit[]>("search_packages", { manager, query });
/** Exact command line `op` will run (display only). Fails with the reason when the name is
 * invalid, the operation unsupported or the package protected. */
export const previewOperation = (op: Operation) => invoke<string>("preview_operation", { op });
/** Queue `op`; output streams through the op:// events, keyed by `op.id`. */
export const runOperation = (op: Operation) => invoke<void>("run_operation", { op });
export const cancelOperation = (id: string) => invoke<boolean>("cancel_operation", { id });
export const operationHistory = () => invoke<OpRecord[]>("operation_history");

export const onOpStarted = (cb: (id: string) => void): Promise<UnlistenFn> =>
  listen<{ id: string }>(OP_EVENTS.started, (e) => cb(e.payload.id));
export const onOpLine = (cb: (l: OpLine) => void): Promise<UnlistenFn> =>
  listen<OpLine>(OP_EVENTS.line, (e) => cb(e.payload));
export const onOpDone = (cb: (r: OpRecord) => void): Promise<UnlistenFn> =>
  listen<OpRecord>(OP_EVENTS.done, (e) => cb(e.payload));
