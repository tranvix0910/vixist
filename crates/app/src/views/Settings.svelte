<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { isTauri, saveSettings, type Settings } from "../lib/api";
  import { store } from "../lib/store.svelte";

  // Edit a copy; nothing is persisted until Save.
  let draft = $state<Settings>(structuredClone($state.snapshot(store.settings!)));
  let pattern = $state("");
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

<header>
  <h1>Settings</h1>
  <div class="actions">
    {#if saved}<span class="muted" role="status">Saved</span>{/if}
    <button onclick={() => (draft = structuredClone($state.snapshot(store.settings!)))} disabled={!dirty}>Revert</button>
    <button class="primary" onclick={save} disabled={!dirty}>Save</button>
  </div>
</header>

<section>
  <h2 id="roots">Scan roots</h2>
  <p class="muted">Folders searched for project artifacts. Changes apply to the next scan.</p>
  <ul aria-labelledby="roots">
    {#each draft.scan_roots as root, i (root)}
      <li>
        <span class="truncate">{root}</span>
        <button aria-label="Remove {root}" onclick={() => draft.scan_roots.splice(i, 1)}>Remove</button>
      </li>
    {:else}
      <li class="muted">No roots. Scans will find nothing.</li>
    {/each}
  </ul>
  <button onclick={addRoot}>Add folder...</button>
</section>

<section>
  <h2 id="ignore">Ignore patterns</h2>
  <p class="muted">Folders skipped during scans: a folder name such as <code>vendor</code> (matches anywhere) or an absolute path.</p>
  <ul aria-labelledby="ignore">
    {#each draft.ignore as p, i (p)}
      <li>
        <code class="truncate">{p}</code>
        <button aria-label="Remove {p}" onclick={() => draft.ignore.splice(i, 1)}>Remove</button>
      </li>
    {/each}
  </ul>
  <form onsubmit={addIgnore}>
    <input type="text" aria-label="New ignore pattern" placeholder="Folder name or absolute path" bind:value={pattern} />
    <button type="submit" disabled={!pattern.trim()}>Add</button>
  </form>
</section>

<section class="grid">
  <label for="stale">Stale after</label>
  <span><input id="stale" type="number" min="1" bind:value={draft.stale_days} /> days without use</span>

  <label for="mode">Default delete mode</label>
  <select id="mode" bind:value={draft.delete_mode}>
    <option value="trash">Move to Trash</option>
    <option value="permanent">Delete permanently</option>
  </select>

  <label for="theme">Theme</label>
  <select id="theme" bind:value={draft.theme}>
    <option value="system">System</option>
    <option value="light">Light</option>
    <option value="dark">Dark</option>
  </select>
</section>

<style>
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  section {
    max-width: 640px;
    margin-top: 20px;
  }
  p {
    margin: 0 0 8px;
  }
  ul {
    list-style: none;
    margin: 0 0 8px;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 4px 4px 4px 8px;
    border-bottom: 1px solid var(--border);
  }
  li:last-child {
    border-bottom: 0;
  }
  ul:empty {
    display: none;
  }
  li button {
    padding: 1px 8px;
  }
  form {
    display: flex;
    gap: 8px;
  }
  form input {
    flex: 1;
  }
  .grid {
    display: grid;
    grid-template-columns: 160px auto;
    gap: 10px 12px;
    align-items: center;
    justify-items: start;
  }
  input[type="number"] {
    width: 72px;
  }
</style>
