<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { isTauri, saveSettings, type Settings } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import Page from "../components/Page.svelte";
  import PixelIcon from "../components/PixelIcon.svelte";

  // Edit a copy; nothing is persisted until Save.
  let draft = $state<Settings>(structuredClone($state.snapshot(store.settings!)));
  let pattern = $state("");
  let guard = $state("");
  let saved = $state(false);
  const dirty = $derived(JSON.stringify(draft) !== JSON.stringify(store.settings));

  async function addRoot() {
    const dir = isTauri
      ? await open({ directory: true, multiple: false, title: "Add scan root" })
      : prompt("Folder path"); // dev browser mock has no native dialog
    if (dir && !draft.scan_roots.includes(dir)) draft.scan_roots.push(dir);
  }

  function addIgnore(e: SubmitEvent) {
    e.preventDefault();
    const p = pattern.trim();
    if (p && !draft.ignore.includes(p)) draft.ignore.push(p);
    pattern = "";
  }

  function addProtected(e: SubmitEvent) {
    e.preventDefault();
    const p = guard.trim();
    draft.protected_paths ??= [];
    if (p && !draft.protected_paths.includes(p)) draft.protected_paths.push(p);
    guard = "";
  }

  const step = (d: number) => (draft.stale_days = Math.max(1, Math.round((draft.stale_days || 90) + d)));

  async function save() {
    try {
      const s = $state.snapshot(draft);
      s.stale_days = Math.max(1, Math.round(s.stale_days || 90));
      await saveSettings(s);
      store.settings = s;
      draft = structuredClone(s);
      saved = true;
      setTimeout(() => (saved = false), 2000);
    } catch (e) {
      store.error = String(e);
    }
  }
</script>

<Page title="Settings" scan={false}>
  {#snippet tools()}
    {#if saved}<span class="muted" role="status">Saved</span>{/if}
    <button onclick={() => (draft = structuredClone($state.snapshot(store.settings!)))} disabled={!dirty}>Revert</button>
    <button class="primary" onclick={save} disabled={!dirty}>Save</button>
  {/snippet}

  <div class="settings">
    <section aria-labelledby="roots">
      <h2 id="roots" class="group-title">Scan roots</h2>
      <div class="group card">
        <ul aria-labelledby="roots">
          {#each draft.scan_roots as root, i (root)}
            <li class="row">
              <PixelIcon name="folder" size={18} class="folder" />
              <span class="truncate grow">{root}</span>
              <button class="plain icon" aria-label="Remove {root}" title="Remove" onclick={() => draft.scan_roots.splice(i, 1)}>
                <PixelIcon name="minus" size={12} />
              </button>
            </li>
          {:else}
            <li class="row muted">No roots. Scans will find nothing.</li>
          {/each}
        </ul>
        <div class="row foot">
          <button onclick={addRoot}><PixelIcon name="plus" size={12} /> Add Folder…</button>
        </div>
      </div>
      <p class="footnote">Folders searched for project artifacts. Changes apply to the next scan.</p>
    </section>

    <section aria-labelledby="ignore">
      <h2 id="ignore" class="group-title">Ignore patterns</h2>
      <div class="group card">
        <ul aria-labelledby="ignore">
          {#each draft.ignore as p, i (p)}
            <li class="row">
              <code class="truncate grow">{p}</code>
              <button class="plain icon" aria-label="Remove {p}" title="Remove" onclick={() => draft.ignore.splice(i, 1)}>
                <PixelIcon name="minus" size={12} />
              </button>
            </li>
          {/each}
        </ul>
        <form class="row foot" onsubmit={addIgnore}>
          <input type="text" class="grow" aria-label="New ignore pattern" placeholder="Folder name or absolute path" bind:value={pattern} />
          <button type="submit" disabled={!pattern.trim()}>Add</button>
        </form>
      </div>
      <p class="footnote">Folders skipped during scans: a folder name such as <code>vendor</code> (matches anywhere) or an absolute path.</p>
    </section>

    <section aria-labelledby="protected">
      <h2 id="protected" class="group-title">Protected folders</h2>
      <div class="group card">
        <ul aria-labelledby="protected">
          {#each draft.protected_paths ?? [] as p, i (p)}
            <li class="row">
              <code class="truncate grow">{p}</code>
              <button class="plain icon" aria-label="Remove {p}" title="Remove" onclick={() => draft.protected_paths.splice(i, 1)}>
                <PixelIcon name="minus" size={12} />
              </button>
            </li>
          {/each}
        </ul>
        <form class="row foot" onsubmit={addProtected}>
          <input type="text" class="grow" aria-label="New protected folder" placeholder="Absolute path or glob, e.g. ~/Clients/*" bind:value={guard} />
          <button type="submit" disabled={!guard.trim()}>Add</button>
        </form>
      </div>
      <p class="footnote">Artifacts here are always rated Keep and never cleaned. Backup, snapshot and cloud-sync folders are protected already.</p>
    </section>

    <section aria-labelledby="general">
      <h2 id="general" class="group-title">General</h2>
      <div class="group card">
        <div class="row">
          <label for="stale" class="grow">Mark as stale after</label>
          <div class="stepper">
            <input id="stale" type="number" min="1" bind:value={draft.stale_days} />
            <span class="muted">days</span>
            <div class="steps" role="group" aria-label="Adjust days">
              <button aria-label="Fewer days" onclick={() => step(-1)}><PixelIcon name="minus" size={12} /></button>
              <button aria-label="More days" onclick={() => step(1)}><PixelIcon name="plus" size={12} /></button>
            </div>
          </div>
        </div>
        <div class="row">
          <span id="mode-label" class="grow">Default delete mode</span>
          <div class="segmented" role="radiogroup" aria-labelledby="mode-label">
            <button role="radio" aria-checked={draft.delete_mode === "trash"} onclick={() => (draft.delete_mode = "trash")}>
              Move to Trash
            </button>
            <button
              role="radio"
              aria-checked={draft.delete_mode === "permanent"}
              onclick={() => (draft.delete_mode = "permanent")}
            >
              Permanently
            </button>
          </div>
        </div>
        <div class="row">
          <span id="theme-label" class="grow">Appearance</span>
          <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
            {#each [["system", "Auto"], ["light", "Light"], ["dark", "Dark"]] as const as [value, label]}
              <button role="radio" aria-checked={draft.theme === value} onclick={() => (draft.theme = value)}>
                {label}
              </button>
            {/each}
          </div>
        </div>
      </div>
    </section>
  </div>
</Page>

<style>
  :global(.content:has(> .settings)) {
    background: var(--bg-grouped);
  }
  .settings {
    width: 100%;
    max-width: 620px;
    margin: 0 auto;
  }
  section {
    margin-bottom: 22px;
  }
  .group-title {
    padding: 0 12px 6px;
    font-size: 13px;
  }
  .group {
    border-radius: 12px;
    overflow: hidden;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 40px;
    padding: 6px 8px 6px 14px;
    border-top: 0.5px solid var(--separator);
  }
  ul > .row:first-child,
  .group > .row:first-child {
    border-top: 0;
  }
  .row :global(.folder) {
    color: var(--accent-text);
  }
  .foot {
    padding-right: 10px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .footnote {
    padding: 6px 12px 0;
    font-size: 11px;
    color: var(--fg-secondary);
  }
  .stepper {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .stepper input {
    width: 56px;
    text-align: right;
    font-variant-numeric: tabular-nums;
    -moz-appearance: textfield;
    appearance: textfield;
  }
  .stepper input::-webkit-inner-spin-button,
  .stepper input::-webkit-outer-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }
  .steps {
    display: flex;
    flex-direction: column;
    border-radius: 6px;
    overflow: hidden;
    box-shadow:
      0 0 0 0.5px var(--separator-strong),
      var(--shadow-sm);
  }
  .steps button {
    width: 18px;
    height: 13px;
    padding: 0;
    border-radius: 0;
    box-shadow: none;
  }
  .steps button:first-child {
    order: 2;
    border-top: 0.5px solid var(--separator);
  }
</style>
