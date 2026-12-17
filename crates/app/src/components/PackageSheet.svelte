<script lang="ts">
  // Confirmation sheet for package operations: previews the exact command line of every
  // operation, blocks the ones preview_operation refuses (invalid or protected), then queues
  // the rest. Progress shows in the Activity panel.
  import Ban from "@lucide/svelte/icons/ban";
  import Download from "@lucide/svelte/icons/download";
  import PackageMinus from "@lucide/svelte/icons/package-minus";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import ShieldAlert from "@lucide/svelte/icons/shield-alert";
  import TriangleAlert from "@lucide/svelte/icons/triangle-exclamation-point";
  import { previewOperation, type Operation, type OpKind } from "../lib/api";
  import { store } from "../lib/store.svelte";

  let { ops, onclose }: { ops: Operation[]; onclose: () => void } = $props();

  type Row = { op: Operation; line?: string; error?: string };
  let dialog: HTMLDialogElement;
  let rows = $state<Row[] | null>(null);
  let busy = $state(false);

  const VERB: Record<OpKind, string> = {
    install: "Install",
    uninstall: "Uninstall",
    upgrade: "Update",
    purge: "Uninstall and Remove Data",
  };
  const ICON = { install: Download, uninstall: PackageMinus, upgrade: RefreshCw, purge: TriangleAlert };
  const kind = $derived(ops[0].op);
  const Icon = $derived(ICON[kind]);
  const destructive = $derived(kind === "uninstall" || kind === "purge");
  const runnable = $derived(rows?.filter((r) => r.line) ?? []);
  const blocked = $derived(rows?.filter((r) => r.error) ?? []);
  const manager = $derived(store.managers?.find((m) => m.id === ops[0].package.manager));
  const title = $derived.by(() => {
    const what = ops.length === 1 ? ops[0].package.name : `${ops.length} packages`;
    return kind === "purge" ? `Uninstall ${what} and remove its data?` : `${VERB[kind]} ${what}?`;
  });

  $effect(() => {
    dialog.showModal();
    Promise.all(
      ops.map((op) =>
        previewOperation(op).then(
          (line): Row => ({ op, line }),
          (e): Row => ({ op, error: String(e) }),
        ),
      ),
    ).then((r) => (rows = r));
  });

  async function confirm() {
    busy = true;
    await store.run(
      runnable.map((r) => r.op),
      runnable.map((r) => r.line!),
    );
    onclose();
  }
</script>

<dialog
  bind:this={dialog}
  class="sheet glass"
  aria-labelledby="pkg-title"
  oncancel={(e) => {
    e.preventDefault();
    if (!busy) onclose();
  }}
>
  <div class="head">
    <span class="badge" class:warn={destructive}><Icon size={22} /></span>
    <div>
      <h1 id="pkg-title">{title}</h1>
      <p class="muted">
        {#if rows && !runnable.length}
          Nothing can run.
        {:else}
          {manager?.display_name ?? ops[0].package.manager} runs
          {(rows ? runnable.length : ops.length) === 1 ? "this command" : "these commands"}:
        {/if}
      </p>
    </div>
  </div>

  {#if !rows}
    <div class="cmds" aria-busy="true"><span class="skeleton" style="height: 12px; display: block"></span></div>
  {:else}
    {#if runnable.length}
      <ul class="cmds" aria-label="Commands to run">
        {#each runnable as r (r.op.id)}
          <li><code>{r.line}</code></li>
        {/each}
      </ul>
    {/if}
    {#if blocked.length}
      <ul class="blocked" aria-label="Blocked">
        {#each blocked as r (r.op.id)}
          <li role="alert">
            <Ban size={15} />
            <span><strong>{r.op.package.name}</strong> is blocked: {r.error}</span>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}

  {#if kind === "purge" && runnable.length}
    <div class="note danger" role="alert">
      <TriangleAlert size={16} />
      <span>This also deletes the app's settings and data. It cannot be undone.</span>
    </div>
  {/if}
  {#if manager?.needs_elevation && runnable.length}
    <div class="note">
      <ShieldAlert size={16} />
      <span>{manager.display_name} needs administrator rights. Windows will ask for permission.</span>
    </div>
  {/if}

  <footer>
    <button onclick={onclose} disabled={busy}>Cancel</button>
    <button class={destructive ? "danger" : "primary"} onclick={confirm} disabled={!runnable.length || busy}>
      {VERB[kind]}{runnable.length > 1 ? ` ${runnable.length}` : ""}
    </button>
  </footer>
</dialog>

<style>
  .sheet {
    width: min(560px, calc(100vw - 48px));
    max-height: calc(100vh - 40px);
    margin: 0 auto;
    top: 0;
    padding: 20px;
    border: 0;
    border-radius: 0 0 var(--r-panel) var(--r-panel);
    color: var(--fg);
    background: var(--glass-bg-strong);
    box-shadow:
      inset 0 -0.5px 0 var(--glass-border),
      0 0 0 0.5px var(--glass-border),
      var(--shadow-lg);
    animation: sheet-in var(--t-med) var(--ease);
    overflow: auto;
  }
  .sheet::backdrop {
    background: light-dark(rgb(0 0 0 / 18%), rgb(0 0 0 / 40%));
  }
  @keyframes sheet-in {
    from {
      transform: translateY(-100%);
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
    overflow-wrap: anywhere;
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
  ul {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
  }
  .cmds {
    max-height: 220px;
    overflow: auto;
    padding: 8px 12px;
    border-radius: var(--r-control);
    background: var(--bg-content);
    box-shadow: 0 0 0 0.5px var(--separator);
    -webkit-user-select: text;
    user-select: text;
  }
  .cmds li + li {
    margin-top: 4px;
  }
  .cmds code {
    overflow-wrap: anywhere;
  }
  .blocked li,
  .note {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 12px;
    border-radius: var(--r-control);
    background: var(--bg-field);
    color: var(--fg-secondary);
  }
  .blocked li + li {
    margin-top: 4px;
  }
  .blocked :global(svg),
  .note :global(svg) {
    margin-top: 1px;
  }
  .note {
    margin-top: 10px;
  }
  .note.danger {
    color: var(--danger);
    background: var(--danger-soft);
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
