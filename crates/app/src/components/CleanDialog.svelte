<script lang="ts">
  // Clean flow: plan_clean preview -> choose Trash/Permanent (permanent needs an extra confirm)
  // -> execute_clean -> result summary -> refresh the store.
  import { untrack } from "svelte";
  import { executeClean, planClean, type CleanPlan, type CleanReport } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { bytes } from "../lib/format";

  let { paths, onclose }: { paths: string[]; onclose: () => void } = $props();

  let dialog: HTMLDialogElement;
  let plan = $state<CleanPlan | null>(null);
  let permanent = $state(store.settings?.delete_mode === "permanent");
  let confirmed = $state(false);
  let running = $state(false);
  let report = $state<CleanReport | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    dialog.showModal();
    // The plan's items do not depend on the mode; toggling it must not re-plan.
    planClean(paths, untrack(() => permanent)).then(
      (p) => (plan = p),
      (e) => (error = String(e)),
    );
  });

  async function run() {
    running = true;
    error = null;
    try {
      report = await executeClean(paths, permanent);
      await store.removed(report.cleaned);
    } catch (e) {
      error = String(e);
    } finally {
      running = false;
    }
  }

  function close() {
    if (!running) onclose();
  }
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="clean-title"
  oncancel={(e) => {
    e.preventDefault();
    close();
  }}
>
  {#if report}
    <h1 id="clean-title">Clean finished</h1>
    <p>
      Freed <strong>{bytes(report.freed_bytes)}</strong> from {report.cleaned.length} item{report.cleaned.length === 1 ? "" : "s"}{permanent
        ? ""
        : ", moved to the Trash"}.
    </p>
    {#if report.failed.length}
      <h2 class="error">{report.failed.length} failed</h2>
      <ul class="list">
        {#each report.failed as f}
          <li><span class="truncate" title={f.path}>{f.path}</span><span class="error">{f.error}</span></li>
        {/each}
      </ul>
    {/if}
    <footer><button class="primary" onclick={onclose}>Done</button></footer>
  {:else}
    <h1 id="clean-title">Clean {paths.length} item{paths.length === 1 ? "" : "s"}</h1>
    {#if !plan && !error}
      <p class="muted">Preparing preview...</p>
    {:else if plan}
      <p>This frees <strong>{bytes(plan.total_bytes)}</strong>.</p>
      <ul class="list">
        {#each plan.items as a (a.path)}
          <li>
            <span class="truncate" title={a.path}>{a.path}</span>
            <span class="num">{bytes(a.size)}</span>
          </li>
        {/each}
      </ul>
      {#if plan.refused.length}
        <p class="muted">{plan.refused.length} selected path{plan.refused.length === 1 ? " is" : "s are"} protected and will be skipped:</p>
        <ul class="list">
          {#each plan.refused as f (f.path)}
            <li><span class="truncate" title={f.path}>{f.path}</span><span class="error">{f.error}</span></li>
          {/each}
        </ul>
      {/if}
      <fieldset disabled={running}>
        <legend class="muted">Delete mode</legend>
        <label><input type="radio" bind:group={permanent} value={false} /> Move to Trash (recoverable)</label>
        <label><input type="radio" bind:group={permanent} value={true} /> Delete permanently</label>
        {#if permanent}
          <label class="confirm">
            <input type="checkbox" bind:checked={confirmed} /> I understand these files cannot be recovered.
          </label>
        {/if}
      </fieldset>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if running}<p class="muted" role="status">Cleaning... this can take a while for large folders.</p>{/if}
    <footer>
      <button onclick={close} disabled={running}>Cancel</button>
      <button
        class={permanent ? "danger" : "primary"}
        onclick={run}
        disabled={!plan?.items.length || running || (permanent && !confirmed)}
      >
        {permanent ? "Delete permanently" : "Move to Trash"}
      </button>
    </footer>
  {/if}
</dialog>

<style>
  dialog {
    width: min(640px, 90vw);
    padding: 20px;
    border: 1px solid var(--border);
    border-radius: 10px;
    background: var(--bg);
    color: var(--fg);
    box-shadow: 0 12px 40px rgb(0 0 0 / 25%);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 35%);
  }
  h1 {
    margin-bottom: 8px;
  }
  .list {
    list-style: none;
    margin: 8px 0;
    padding: 0;
    max-height: 240px;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .list li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 12px;
    padding: 4px 8px;
    border-bottom: 1px solid var(--border);
  }
  .list li:last-child {
    border-bottom: 0;
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 4px;
    border: 0;
    margin: 12px 0 0;
    padding: 0;
  }
  legend {
    padding: 0 0 4px;
  }
  .confirm {
    margin-top: 4px;
    color: var(--danger);
  }
  input {
    accent-color: var(--accent);
  }
  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 16px;
  }
</style>
