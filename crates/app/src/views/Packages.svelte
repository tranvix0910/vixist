<script lang="ts">
  // Packages: installed, outdated and searchable packages of one manager. Every action goes
  // through PackageSheet, which previews the exact command before anything runs.
  import {
    listOutdated,
    listPackages,
    searchPackages,
    type InstalledPackage,
    type Operation,
    type OpKind,
    type Outdated,
    type PackageRef,
    type SearchHit,
  } from "../lib/api";
  import { store } from "../lib/store.svelte";
  import { bytes } from "../lib/format";
  import Menu, { type MenuItem } from "../components/Menu.svelte";
  import Page from "../components/Page.svelte";
  import PackageSheet from "../components/PackageSheet.svelte";
  import PixelIcon from "../components/PixelIcon.svelte";
  import PixelArt from "../components/PixelArt.svelte";
  import PixelLoader from "../components/PixelLoader.svelte";

  const tabs = ["Installed", "Updates", "Discover"] as const;
  let tab = $state<(typeof tabs)[number]>("Installed");
  let query = $state("");
  let installed = $state.raw<InstalledPackage[] | null>(null);
  let outdated = $state.raw<Outdated[]>([]);
  let outdatedError = $state<string | null>(null);
  let hits = $state.raw<SearchHit[] | null>(null);
  let searching = $state(false);
  let versions = $state<Record<string, string>>({});
  let sheet = $state<Operation[] | null>(null);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  const mgr = $derived(store.managers?.find((m) => m.id === store.manager));
  const can = (op: OpKind) => !!mgr?.ops.includes(op);
  const q = $derived(query.trim().toLowerCase());
  const latestOf = $derived(new Map(outdated.map((o) => [o.name, o.latest])));
  const rows = $derived(
    (installed ?? [])
      .map((p) => ({ ...p, latest: latestOf.get(p.name) ?? p.latest }))
      .filter((p) => !q || p.name.toLowerCase().includes(q))
      .sort((a, b) => a.name.localeCompare(b.name)),
  );
  const updates = $derived(outdated.filter((o) => !q || o.name.toLowerCase().includes(q)));
  const hasUpdate = (p: { version: string | null; latest: string | null }) => !!p.latest && p.latest !== p.version;

  $effect(() => {
    if (!store.managers && !store.managersFailed) store.loadManagers();
  });

  // Reload when the manager changes or an operation finishes.
  $effect(() => {
    const id = store.manager;
    void store.revision;
    if (!id) return;
    let stale = false;
    listPackages(id).then(
      (p) => !stale && (installed = p),
      (e) => !stale && ((installed = []), (store.error = String(e))),
    );
    outdatedError = null;
    listOutdated(id).then(
      (o) => !stale && (outdated = o),
      (e) => !stale && ((outdated = []), (outdatedError = String(e))),
    );
    return () => (stale = true);
  });

  // Discover: debounced search on the manager's own index.
  $effect(() => {
    const id = store.manager;
    const text = query.trim();
    void store.revision;
    if (tab !== "Discover" || !id || !text) {
      hits = null;
      searching = false;
      return;
    }
    searching = true;
    let stale = false;
    const t = setTimeout(() => {
      searchPackages(id, text).then(
        (h) => !stale && ((hits = h), (searching = false)),
        (e) => !stale && ((hits = []), (searching = false), (store.error = String(e))),
      );
    }, 300);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  });

  function setManager(id: string) {
    if (id === store.manager) return;
    installed = null;
    outdated = [];
    store.manager = id;
  }

  const ref = (name: string, version?: string, cask = false): PackageRef => ({
    manager: store.manager,
    name,
    version: version?.trim() || null,
    cask,
  });
  const op = (kind: OpKind, pkg: PackageRef): Operation => ({ id: crypto.randomUUID(), op: kind, package: pkg });
  const ask = (kind: OpKind, names: string[]) => (sheet = names.map((n) => op(kind, ref(n))));

  function actions(p: InstalledPackage): MenuItem[] {
    const items: MenuItem[] = [];
    if (can("upgrade")) items.push({ label: "Update", disabled: !hasUpdate(p), onselect: () => ask("upgrade", [p.name]) });
    if (can("uninstall")) items.push({ label: "Uninstall…", danger: true, onselect: () => ask("uninstall", [p.name]) });
    // Homebrew purges (--zap) casks only.
    if (can("purge") && (p.cask || p.manager !== "brew"))
      items.push({ label: "Uninstall and Remove Data…", danger: true, onselect: () => ask("purge", [p.name]) });
    return items;
  }

  function openMenu(e: MouseEvent, p: InstalledPackage) {
    e.preventDefault();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const fromKey = e.type === "click";
    menu = { x: fromKey ? r.right - 200 : e.clientX, y: fromKey ? r.bottom + 4 : e.clientY, items: actions(p) };
  }

  function tabKey(e: KeyboardEvent, list: readonly string[], current: string, set: (v: string) => void) {
    if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
    e.preventDefault();
    const i = (list.indexOf(current) + (e.key === "ArrowRight" ? 1 : list.length - 1)) % list.length;
    set(list[i]);
    ((e.currentTarget as HTMLElement).children[i] as HTMLElement)?.focus();
  }
</script>

<Page title="Packages" subtitle={mgr ? `${mgr.display_name} · global packages` : undefined} scan={false} scroll={false}>
  {#snippet tools()}
    <label class="search">
      <PixelIcon name="search" size={12} />
      <input
        type="search"
        placeholder={tab === "Discover" ? `Search ${mgr?.display_name ?? ""}` : "Filter"}
        aria-label={tab === "Discover" ? "Search packages to install" : "Filter packages"}
        bind:value={query}
      />
    </label>
  {/snippet}

  {#if store.managersFailed}
    <div class="empty">
      <PixelArt name="package" />
      <p>Package managers could not be loaded.</p>
      <button onclick={() => store.loadManagers()}>Retry</button>
    </div>
  {:else if store.managers && !store.managers.length}
    <div class="empty">
      <PixelArt name="package" />
      <p>No supported package manager was found on this computer.</p>
    </div>
  {:else}
    <div class="bar">
      {#if store.managers}
        <div
          class="segmented"
          role="radiogroup"
          aria-label="Package manager"
          tabindex="-1"
          onkeydown={(e) => tabKey(e, store.managers!.map((m) => m.id), store.manager, setManager)}
        >
          {#each store.managers as m (m.id)}
            <button
              role="radio"
              aria-checked={store.manager === m.id}
              tabindex={store.manager === m.id ? 0 : -1}
              onclick={() => setManager(m.id)}>{m.display_name}</button
            >
          {/each}
        </div>
      {/if}
      <div
        class="segmented"
        role="tablist"
        aria-label="Packages"
        tabindex="-1"
        onkeydown={(e) => tabKey(e, tabs, tab, (v) => (tab = v as typeof tab))}
      >
        {#each tabs as t}
          <button
            role="tab"
            id="tab-{t}"
            aria-selected={tab === t}
            aria-controls="panel"
            tabindex={tab === t ? 0 : -1}
            onclick={() => (tab = t)}
          >
            {t}
            {#if t === "Updates" && outdated.length}<span class="count num">{outdated.length}</span>{/if}
          </button>
        {/each}
      </div>
      {#if tab === "Updates" && can("upgrade")}
        <button
          class="primary all"
          disabled={!updates.length}
          onclick={() => ask("upgrade", updates.filter((o) => !store.jobFor(store.manager, o.name)).map((o) => o.name))}
        >
          Update All
        </button>
      {/if}
    </div>

    <div id="panel" class="panel card" role="tabpanel" aria-labelledby="tab-{tab}">
      {#if installed === null && tab !== "Discover"}
        <ul class="list" aria-busy="true" aria-label="Loading">
          {#each { length: 6 } as _}<li><span class="skeleton" style="height: 12px; width: 100%"></span></li>{/each}
        </ul>
      {:else if tab === "Installed"}
        {#if rows.length}
          <div class="head row inst" aria-hidden="true">
            <span>Name</span><span>Version</span><span>Latest</span><span class="num">Size</span><span></span>
          </div>
          <ul class="list" aria-label="Installed packages">
            {#each rows as p (p.name)}
              {@const job = store.jobFor(p.manager, p.name)}
              <li class="row inst" oncontextmenu={(e) => openMenu(e, p)}>
                <span class="name truncate" title={p.path ?? p.name}>{p.name}</span>
                <span class="muted num-l truncate">{p.version ?? "—"}</span>
                <span class="num-l truncate">
                  {#if hasUpdate(p)}
                    {#if can("upgrade") && !job}
                      <button
                        class="capsule upd"
                        aria-label="Update {p.name} to {p.latest}"
                        onclick={() => ask("upgrade", [p.name])}>{p.latest}</button
                      >
                    {:else}
                      <span class="capsule">{p.latest}</span>
                    {/if}
                  {:else}
                    <span class="muted">{p.version ? "Up to date" : "—"}</span>
                  {/if}
                </span>
                <span class="num muted">{p.size ? bytes(p.size) : "—"}</span>
                <span class="act">
                  {#if job}
                    <span class="pending" role="status"><PixelLoader />{job.running ? "Running" : "Queued"}</span>
                  {:else}
                    <button
                      class="plain icon"
                      aria-label="Actions for {p.name}"
                      aria-haspopup="menu"
                      onclick={(e) => openMenu(e, p)}><PixelIcon name="ellipsis" size={12} /></button
                    >
                  {/if}
                </span>
              </li>
            {/each}
          </ul>
        {:else}
          <div class="empty">
            <PixelArt name={q ? "search" : "package"} />
            <p>{q ? "No installed package matches." : "No global packages installed."}</p>
          </div>
        {/if}
      {:else if tab === "Updates"}
        {#if updates.length}
          <div class="head row upd-row" aria-hidden="true">
            <span>Name</span><span>Installed</span><span>Latest</span><span></span>
          </div>
          <ul class="list" aria-label="Outdated packages">
            {#each updates as o (o.name)}
              {@const job = store.jobFor(store.manager, o.name)}
              <li class="row upd-row">
                <span class="name truncate">{o.name}</span>
                <span class="muted num-l">{o.current}</span>
                <span><span class="capsule">{o.latest}</span></span>
                <span class="act">
                  {#if job}
                    <span class="pending" role="status"><PixelLoader />{job.running ? "Running" : "Queued"}</span>
                  {:else if can("upgrade")}
                    <button aria-label="Update {o.name}" onclick={() => ask("upgrade", [o.name])}>Update</button>
                  {/if}
                </span>
              </li>
            {/each}
          </ul>
        {:else if outdatedError}
          <p class="empty muted" role="alert">Could not check for updates: {outdatedError}</p>
        {:else}
          <div class="empty">
            <PixelArt name="sparkle" tone="ok" />
            <p>Everything is up to date.</p>
          </div>
        {/if}
      {:else if !query.trim()}
        <div class="empty">
          <PixelArt name="search" />
          <p class="muted">Search {mgr?.display_name ?? "the registry"} to find a package to install.</p>
        </div>
      {:else if searching && !hits}
        <p class="empty muted" role="status"><PixelLoader /> Searching…</p>
      {:else if hits?.length}
        <ul class="list" aria-label="Search results" aria-busy={searching}>
          {#each hits as h (`${h.name}:${h.cask}`)}
            {@const job = store.jobFor(store.manager, h.name)}
            <li class="row hit">
              <span class="what">
                <span class="name truncate">{h.name}</span>
                {#if h.description}<span class="secondary truncate" title={h.description}>{h.description}</span>{/if}
              </span>
              <input
                type="text"
                class="ver"
                placeholder={h.version ?? "latest"}
                aria-label="Version of {h.name} (empty for latest)"
                spellcheck="false"
                bind:value={versions[h.name]}
              />
              <span class="act">
                {#if job}
                  <span class="pending" role="status"><PixelLoader />{job.running ? "Running" : "Queued"}</span>
                {:else if can("install")}
                  <button
                    class="primary"
                    aria-label="Install {h.name}"
                    onclick={() => (sheet = [op("install", ref(h.name, versions[h.name], h.cask))])}
                  >
                    <PixelIcon name="download" size={12} /> Install
                  </button>
                {/if}
              </span>
            </li>
          {/each}
        </ul>
      {:else}
        <div class="empty">
          <PixelArt name="search" />
          <p>No packages found for “{query.trim()}”.</p>
        </div>
      {/if}
    </div>
  {/if}
</Page>

{#if menu}
  <Menu label="Package actions" x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
{/if}
{#if sheet?.length}<PackageSheet ops={sheet} onclose={() => (sheet = null)} />{/if}

<style>
  .search {
    position: relative;
    display: flex;
    align-items: center;
    color: var(--fg-tertiary);
  }
  .search :global(svg) {
    position: absolute;
    left: 9px;
    pointer-events: none;
  }
  .search input {
    width: 220px;
    padding-left: 28px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 12px;
    flex-wrap: wrap;
  }
  .segmented button[role="tab"][aria-selected="true"] {
    background: light-dark(#fff, rgb(255 255 255 / 16%));
    color: var(--fg);
    box-shadow:
      0 0 0 0.5px var(--separator-strong),
      var(--shadow-sm);
  }
  .count {
    min-width: 16px;
    padding: 0 5px;
    border-radius: var(--r-capsule);
    font-size: 10px;
    line-height: 15px;
    text-align: center;
    color: #fff;
    background: var(--accent-fill);
  }
  .all {
    margin-left: auto;
  }
  .panel {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .row {
    display: grid;
    align-items: center;
    gap: 12px;
    min-height: 34px;
    padding: 4px 12px 4px 16px;
  }
  .list .row:nth-child(even) {
    background: var(--row-alt);
  }
  .list .row:hover {
    background: var(--bg-hover);
  }
  .inst {
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) minmax(0, 1fr) 80px 92px;
  }
  .upd-row {
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr) minmax(0, 1fr) 92px;
  }
  .hit {
    grid-template-columns: minmax(0, 1fr) 110px 100px;
    min-height: 48px;
  }
  .head {
    position: sticky;
    top: 0;
    z-index: 1;
    min-height: 28px;
    font-size: 11px;
    font-weight: 600;
    color: var(--fg-secondary);
    background: var(--bg-card);
    border-bottom: 0.5px solid var(--separator);
  }
  .name {
    font-weight: 500;
  }
  .what {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .num-l {
    font-variant-numeric: tabular-nums;
  }
  .act {
    display: flex;
    justify-content: flex-end;
  }
  .act button:not(.icon) {
    height: 24px;
    border-radius: var(--r-capsule);
  }
  button.capsule.upd {
    height: 18px;
    border: 0;
    box-shadow: none;
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  button.capsule.upd:hover {
    background: var(--accent-fill);
    color: #fff;
  }
  .ver {
    width: 100%;
    height: 24px;
    font-family: ui-monospace, "SF Mono", "Cascadia Mono", Menlo, Consolas, monospace;
    font-size: 12px;
  }
  .pending {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--fg-secondary);
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 48px 16px;
    text-align: center;
    color: var(--fg-secondary);
  }
  p.empty {
    flex-direction: row;
  }
</style>
