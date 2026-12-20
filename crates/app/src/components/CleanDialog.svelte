<script lang="ts">
  // Clean flow as a centered modal: plan_clean preview -> choose Trash/Permanent (permanent needs an
  // extra confirm) -> execute_clean -> result summary -> refresh the store.
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import Trash from "@lucide/svelte/icons/trash";
  import TriangleAlert from "@lucide/svelte/icons/triangle-exclamation-point";
  import { untrack } from "svelte";
  import { executeClean, onCleanProgress, planClean, type CleanPlan, type CleanProgress, type CleanReport } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { bytes } from "../lib/format";
  import ProviderIcon from "./ProviderIcon.svelte";

  let { paths, onclose }: { paths: string[]; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let plan = $state<CleanPlan | null>(null);
  let permanent = $state(store.settings?.delete_mode === "permanent");
  let confirmed = $state(false);
  let running = $state(false);
  let report = $state<CleanReport | null>(null);
  let progress = $state<CleanProgress | null>(null);
  let startedAt = 0;
  let elapsed = $state(0);
  const pct = $derived(
    progress?.total_bytes ? Math.min(100, Math.round((progress.freed_bytes / progress.total_bytes) * 100)) : 0,
  );
  const files = (n: number) => `${n.toLocaleString()} file${n === 1 ? "" : "s"}`;
  const secs = (ms: number) => (ms < 60_000 ? `${Math.round(ms / 1000)}s` : `${Math.floor(ms / 60_000)}m ${Math.round((ms % 60_000) / 1000)}s`);
  let error = $state<string | null>(null);
  // Render at most this many rows per list; a 100k-item selection would freeze the sheet.
  const CAP = 200;
  const plural = (n: number) => `${n.toLocaleString()} item${n === 1 ? "" : "s"}`;

  $effect(() => {
    dialog.showModal();
    // The plan's items do not depend on the mode; toggling it must not re-plan.
    planClean(paths, untrack(() => permanent)).then(
      (p) => (plan = p),
      (e) => (error = String(e)),
    );
  });

  function setMode(p: boolean) {
    permanent = p;
    confirmed = false;
  }

  async function run() {
    running = true;
    error = null;
    progress = null;
    startedAt = performance.now();
    const timer = setInterval(() => (elapsed = performance.now() - startedAt), 500);
    const unlisten = await onCleanProgress((p) => (progress = p));
    try {
      report = await executeClean(paths, permanent);
      // Freeze the time now: refreshing the store below can take seconds.
      clearInterval(timer);
      elapsed = performance.now() - startedAt;
      await store.removed(report.cleaned);
    } catch (e) {
      error = String(e);
    } finally {
      unlisten();
      clearInterval(timer);
      running = false;
    }
  }

  function close() {
    if (!running) onclose();
  }
</script>

<dialog
  bind:this={dialog}
  class="sheet glass"
  aria-labelledby="clean-title"
  oncancel={(e) => {
    e.preventDefault();
    close();
  }}
>
  {#if report}
    <div class="head">
      <span class="badge ok"><CircleCheck size={22} /></span>
      <div>
        <h1 id="clean-title">Clean finished</h1>
        <p class="muted">
          Freed <strong class="fg num">{bytes(report.freed_bytes)}</strong> from {plural(report.cleaned.length)}{permanent
            ? ""
            : ", moved to the Trash"}.
        </p>
        <p class="secondary num summary">
          {report.files ? `${files(report.files)} ${permanent ? "deleted" : "moved"} · ` : ""}{secs(elapsed)}
        </p>
      </div>
    </div>
    {#if report.failed.length}
      <h2 class="error sub">{report.failed.length} failed</h2>
      <ul class="list">
        {#each report.failed.slice(0, CAP) as f}
          <li class="fail">
            <span class="truncate" title={f.path}>{f.path}</span>
            <span class="error secondary truncate" title={f.error}>{f.error}</span>
          </li>
        {/each}
        {#if report.failed.length > CAP}<li class="secondary">and {(report.failed.length - CAP).toLocaleString()} more</li>{/if}
      </ul>
    {/if}
    <footer><button class="primary" onclick={onclose}>Done</button></footer>
  {:else}
    <div class="head">
      <span class="badge" class:warn={permanent}>
        {#if permanent}<TriangleAlert size={22} />{:else}<Trash size={22} />{/if}
      </span>
      <div>
        <h1 id="clean-title">Clean {plural(plan?.items.length ?? paths.length)}?</h1>
        {#if plan}
          <p class="muted">
            This frees <strong class="fg num">{bytes(plan.total_bytes)}</strong>{permanent
              ? " permanently."
              : ". Items go to the Trash and can be restored."}
          </p>
        {:else if !error}
          <p class="muted">Preparing preview…</p>
        {/if}
      </div>
    </div>

    {#if !plan && !error}
      <ul class="list" aria-busy="true">
        {#each { length: Math.min(paths.length, 4) } as _}
          <li><span class="skeleton" style="height: 12px"></span></li>
        {/each}
      </ul>
    {:else if plan}
      <ul class="list">
        {#each plan.items.slice(0, CAP) as a (a.path)}
          <li>
            <ProviderIcon provider={a.provider} size={18} />
            <span class="what">
              <span class="truncate">{a.name}</span>
              <span class="secondary truncate" title={a.path}>{a.path}</span>
            </span>
            <span class="num">{bytes(a.size)}</span>
          </li>
        {/each}
        {#if plan.items.length > CAP}<li class="secondary">and {(plan.items.length - CAP).toLocaleString()} more</li>{/if}
      </ul>
      {#if plan.review_count}
        <div class="notice" role="note">
          <TriangleAlert size={16} />
          <span
            >{plural(plan.review_count)} ({bytes(plan.review_bytes)}) {plan.review_count === 1 ? "needs" : "need"} a
            review: slow to restore or possibly in use.</span
          >
        </div>
      {/if}
      {#if plan.refused.length}
        <p class="secondary">
          {plan.refused.length} selected path{plan.refused.length === 1 ? " is" : "s are"} kept and will be skipped:
        </p>
        <ul class="list">
          {#each plan.refused.slice(0, CAP) as f (f.path)}
            <li class="fail">
              <span class="truncate" title={f.path}>{f.path}</span>
              <span class="keep secondary truncate" title={f.error}>{f.error.replace(/^kept: /, "")}</span>
            </li>
          {/each}
          {#if plan.refused.length > CAP}<li class="secondary">and {(plan.refused.length - CAP).toLocaleString()} more</li>{/if}
        </ul>
      {/if}

      <div class="mode">
        <span id="mode-label" class="muted">Delete mode</span>
        <div class="segmented" role="radiogroup" aria-labelledby="mode-label">
          <button role="radio" aria-checked={!permanent} disabled={running} onclick={() => setMode(false)}>
            Move to Trash
          </button>
          <button role="radio" aria-checked={permanent} disabled={running} onclick={() => setMode(true)}>
            Delete Permanently
          </button>
        </div>
      </div>
      {#if permanent}
        <div class="warning" role="alert">
          <TriangleAlert size={16} />
          <label>
            <input type="checkbox" bind:checked={confirmed} disabled={running} />
            I understand these files cannot be recovered.
          </label>
        </div>
      {/if}
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if running}
      <div class="progress" role="status" aria-live="polite">
        <div
          class="track"
          class:determinate={!!progress?.freed_bytes}
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={progress?.freed_bytes ? pct : undefined}
          aria-label="Clean progress"
        >
          <span style:width={progress?.freed_bytes ? `${pct}%` : undefined}></span>
        </div>
        {#if progress}
          <div class="stats num">
            <span>Item {progress.item.toLocaleString()} of {progress.items.toLocaleString()}</span>
            <span>{files(progress.files)} {permanent ? "deleted" : "moved"}</span>
            <span>{bytes(progress.freed_bytes)} of {bytes(progress.total_bytes)}</span>
            <span class="secondary">{secs(elapsed)}</span>
          </div>
          <span class="secondary truncate current" title={progress.path}>{progress.path}</span>
        {:else}
          <span class="secondary">Starting…</span>
        {/if}
      </div>
    {/if}
    <footer>
      <button onclick={close} disabled={running}>Cancel</button>
      <button
        class={permanent ? "danger" : "primary"}
        onclick={run}
        disabled={!plan?.items.length || running || (permanent && !confirmed)}
      >
        {#if running}<LoaderCircle size={15} class="spin" />{/if}
        {permanent ? "Delete Permanently" : "Move to Trash"}
      </button>
    </footer>
  {/if}
</dialog>

<style>
  /* Centered modal. */
  .sheet {
    width: min(560px, calc(100vw - 48px));
    max-height: calc(100vh - 48px);
    margin: auto;
    padding: 20px;
    border: 0;
    border-radius: var(--r-panel);
    color: var(--fg);
    background: var(--glass-bg-strong);
    box-shadow:
      0 0 0 0.5px var(--glass-border),
      var(--shadow-lg);
    animation: sheet-in var(--t-med) var(--ease);
    overflow: auto;
  }
  .sheet::backdrop {
    background: light-dark(rgb(0 0 0 / 18%), rgb(0 0 0 / 40%));
    animation: fade var(--t-med) var(--ease);
  }
  @keyframes sheet-in {
    from {
      opacity: 0;
      transform: scale(0.96);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet,
    .sheet::backdrop {
      animation: none;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  .head {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    margin-bottom: 14px;
  }
  h1 {
    font-size: 15px;
    margin-bottom: 2px;
  }
  .fg {
    color: var(--fg);
  }
  .badge {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 11px;
    flex: none;
    color: var(--accent-text);
    background: var(--accent-soft);
  }
  .badge.warn {
    color: var(--danger);
    background: var(--danger-soft);
  }
  .badge.ok {
    color: var(--success);
    background: color-mix(in srgb, var(--success) 14%, transparent);
  }
  .summary {
    text-align: left;
    margin-top: 2px;
  }
  .sub {
    font-size: 12px;
    margin: 4px 0 6px;
  }
  .list {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    max-height: 240px;
    overflow: auto;
    border-radius: var(--r-control);
    background: var(--bg-content);
    box-shadow: 0 0 0 0.5px var(--separator);
  }
  .list li {
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr) auto;
    align-items: center;
    gap: 10px;
    padding: 6px 12px;
    border-top: 0.5px solid var(--separator);
  }
  .list li:first-child {
    border-top: 0;
  }
  .list li.fail {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  }
  .what {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .mode {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 14px;
  }
  .warning {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 10px;
    padding: 8px 12px;
    border-radius: var(--r-control);
    color: var(--danger);
    background: var(--danger-soft);
  }
  .notice {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin-bottom: 10px;
    padding: 8px 12px;
    border-radius: var(--r-control);
    color: var(--review-text);
    background: color-mix(in srgb, var(--review-text) 14%, transparent);
  }
  .notice :global(svg) {
    flex: none;
    margin-top: 1px;
  }
  .keep {
    color: var(--keep-text);
  }
  .warning label {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .warning input {
    accent-color: var(--danger-fill);
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 14px;
  }
  .track {
    height: 4px;
    border-radius: 2px;
    background: var(--bg-active);
    overflow: hidden;
  }
  .track span {
    display: block;
    width: 35%;
    height: 100%;
    border-radius: 2px;
    background: var(--accent);
    animation: slide 1.2s var(--ease) infinite;
  }
  .track.determinate span {
    animation: none;
    transition: width 200ms var(--ease);
  }
  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    font-size: 12px;
  }
  .current {
    font-size: 11px;
    font-family: var(--font-mono, ui-monospace, monospace);
  }
  @keyframes slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(300%);
    }
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 18px;
  }
  footer button {
    min-width: 88px;
  }
</style>
