<script module lang="ts">
  const VIRTUAL_THRESHOLD = 60;
  const ROW_GAP = 8;
  const OVERSCAN = 6;
  const DEFAULT_ROW_HEIGHT = 62;
  const ver = (v: string) => (/^\d/.test(v) ? `v${v}` : v);
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { api, errText } from "./api";
  import ModConfigDialog from "./ModConfigDialog.svelte";
  import { app } from "./state.svelte";
  import type { InstalledMod, ModEntry } from "./types";

  let { onopen }: { onopen: (m: ModEntry) => void } = $props();
  let confirming = $state<string | null>(null);
  let configFor = $state<{ folder: string; title: string } | null>(null);
  let link = $state("");
  const linkTrimmed = $derived(link.trim());
  const linkBusy = $derived(!!app.busy[linkTrimmed]);

  async function addLink(e: SubmitEvent) {
    e.preventDefault();
    const url = linkTrimmed;
    if (!url || linkBusy) return;
    if (await app.installFromUrl(url)) link = "";
  }

  const enabledCount = $derived.by(() => {
    let n = 0;
    for (const i of app.installed) if (i.enabled) n++;
    return n;
  });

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

  // Virtualize large installed lists (> 60 mods) while keeping small lists zero-overhead
  const virtualized = $derived(rows.length > VIRTUAL_THRESHOLD);
  let listEl = $state<HTMLUListElement>();
  let viewTop = $state(0);
  let viewBottom = $state(typeof window !== "undefined" ? window.innerHeight : 900);
  let rowHeight = $state(DEFAULT_ROW_HEIGHT);

  const stride = $derived(rowHeight + ROW_GAP);
  const viewportH = $derived(Math.max(1, viewBottom - viewTop));
  const clampedTop = $derived(
    Math.min(viewTop, Math.max(0, rows.length * stride - viewportH)),
  );
  const endIdx = $derived(
    rows.length === 0
      ? -1
      : virtualized
        ? Math.min(rows.length - 1, Math.ceil((clampedTop + viewportH) / stride) + OVERSCAN)
        : rows.length - 1,
  );
  const startIdx = $derived(
    !virtualized || endIdx < 0
      ? 0
      : Math.min(endIdx, Math.max(0, Math.floor(clampedTop / stride) - OVERSCAN)),
  );
  const visibleRows = $derived(
    virtualized ? rows.slice(startIdx, endIdx + 1) : rows,
  );
  const topPad = $derived(virtualized ? startIdx * stride : 0);
  const bottomPad = $derived(
    virtualized && endIdx < rows.length - 1 ? (rows.length - 1 - endIdx) * stride : 0,
  );

  $effect(() => {
    const el = listEl;
    if (!el || !virtualized) return;

    let raf = 0;
    const syncViewport = () => {
      raf = 0;
      const rect = el.getBoundingClientRect();
      const nextTop = Math.max(0, -rect.top);
      const nextBottom = Math.max(0, window.innerHeight - rect.top);
      const curTop = untrack(() => viewTop);
      const curBottom = untrack(() => viewBottom);
      if (Math.abs(nextTop - curTop) >= 1 || Math.abs(nextBottom - curBottom) >= 1) {
        viewTop = nextTop;
        viewBottom = nextBottom;
      }
    };
    const onScrollOrResize = () => {
      if (!raf) raf = requestAnimationFrame(syncViewport);
    };

    const first = el.firstElementChild as HTMLElement | null;
    if (first) {
      const h = first.getBoundingClientRect().height;
      if (h > 20 && Math.abs(h - untrack(() => rowHeight)) > 1) {
        rowHeight = Math.round(h);
      }
    }
    syncViewport();

    window.addEventListener("scroll", onScrollOrResize, { passive: true });
    window.addEventListener("resize", onScrollOrResize, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScrollOrResize);
      window.removeEventListener("resize", onScrollOrResize);
      if (raf) cancelAnimationFrame(raf);
    };
  });
</script>

<div class="bar">
  <p class="muted">
    {app.installed.length} installed · {enabledCount} on
  </p>
  <div class="actions">
    {#if app.updates.length}
      <button class="btn gold" disabled={app.updatingAll} onclick={() => app.updateAll()}>
        {app.updatingAll ? "updating..." : `update all (${app.updates.length})`}
      </button>
    {/if}
    <button class="btn ghost" onclick={() => api.openModsFolder().catch((e) => app.toast(errText(e), "err"))}>open mods folder</button>
  </div>
</div>

<form class="addlink" onsubmit={addLink}>
  <input placeholder="install from a link: paste a github repo or .zip url" bind:value={link} disabled={linkBusy || !app.status?.paths.mods_dir} />
  <button class="btn blue" disabled={!linkTrimmed || linkBusy || !app.status?.paths.mods_dir}>{linkBusy ? "installing..." : "add"}</button>
</form>

{#if !app.status?.paths.mods_dir}
  <div class="empty">can't find your Mods folder yet. set it in settings.</div>
{:else if rows.length === 0}
  <div class="empty">nothing installed yet. go grab some mods!</div>
{:else}
  <ul
    bind:this={listEl}
    style:padding-top={topPad ? `${topPad}px` : undefined}
    style:padding-bottom={bottomPad ? `${bottomPad}px` : undefined}
  >
    {#each visibleRows as r (r.i.folder)}
      <li class:off={!r.i.enabled}>
        <label class="switch" title={r.i.enabled ? "turn off" : "turn on"}>
          <input type="checkbox" checked={r.i.enabled} disabled={!!app.busy[r.i.folder] || (!!r.entry && !!app.busy[r.entry.id])} onchange={(e) => app.setEnabled(r.i.folder, e.currentTarget.checked)} />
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
          <button class="btn gold sm" disabled={!!app.busy[r.entry!.id] || !!app.busy[r.i.folder]} onclick={() => app.install(r.entry!.id)}>
            {app.busy[r.entry!.id] ? "updating..." : `update to ${r.entry!.version}`}
          </button>
        {/if}
        <button class="btn ghost sm" title="mod settings" onclick={() => (configFor = { folder: r.i.folder, title: r.title })}>⚙</button>
        {#if confirming === r.i.folder}
          <button class="btn red sm" disabled={!!app.busy[r.i.folder] || (!!r.entry && !!app.busy[r.entry.id])} onclick={() => { confirming = null; app.uninstall(r.i.folder); }}>really remove?</button>
          <button class="btn ghost sm" onclick={() => (confirming = null)}>cancel</button>
        {:else}
          <button class="btn ghost sm" disabled={!!app.busy[r.i.folder] || (!!r.entry && !!app.busy[r.entry.id])} onclick={() => (confirming = r.i.folder)}>remove</button>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

{#if configFor}
  <ModConfigDialog folder={configFor.folder} title={configFor.title} onclose={() => (configFor = null)} />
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
    contain: layout style;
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
