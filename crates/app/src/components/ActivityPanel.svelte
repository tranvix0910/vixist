<script lang="ts">
  // Activity panel: queued and running package operations with a live log and Cancel, then the
  // operation history. Glass panel anchored under the toolbar; Escape closes it.
  import CircleCheck from "@lucide/svelte/icons/circle-check";
  import CircleSlash from "@lucide/svelte/icons/circle-slash";
  import CircleX from "@lucide/svelte/icons/circle-x";
  import Clock from "@lucide/svelte/icons/clock";
  import LoaderCircle from "@lucide/svelte/icons/loader-circle";
  import X from "@lucide/svelte/icons/x";
  import { onMount } from "svelte";
  import type { Outcome } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import ActivityLog from "./ActivityLog.svelte";

  let el: HTMLElement;
  const jobs = $derived([...store.jobs.values()].sort((a, b) => Number(b.running) - Number(a.running)));

  const OUTCOME: Record<Outcome, { label: string; icon: typeof CircleCheck; cls: string }> = {
    succeeded: { label: "Succeeded", icon: CircleCheck, cls: "ok" },
    failed: { label: "Failed", icon: CircleX, cls: "bad" },
    cancelled: { label: "Cancelled", icon: CircleSlash, cls: "muted" },
    timed_out: { label: "Timed out", icon: Clock, cls: "bad" },
  };
  const VERB = { install: "Install", uninstall: "Uninstall", upgrade: "Update", purge: "Purge" };

  const duration = (ms: number) =>
    ms < 1000 ? `${ms} ms` : ms < 60_000 ? `${(ms / 1000).toFixed(1)} s` : `${Math.round(ms / 60_000)} min`;
  const when = (unix: number) =>
    new Date(unix * 1000).toLocaleString(undefined, { month: "short", day: "numeric", hour: "numeric", minute: "2-digit" });

  onMount(() => {
    store.loadHistory();
    const opener = document.activeElement as HTMLElement | null;
    el.focus();
    return () => opener?.focus?.();
  });
</script>

<div
  bind:this={el}
  id="activity-panel"
  class="panel glass"
  role="dialog"
  aria-label="Activity"
  tabindex="-1"
  onkeydown={(e) => e.key === "Escape" && (store.activityOpen = false)}
>
  <header>
    <h2>Activity</h2>
    <button class="plain icon" aria-label="Close activity" onclick={() => (store.activityOpen = false)}><X size={15} /></button>
  </header>

  <div class="body">
    {#if jobs.length}
      <section aria-label="In progress">
        {#each jobs as j (j.op.id)}
          <article class="job">
            <div class="job-head">
              {#if j.running}<LoaderCircle size={15} class="spin" />{:else}<Clock size={15} />{/if}
              <div class="what">
                <span class="truncate"><strong>{VERB[j.op.op]} {j.op.package.name}</strong></span>
                <span class="secondary">{j.running ? "Running" : "Queued"} · {j.op.package.manager}</span>
              </div>
              <button aria-label="Cancel {VERB[j.op.op]} {j.op.package.name}" onclick={() => store.cancel(j.op.id)}>Cancel</button>
            </div>
            <code class="cmd truncate" title={j.command_line}>{j.command_line}</code>
            {#if j.running}<ActivityLog id={j.op.id} />{/if}
          </article>
        {/each}
      </section>
    {/if}

    <section aria-labelledby="hist-title">
      <h3 id="hist-title">History</h3>
      {#if store.history === null}
        <p class="secondary pad">Loading…</p>
      {:else if !store.history.length}
        <p class="secondary pad">No operations yet.</p>
      {:else}
        <ul class="hist">
          {#each store.history as r (r.id)}
            {@const o = OUTCOME[r.outcome]}
            <li>
              <span class="st {o.cls}" title={o.label}><o.icon size={15} /><span class="sr-only">{o.label}</span></span>
              <div class="what">
                <span class="truncate">{VERB[r.op]} {r.package.name}</span>
                <code class="secondary truncate" title={r.command_line}>{r.command_line}</code>
                {#if r.error && o.cls === "bad"}<span class="secondary bad truncate" title={r.error}>{r.error}</span>{/if}
              </div>
              <div class="meta secondary num">
                {#if r.exit_code !== null}<span>exit {r.exit_code}</span>{/if}
                <span>{duration(r.duration_ms)} · {when(r.started_at)}</span>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  </div>
</div>

<style>
  .panel {
    position: absolute;
    top: calc(var(--toolbar-h) + 6px);
    right: 12px;
    z-index: 30;
    display: flex;
    flex-direction: column;
    width: min(440px, calc(100% - 24px));
    max-height: calc(100% - var(--toolbar-h) - 18px);
    border-radius: var(--r-panel);
    background: var(--glass-bg-strong);
    box-shadow:
      inset 0 1px 0 var(--glass-highlight),
      0 0 0 0.5px var(--glass-border),
      var(--shadow-lg);
    animation: pop var(--t-med) var(--ease);
    outline: none;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(-6px) scale(0.98);
    }
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 10px 6px 16px;
  }
  h2 {
    font-size: 13px;
  }
  h3 {
    padding: 8px 16px 4px;
    font-size: 11px;
    color: var(--fg-tertiary);
  }
  .body {
    overflow-y: auto;
    padding-bottom: 8px;
  }
  .pad {
    padding: 4px 16px 8px;
  }
  .job {
    margin: 0 10px 8px;
    padding: 10px;
    border-radius: var(--r-card);
    background: var(--bg-content);
    box-shadow: 0 0 0 0.5px var(--separator);
  }
  .job-head {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--fg-secondary);
  }
  .job-head button {
    height: 24px;
    border-radius: var(--r-capsule);
  }
  .what {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
    color: var(--fg);
  }
  .cmd {
    display: block;
    margin-top: 6px;
    color: var(--fg-secondary);
  }
  .hist {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .hist li {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 7px 16px;
    border-top: 0.5px solid var(--separator);
  }
  .hist li:first-child {
    border-top: 0;
  }
  .st {
    display: grid;
    place-items: center;
    padding-top: 1px;
  }
  .ok {
    color: var(--success);
  }
  .bad {
    color: var(--danger);
  }
  .meta {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
  }
</style>
