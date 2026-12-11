<script lang="ts">
  import { api, errText } from "./api";
  import BulkActionBar from "./BulkActionBar.svelte";
  import HealthCheckDialog from "./HealthCheckDialog.svelte";
  import ModConfigDialog from "./ModConfigDialog.svelte";
  import QuickFoldersMenu from "./QuickFoldersMenu.svelte";
  import WhatsNew from "./WhatsNew.svelte";
  import { app } from "./state.svelte";
  import type { InstalledMod, ModEntry } from "./types";

  let { onopen }: { onopen: (m: ModEntry) => void } = $props();
  let confirming = $state<string | null>(null);
  let configFor = $state<{ folder: string; title: string } | null>(null);
  let healthOpen = $state(false);
  const ver = (v: string) => (/^\d/.test(v) ? `v${v}` : v);
  let link = $state("");
  const linkBusy = $derived(!!app.busy[link.trim()]);
  let search = $state("");
  let statusFilter = $state<"all" | "enabled" | "disabled" | "updates" | "manual">("all");
  let selected = $state<string[]>([]);

  async function addLink(e: SubmitEvent) {
    e.preventDefault();
    const url = link.trim();
    if (url && (await app.installFromUrl(url))) link = "";
  }

  async function openModFolder(folder: string) {
    try {
      await api.openFolder({ kind: "mod", folder });
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }

  const rows = $derived(
    app.installed.map((i: InstalledMod) => {
      const entry = i.marker ? app.byId.get(i.marker.id) : undefined;
      return {
        i,
        entry,
        title: i.marker?.title ?? i.folder,
        update: !!entry && entry.version !== i.marker!.version,
      };
    }),
  );

  const visibleRows = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return rows.filter((r) => {
      if (statusFilter === "enabled" && !r.i.enabled) return false;
      if (statusFilter === "disabled" && r.i.enabled) return false;
      if (statusFilter === "updates" && !r.update) return false;
      if (statusFilter === "manual" && r.i.marker) return false;
      if (!q) return true;
      return (
        r.title.toLowerCase().includes(q) ||
        r.i.folder.toLowerCase().includes(q) ||
        (r.i.marker?.id.toLowerCase().includes(q) ?? false) ||
        (r.entry?.author.toLowerCase().includes(q) ?? false)
      );
    });
  });

  const installedFolderSet = $derived(new Set(app.installed.map((m) => m.folder)));
  const activeSelected = $derived(selected.filter((f) => installedFolderSet.has(f)));
  const selectedSet = $derived(new Set(activeSelected));
  const visibleFolders = $derived(visibleRows.map((r) => r.i.folder));
  const allVisibleSelected = $derived(
    visibleFolders.length > 0 && visibleFolders.every((f) => selectedSet.has(f)),
  );
  const updatableSelectedIds = $derived(
    rows.filter((r) => selectedSet.has(r.i.folder) && r.update && r.entry).map((r) => r.entry!.id),
  );

  function toggleSelect(folder: string) {
    if (selectedSet.has(folder)) {
      selected = activeSelected.filter((f) => f !== folder);
    } else {
      selected = [...activeSelected, folder];
    }
  }

  function selectAllVisible() {
    const next = new Set(activeSelected);
    for (const f of visibleFolders) next.add(f);
    selected = [...next];
  }

  function toggleSelectVisible() {
    if (allVisibleSelected) {
      const vis = new Set(visibleFolders);
      selected = activeSelected.filter((f) => !vis.has(f));
    } else {
      selectAllVisible();
    }
  }
</script>

<div class="bar">
  <p class="muted">
    {app.installed.length} installed · {app.installed.filter((i) => i.enabled).length} on
  </p>
  <div class="actions">
    {#if app.updates.length}
      <button class="btn gold" onclick={() => app.updateAll()}>update all ({app.updates.length})</button>
    {/if}
    <button class="btn ghost" onclick={() => (healthOpen = true)}>check health</button>
    <QuickFoldersMenu />
  </div>
</div>

<form class="addlink" onsubmit={addLink}>
  <input placeholder="install from a link: paste a github repo or .zip url" bind:value={link} disabled={linkBusy || !app.status?.paths.mods_dir} />
  <button class="btn blue" disabled={!link.trim() || linkBusy || !app.status?.paths.mods_dir}>{linkBusy ? "installing..." : "add"}</button>
</form>

{#if !app.status?.paths.mods_dir}
  <div class="empty">can't find your Mods folder yet. set it in settings.</div>
{:else if rows.length === 0}
  <div class="empty">nothing installed yet. go grab some mods!</div>
{:else}
  <div class="controls">
    <input
      class="search"
      placeholder="filter installed mods..."
      bind:value={search}
      aria-label="filter installed mods"
    />
    <div class="filter-chips">
      <button type="button" class="chip" class:on={statusFilter === "all"} onclick={() => (statusFilter = "all")}>all</button>
      <button type="button" class="chip" class:on={statusFilter === "enabled"} onclick={() => (statusFilter = "enabled")}>enabled</button>
      <button type="button" class="chip" class:on={statusFilter === "disabled"} onclick={() => (statusFilter = "disabled")}>disabled</button>
      <button type="button" class="chip" class:on={statusFilter === "updates"} onclick={() => (statusFilter = "updates")}>
        updates{app.updates.length ? ` (${app.updates.length})` : ""}
      </button>
      <button type="button" class="chip" class:on={statusFilter === "manual"} onclick={() => (statusFilter = "manual")}>hand-installed</button>
    </div>
    {#if visibleRows.length > 0}
      <button type="button" class="btn ghost sm" onclick={toggleSelectVisible}>
        {allVisibleSelected ? "deselect" : "select all"}
      </button>
    {/if}
  </div>

  {#if activeSelected.length > 0}
    <BulkActionBar
      selectedFolders={activeSelected}
      {visibleFolders}
      updatableIds={updatableSelectedIds}
      onselectall={selectAllVisible}
      onclear={() => (selected = [])}
    />
  {/if}

  {#if visibleRows.length === 0}
    <div class="empty">no installed mods match that filter.</div>
  {:else}
    <ul>
      {#each visibleRows as r (r.i.folder)}
        <li class:off={!r.i.enabled} class:selected={selectedSet.has(r.i.folder)}>
          <input
            type="checkbox"
            class="sel"
            checked={selectedSet.has(r.i.folder)}
            onchange={() => toggleSelect(r.i.folder)}
            aria-label={`select ${r.title}`}
          />
          <label class="switch" title={r.i.enabled ? "turn off" : "turn on"}>
            <input type="checkbox" checked={r.i.enabled} onchange={(e) => app.setEnabled(r.i.folder, e.currentTarget.checked)} />
            <span></span>
          </label>
          <div class="name">
            {#if r.entry}
              <button class="link" onclick={() => onopen(r.entry!)}>{r.title}</button>
            {:else}
              <span>{r.title}</span>
            {/if}
            <small>
              {#if r.i.marker}{ver(r.i.marker.version)}{:else}added by hand{/if}
              {#if r.i.folder !== r.title} · {r.i.folder}{/if}
            </small>
          </div>
          {#if r.update}
            <WhatsNew
              compact
              modId={r.entry!.id}
              installedVersion={r.i.marker?.version ?? null}
              latestVersion={r.entry!.version}
            />
            <button class="btn gold sm" disabled={!!app.busy[r.entry!.id]} onclick={() => app.install(r.entry!.id)}>
              {app.busy[r.entry!.id] ? "updating..." : `update to ${r.entry!.version}`}
            </button>
          {/if}
          <button
            type="button"
            class="btn ghost sm icon-btn"
            title="open mod folder"
            aria-label={`open ${r.title} folder`}
            onclick={() => openModFolder(r.i.folder)}
          >
            <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
              <path d="M1.75 2.5A1.75 1.75 0 0 0 0 4.25v7.5c0 .966.784 1.75 1.75 1.75h12.5A1.75 1.75 0 0 0 16 11.75v-6A1.75 1.75 0 0 0 14.25 4H7.5a.25.25 0 0 1-.2-.1l-.9-1.2C6.07 2.26 5.55 2 5 2H1.75Zm0 1.5H5c.078 0 .152.037.2.1l.9 1.2c.33.44.85.7 1.4.7h6.75a.25.25 0 0 1 .25.25v5.5a.25.25 0 0 1-.25.25H1.75a.25.25 0 0 1-.25-.25v-7.5a.25.25 0 0 1 .25-.25Z" />
            </svg>
          </button>
          <button class="btn ghost sm" title="mod settings" onclick={() => (configFor = { folder: r.i.folder, title: r.title })}>⚙</button>
          {#if confirming === r.i.folder}
            <button class="btn red sm" onclick={() => { confirming = null; app.uninstall(r.i.folder); }}>really remove?</button>
            <button class="btn ghost sm" onclick={() => (confirming = null)}>cancel</button>
          {:else}
            <button class="btn ghost sm" disabled={!!app.busy[r.i.folder]} onclick={() => (confirming = r.i.folder)}>remove</button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
{/if}

{#if configFor}
  <ModConfigDialog folder={configFor.folder} title={configFor.title} onclose={() => (configFor = null)} />
{/if}

{#if healthOpen}
  <HealthCheckDialog onclose={() => (healthOpen = false)} />
{/if}

<style>
  .bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    margin-bottom: 10px;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .addlink {
    display: flex;
    gap: 8px;
    margin-bottom: 14px;
  }
  .addlink input {
    flex: 1;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 12px;
  }
  .controls .search {
    flex: 1;
    min-width: 180px;
    padding: 0.4rem 0.75rem;
    font-size: 0.9rem;
  }
  .filter-chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 10px 14px;
  }
  li.selected {
    border-color: var(--blue);
  }
  .sel {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--blue);
    cursor: pointer;
    flex: none;
  }
  .icon-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  li.off .name {
    opacity: 0.5;
  }
  .name {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .name small {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .link {
    background: none;
    border: none;
    color: var(--text);
    padding: 0;
    font: inherit;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .switch {
    position: relative;
    width: 40px;
    height: 22px;
    flex: none;
  }
  .switch input {
    opacity: 0;
    width: 0;
    height: 0;
  }
  .switch span {
    position: absolute;
    inset: 0;
    border-radius: 999px;
    background: var(--line-hi);
    cursor: pointer;
    transition: background 0.15s;
  }
  .switch span::after {
    content: "";
    position: absolute;
    width: 16px;
    height: 16px;
    top: 3px;
    left: 3px;
    border-radius: 50%;
    background: white;
    transition: transform 0.15s;
  }
  .switch input:checked + span {
    background: var(--green);
  }
  .switch input:checked + span::after {
    transform: translateX(18px);
  }
  .switch input:focus-visible + span {
    outline: 2px solid var(--blue);
  }
  .empty {
    text-align: center;
    padding: 60px 0;
    color: var(--muted);
  }
</style>
