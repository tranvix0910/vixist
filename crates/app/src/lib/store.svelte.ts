// App-wide state: artifacts from list_global + scans, scan progress, selection and settings.

import { SvelteMap, SvelteSet } from "svelte/reactivity";
import * as api from "./api";
import type {
  Artifact,
  ManagerInfo,
  Operation,
  OpLine,
  OpRecord,
  ScanProgress,
  ScanSummary,
  Settings,
  UsageHistory,
  UsageRange,
} from "./api";

export const views = ["Overview", "Projects", "Global & caches", "Packages", "Treemap", "Settings"] as const;
export type View = (typeof views)[number];

/** A package operation the user confirmed, until its op://done arrives. */
export interface Job {
  op: Operation;
  command_line: string;
  running: boolean;
}

class Store {
  view = $state<View>("Overview");
  global = $state.raw<Artifact[]>([]);
  projects = $state.raw<Artifact[]>([]);
  all = $derived([...this.global, ...this.projects]);
  scanning = $state(false);
  progress = $state<ScanProgress | null>(null);
  summary = $state<ScanSummary | null>(null);
  settings = $state<Settings | null>(null);
  error = $state<string | null>(null);
  /** Selected artifact paths, shared by every view and the clean flow. */
  selected = new SvelteSet<string>();
  /** Paths shown in the clean sheet, or null when it is closed. */
  cleaning = $state<string[] | null>(null);
  /** True until settings and the cached project list have loaded. */
  loading = $state(true);
  /** True while list_global runs; it can take many seconds. */
  loadingGlobal = $state(false);
  /** When the shown global list was listed (unix seconds); null until one is known. */
  globalAt = $state<number | null>(null);
  /** Disk usage history for the Overview chart; null until loaded. */
  usage = $state.raw<UsageHistory | null>(null);
  usageRange = $state<UsageRange>("30d");
  /** Size and free space of the home disk; null when unknown (the disk map is hidden). */
  disk = $state.raw<{ total: number; free: number } | null>(null);

  /** Package managers from list_managers; null until loaded. */
  managers = $state.raw<ManagerInfo[] | null>(null);
  /** True when list_managers failed; the Packages view offers a retry. */
  managersFailed = $state(false);
  /** Manager shown in the Packages view. */
  manager = $state("");
  /** Queued and running package operations by id. */
  jobs = new SvelteMap<string, Job>();
  /** Bumped when an operation finishes so package lists reload. */
  revision = $state(0);
  /** Finished operations, newest first; null until operation_history loaded. */
  history = $state.raw<OpRecord[] | null>(null);
  activityOpen = $state(false);
  /** Last finished operation, shown as a toast. */
  toast = $state<OpRecord | null>(null);
  /** Output lines of queued and running jobs. Read `logTick` to react to new lines. */
  logs = new Map<string, OpLine[]>();
  logTick = $state(0);
  #logFrame = 0;
  #toastTimer = 0;

  // Found events can arrive by the thousand; batch them into one array update per frame.
  #buffer: Artifact[] = [];
  #frame = 0;

  async init() {
    await Promise.all([
      api.onFound((a) => {
        this.#buffer.push(a);
        this.#frame ||= requestAnimationFrame(() => this.#flush());
      }),
      api.onProgress((p) => (this.progress = p)),
      api.onDone((s) => {
        this.#flush();
        this.summary = s;
        this.scanning = false;
        // The backend stored a snapshot before scan://done.
        void this.loadUsage();
      }),
      api.onOpStarted((id) => {
        const j = this.jobs.get(id);
        if (j) this.jobs.set(id, { ...j, running: true });
      }),
      api.onOpLine((l) => {
        const log = this.logs.get(l.id);
        if (!log) return;
        // shortcut: keeps the last 5000 lines per job, enough for any install log we have seen.
        if (log.push(l) > 5000) log.shift();
        // Output can arrive in bursts; repaint once per frame.
        this.#logFrame ||= requestAnimationFrame(() => {
          this.#logFrame = 0;
          this.logTick++;
        });
      }),
      api.onOpDone((r) => this.#opDone(r)),
    ]);
    // Independent loads: the global listing can take many seconds, and a settings
    // failure must not hide the artifact lists.
    // Show the stored global listing first while a fresh one runs in the background.
    const global = this.#loadGlobal();
    await Promise.all([
      this.#try(async () => (this.settings = await api.getSettings())),
      this.#try(async () => (this.projects = await api.getCached())),
      this.#try(async () => {
        const c = await api.getCachedGlobal();
        // The refresh may already have finished; never overwrite fresh rows with old ones.
        if (c && this.globalAt == null) [this.global, this.globalAt] = [c.artifacts, c.listed_at];
      }),
    ]);
    this.loading = false;
    void this.loadUsage();
    void this.#loadDisk();
    await global;
  }

  async #loadGlobal() {
    this.loadingGlobal = true;
    try {
      await this.#try(async () => {
        this.global = await api.listGlobal();
        this.globalAt = Math.floor(Date.now() / 1000);
      });
    } finally {
      this.loadingGlobal = false;
    }
    // list_global stored a snapshot; a clean is always followed by this reload too.
    void this.#loadDisk();
    await this.loadUsage();
  }

  async #loadDisk() {
    this.disk = await api.diskSpace().catch(() => null);
  }

  async loadUsage(range = this.usageRange) {
    this.usageRange = range;
    await this.#try(async () => {
      const h = await api.usageHistory(range);
      // A slower request for an older range must not replace the one the user picked last.
      if (h.range === this.usageRange) this.usage = h;
    });
  }

  async scan() {
    if (this.scanning) return;
    this.scanning = true;
    this.progress = null;
    this.summary = null;
    this.projects = [];
    await this.#try(() => api.startScan());
    // Keep a start_scan error visible: #try clears `error` when it starts.
    if (!this.error) await this.#loadGlobal();
  }

  /** Drop cleaned paths locally and reload global artifacts. */
  async removed(paths: string[]) {
    const gone = new Set(paths);
    this.projects = this.projects.filter((a) => !gone.has(a.path));
    this.global = this.global.filter((a) => !gone.has(a.path));
    paths.forEach((p) => this.selected.delete(p));
    await this.#loadGlobal();
  }

  async loadManagers() {
    this.managersFailed = false;
    await this.#try(async () => {
      try {
        this.managers = (await api.listManagers()).filter((m) => m.available);
      } catch (e) {
        this.managersFailed = true;
        throw e;
      }
      if (!this.managers.some((m) => m.id === this.manager)) this.manager = this.managers[0]?.id ?? "";
    });
  }

  /** Queue confirmed operations; `lines` are their previewed command lines. */
  async run(ops: Operation[], lines: string[]) {
    ops.forEach((op, i) => {
      this.jobs.set(op.id, { op, command_line: lines[i], running: false });
      this.logs.set(op.id, []);
    });
    for (const op of ops) {
      try {
        await api.runOperation(op);
      } catch (e) {
        this.jobs.delete(op.id);
        this.logs.delete(op.id);
        this.error = String(e);
      }
    }
  }

  /** Job for `manager:name`, if one is queued or running. */
  jobFor(manager: string, name: string): Job | undefined {
    for (const j of this.jobs.values()) if (j.op.package.manager === manager && j.op.package.name === name) return j;
  }

  async loadHistory() {
    await this.#try(async () => (this.history = await api.operationHistory()));
  }

  async cancel(id: string) {
    await this.#try(() => api.cancelOperation(id));
  }

  #opDone(r: OpRecord) {
    if (!this.jobs.delete(r.id)) return;
    this.logs.delete(r.id);
    this.history = [r, ...(this.history ?? []).filter((h) => h.id !== r.id)];
    this.toast = r;
    clearTimeout(this.#toastTimer);
    this.#toastTimer = window.setTimeout(() => (this.toast = null), 6000);
    this.revision++;
    // The backend rescanned this manager's provider; refresh the artifact lists too.
    if (r.outcome === "succeeded") void this.#loadGlobal();
  }

  #flush() {
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    if (!this.#buffer.length) return;
    this.projects = this.projects.concat(this.#buffer);
    this.#buffer = [];
  }

  async #try(f: () => Promise<unknown>) {
    try {
      this.error = null;
      await f();
    } catch (e) {
      this.error = String(e);
      this.scanning = false;
    }
  }
}

export const store = new Store();
