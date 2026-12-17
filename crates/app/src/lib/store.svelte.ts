// App-wide state: artifacts from list_global + scans, scan progress, selection and settings.

import { SvelteSet } from "svelte/reactivity";
import * as api from "./api";
import type { Artifact, ScanProgress, ScanSummary, Settings } from "./api";

export const views = ["Overview", "Projects", "Global & caches", "Treemap", "Settings"] as const;
export type View = (typeof views)[number];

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
      }),
    ]);
    // Independent loads: the global listing can take many seconds, and a settings
    // failure must not hide the artifact lists.
    const global = this.#loadGlobal();
    await Promise.all([
      this.#try(async () => (this.settings = await api.getSettings())),
      this.#try(async () => (this.projects = await api.getCached())),
    ]);
    this.loading = false;
    await global;
  }

  async #loadGlobal() {
    this.loadingGlobal = true;
    try {
      await this.#try(async () => (this.global = await api.listGlobal()));
    } finally {
      this.loadingGlobal = false;
    }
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
