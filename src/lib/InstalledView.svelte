<script lang="ts">
  import { tick, untrack } from "svelte";
  import { api } from "./api";
  import BulkActionBar from "./BulkActionBar.svelte";
  import EmptyState from "./EmptyState.svelte";
  import HealthCheckDialog from "./HealthCheckDialog.svelte";
  import Icon from "./Icon.svelte";
  import ModConfigDialog from "./ModConfigDialog.svelte";
  import { heavyEnabled } from "./perf";
  import QuickFoldersMenu from "./QuickFoldersMenu.svelte";
  import { app, batchFraction } from "./state.svelte";
  import Thumb from "./Thumb.svelte";
  import type { InstalledMod, ModEntry } from "./types";
  import { t, type TKey } from "./i18n/index.svelte";
  import { ui } from "./ui.svelte";
  import WhatsNew from "./WhatsNew.svelte";

  let { onopen, onperformance }: { onopen: (m: ModEntry) => void; onperformance?: () => void } = $props();

  const HEAVY_TIP_KEY = "bmm.heavyTipDismissed";
  let heavyTipDismissed = $state(
    typeof localStorage !== "undefined" && localStorage.getItem(HEAVY_TIP_KEY) === "1",
  );
  const heavyOn = $derived(heavyEnabled(app.installed, app.byId));

  function dismissHeavyTip() {
    heavyTipDismissed = true;
    try {
      localStorage.setItem(HEAVY_TIP_KEY, "1");
    } catch {
      // private mode etc.; it just comes back next time
    }
  }

  type Filter = "all" | "enabled" | "disabled" | "updates" | "manual";
  const SOURCE_LABEL: Record<string, TKey> = {
    bmi: "installed.srcIndex",
    thunderstore: "installed.srcThunderstore",
    builtin: "installed.srcBuiltin",
    github: "installed.srcGithub",
    url: "installed.srcLink",
  };

  let confirming = $state<string | null>(null);
  let configFor = $state<{ folder: string; title: string } | null>(null);
  let healthOpen = $state(false);
  $effect(() => {
    if (ui.healthRequested) {
      healthOpen = true;
      ui.healthRequested = false;
    }
  });
  let link = $state("");
  let query = $state("");
  let filter = $state<Filter>("all");
  let selected = $state<string[]>([]);
  let linkInput = $state<HTMLInputElement | null>(null);

  const ver = (v: string) => (/^\d/.test(v) ? `v${v}` : v);
  const linkTrimmed = $derived(link.trim());
  const linkBusy = $derived(!!app.busy[linkTrimmed]);
  const hasModsDir = $derived(!!app.status?.paths.mods_dir);
  const linkLooksOff = $derived(linkTrimmed.length > 0 && !/^https?:\/\//i.test(linkTrimmed));

  async function addLink(e: SubmitEvent) {
    e.preventDefault();
    const url = linkTrimmed;
    if (!url || linkBusy) return;
    if (await app.installFromUrl(url)) link = "";
  }

  async function openModFolder(folder: string) {
    try {
      await api.openFolder({ kind: "mod", folder });
    } catch (e) {
      app.toastError(e);
    }
  }

  const rows = $derived(
    app.installed.map((i: InstalledMod) => {
      const entry = i.marker ? app.byId.get(i.marker.id) : undefined;
      const title = i.marker?.title ?? i.folder;
      return {
        i,
        entry,
        title,
        update: !!entry && entry.version !== i.marker!.version,
      };
    }),
  );

  const counts = $derived({
    all: rows.length,
    enabled: rows.filter((r) => r.i.enabled).length,
    disabled: rows.filter((r) => !r.i.enabled).length,
    updates: rows.filter((r) => r.update).length,
    manual: rows.filter((r) => !r.i.marker).length,
  });

  const visible = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return rows.filter((r) => {
      if (filter === "enabled" && !r.i.enabled) return false;
      if (filter === "disabled" && r.i.enabled) return false;
      if (filter === "updates" && !r.update) return false;
      if (filter === "manual" && r.i.marker) return false;
      if (!q) return true;
      return (
        r.title.toLowerCase().includes(q) ||
        r.i.folder.toLowerCase().includes(q) ||
        (r.i.marker?.id.toLowerCase().includes(q) ?? false) ||
        (r.entry?.author ?? "").toLowerCase().includes(q)
      );
    });
  });

  const installedFolderSet = $derived(new Set(app.installed.map((m) => m.folder)));
  const activeSelected = $derived(selected.filter((f) => installedFolderSet.has(f)));
  const selectedSet = $derived(new Set(activeSelected));
  const visibleFolders = $derived(visible.map((r) => r.i.folder));
  const allVisibleSelected = $derived(
    visibleFolders.length > 0 && visibleFolders.every((f) => selectedSet.has(f)),
  );
  const updatableSelectedIds = $derived(
    rows.filter((r) => selectedSet.has(r.i.folder) && r.update && r.entry).map((r) => r.entry!.id),
  );

  function toggleSelect(folder: string) {
    if (selectedSet.has(folder)) selected = activeSelected.filter((f) => f !== folder);
    else selected = [...activeSelected, folder];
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

  const filtered = $derived(query.trim() !== "" || filter !== "all");
  const chips = $derived<{ id: Filter; label: string; n: number }[]>([
    { id: "all", label: t("filters.all"), n: counts.all },
    { id: "enabled", label: t("installed.enabled"), n: counts.enabled },
    { id: "disabled", label: t("installed.disabled"), n: counts.disabled },
    { id: "updates", label: t("installed.updates"), n: counts.updates },
    { id: "manual", label: t("installed.manual"), n: counts.manual },
  ]);

  function clearFilters() {
    query = "";
    filter = "all";
  }

  const batchPct = $derived(app.batch ? Math.round(batchFraction(app.batch) * 100) : 0);

  const updateBusy = $derived(app.updates.some((u) => !!u.marker && !!app.busy[u.marker.id]));

  // Virtualize large installed lists. Row gap matches `ul { gap: var(--space-2) }` (8px).
  const VIRTUAL_THRESHOLD = 60;
  const ROW_GAP = 8;
  const OVERSCAN = 6;
  const DEFAULT_ROW_HEIGHT = 72;

  const virtualized = $derived(visible.length > VIRTUAL_THRESHOLD);
  let listEl = $state<HTMLUListElement>();
  let viewTop = $state(0);
  let viewBottom = $state(typeof window !== "undefined" ? window.innerHeight : 900);
  let rowHeight = $state(DEFAULT_ROW_HEIGHT);

  const stride = $derived(rowHeight + ROW_GAP);
  const viewportH = $derived(Math.max(1, viewBottom - viewTop));
  const clampedTop = $derived(
    Math.min(viewTop, Math.max(0, visible.length * stride - viewportH)),
  );
  const endIdx = $derived(
    visible.length === 0
      ? -1
      : virtualized
        ? Math.min(visible.length - 1, Math.ceil((clampedTop + viewportH) / stride) + OVERSCAN)
        : visible.length - 1,
  );
  const startIdx = $derived(
    !virtualized || endIdx < 0
      ? 0
      : Math.min(endIdx, Math.max(0, Math.floor(clampedTop / stride) - OVERSCAN)),
  );
  const visibleRows = $derived(virtualized ? visible.slice(startIdx, endIdx + 1) : visible);
  const topPad = $derived(virtualized ? startIdx * stride : 0);
  const bottomPad = $derived(
    virtualized && endIdx < visible.length - 1 ? (visible.length - 1 - endIdx) * stride : 0,
  );

  let prevFilterKey = "";
  $effect(() => {
    const key = `${query}\0${filter}`;
    if (prevFilterKey && prevFilterKey !== key) {
      viewTop = 0;
      viewBottom = typeof window !== "undefined" ? window.innerHeight : 900;
      if (typeof window !== "undefined" && window.scrollY > 0) window.scrollTo(0, 0);
    }
    prevFilterKey = key;
  });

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

  /** Focus Cancel, then return focus to the control that opened the confirm. */
  function confirmFocus(node: HTMLElement) {
    const root = node.closest("li");
    node.focus();
    return {
      destroy() {
        tick().then(() => root?.querySelector<HTMLElement>("[data-confirm-return]")?.focus());
      },
    };
  }

  function onConfirmKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    confirming = null;
  }
</script>

<header class="summary">
  <div class="stats" aria-label={t("installed.summary")}>
    <div class="stat">
      <span class="num">{counts.all}</span>
      <span class="lbl">{t("common.installed")}</span>
    </div>
    <div class="stat">
      <span class="num ok">{counts.enabled}</span>
      <span class="lbl">{t("installed.enabled")}</span>
    </div>
    <div class="stat" class:hot={counts.updates > 0}>
      <span class="num gold">{counts.updates}</span>
      <span class="lbl">{t("installed.updates")}</span>
    </div>
  </div>
  <div class="actions">
    {#if app.updates.length}
      <button type="button" class="btn gold" disabled={app.updatingAll || updateBusy} aria-busy={app.updatingAll} onclick={() => app.updateAll()}>
        {#if app.updatingAll}<span class="spinner" aria-hidden="true"></span>{t("common.updating")}{:else}<Icon name="download" size={15} />{t("installed.updateAll", { count: app.updates.length })}{/if}
      </button>
    {/if}
    <button type="button" class="btn ghost" onclick={() => (healthOpen = true)}>
      <Icon name="check-circle" size={15} />{t("installed.checkHealth")}
    </button>
    <QuickFoldersMenu />
    <button type="button" class="btn ghost" onclick={() => api.openModsFolder().catch((e) => app.toastError(e))}>
      <Icon name="folder-open" size={15} />{t("installed.openMods")}
    </button>
  </div>
</header>

{#if app.batch}
  <div class="batch" role="status" aria-live="polite">
    <div class="batch-top">
      <span class="batch-label">
        <span class="spinner" aria-hidden="true"></span>
        {app.batch.label}{#if app.batch.currentItem}: <strong>{app.batch.currentItem}</strong>{/if}
      </span>
      <span class="batch-count mono">{Math.min(app.batch.current, app.batch.total)} / {app.batch.total}</span>
    </div>
    <div
      class="progress-track lg"
      role="progressbar"
      aria-valuemin="0"
      aria-valuemax={app.batch.total}
      aria-valuenow={Math.min(app.batch.current, app.batch.total)}
      aria-label={t("installed.updateProgress")}
    >
      <div class="progress-fill gold" style="width: {batchPct}%"></div>
    </div>
  </div>
{/if}

{#if heavyOn.length && !heavyTipDismissed}
  <div class="banner warn heavy-tip">
    <Icon name="flame" size={16} />
    <span class="heavy-text">
      {t("installed.heavyTip", {
        count: heavyOn.length,
        names: heavyOn.slice(0, 3).join(", ") + (heavyOn.length > 3 ? " " + t("installed.plusMore", { count: heavyOn.length - 3 }) : ""),
      })}
    </span>
    {#if onperformance}
      <button type="button" class="btn ghost sm" onclick={onperformance}>{t("installed.speedUp")}</button>
    {/if}
    <button type="button" class="btn ghost sm icon-only" aria-label={t("installed.hideTip")} onclick={dismissHeavyTip}>
      <Icon name="x" size={14} />
    </button>
  </div>
{/if}

<form class="addlink" onsubmit={addLink}>
  <label class="addlink-label" for="install-link">
    <Icon name="link" size={15} />{t("installed.fromLink")}
  </label>
  <div class="addlink-row">
    <input
      id="install-link"
      bind:this={linkInput}
      type="text"
      inputmode="url"
      autocomplete="off"
      spellcheck="false"
      placeholder={t("installed.linkPlaceholder")}
      aria-describedby="install-link-hint"
      bind:value={link}
      disabled={linkBusy || !hasModsDir}
    />
    <button class="btn blue" disabled={!link.trim() || linkBusy || !hasModsDir} aria-busy={linkBusy}>
      {#if linkBusy}<span class="spinner" aria-hidden="true"></span>{t("common.installing")}{:else}<Icon name="plus" size={15} />{t("installed.add")}{/if}
    </button>
  </div>
  <p id="install-link-hint" class="hint" class:warn={linkLooksOff}>
    {#if linkLooksOff}
      {t("installed.linkWarn")}
    {:else}
      {t("installed.linkHint")}
    {/if}
  </p>
</form>

{#if !hasModsDir}
  <EmptyState
    tone="warn"
    icon="folder"
    title={t("installed.noModsDir")}
    description={t("installed.noModsDirBody")}
  />
{:else if rows.length === 0}
  <EmptyState
    icon="package"
    title={t("installed.none")}
    description={t("installed.noneBody")}
    actionLabel={t("installed.installFromALink")}
    actionTone="blue"
    onaction={() => linkInput?.focus()}
  />
{:else}
  <div class="toolbar">
    <div class="search">
      <Icon name="search" size={15} class="s-ico" />
      <input
        type="text"
        placeholder={t("installed.search")}
        aria-label={t("installed.search")}
        autocomplete="off"
        bind:value={query}
        onkeydown={(e) => e.key === "Escape" && (query = "")}
      />
      {#if query}
        <button class="clear" type="button" aria-label={t("browse.clearSearch")} onclick={() => (query = "")}>
          <Icon name="x" size={14} />
        </button>
      {/if}
    </div>
    <div class="chips" role="group" aria-label={t("installed.filter")}>
      {#each chips as c (c.id)}
        <button type="button" class="chip" class:on={filter === c.id} aria-pressed={filter === c.id} onclick={() => (filter = c.id)}>
          {c.label}<span class="n">{c.n}</span>
        </button>
      {/each}
    </div>
    {#if visible.length > 0}
      <button type="button" class="btn ghost sm" onclick={toggleSelectVisible}>
        {allVisibleSelected ? t("installed.deselect") : t("bulk.selectAll")}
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

  {#if visible.length === 0}
    <EmptyState
      compact
      icon="filter"
      title={t("installed.noMatch")}
      description={t("installed.noMatchBody")}
      actionLabel={t("filters.clear")}
      actionTone="ghost"
      onaction={clearFilters}
    />
  {:else}
    <ul
      bind:this={listEl}
      style:padding-top={topPad ? `${topPad}px` : undefined}
      style:padding-bottom={bottomPad ? `${bottomPad}px` : undefined}
    >
      {#each visibleRows as r (r.i.folder)}
        {@const busyUpdate = !!r.entry && !!app.busy[r.entry.id]}
        {@const busyRemove = !!app.busy[r.i.folder]}
        {@const rowBusy = busyUpdate || busyRemove}
        <li class:off={!r.i.enabled} class:busy={rowBusy} class:selected={selectedSet.has(r.i.folder)} aria-busy={rowBusy}>
          <div class="row-main" inert={confirming === r.i.folder}>
          <input
            type="checkbox"
            class="sel"
            checked={selectedSet.has(r.i.folder)}
            onchange={() => toggleSelect(r.i.folder)}
            aria-label={t("installed.selectMod", { title: r.title })}
          />
          <label class="switch" title={r.i.enabled ? t("installed.turnOff") : t("installed.turnOn")}>
            <input
              type="checkbox"
              role="switch"
              aria-checked={r.i.enabled}
              aria-label={t("installed.enableMod", { title: r.title })}
              checked={r.i.enabled}
              disabled={rowBusy}
              onchange={(e) => app.setEnabled(r.i.folder, e.currentTarget.checked)}
            />
            <span></span>
          </label>

          <div class="thumbwrap" aria-hidden="true">
            <Thumb src={r.entry?.thumbnail_url} title={r.title} category={r.entry?.categories?.[0]} />
          </div>

          <div class="name">
            <div class="title-line">
              {#if r.entry}
                <button type="button" class="link" onclick={() => onopen(r.entry!)}>{r.title}</button>
              {:else}
                <span class="plain">{r.title}</span>
              {/if}
              {#if !r.i.enabled}<span class="pill"><Icon name="minus" size={11} />{t("installed.disabled")}</span>{/if}
              {#if r.update}<span class="pill warn"><Icon name="arrow-up-right" size={11} />{t("common.update")}</span>{/if}
            </div>
            <small class="meta">
              {#if r.i.marker}
                <span class="mono">{ver(r.i.marker.version)}</span>
                {#if r.update}<span class="to"> → {ver(r.entry!.version)}</span>{/if}
                <span class="sep">·</span>
                <span>{SOURCE_LABEL[r.i.marker.source] ? t(SOURCE_LABEL[r.i.marker.source]) : r.i.marker.source}</span>
              {:else}
                <span>{t("installed.byHand")}</span>
              {/if}
              {#if r.entry?.author}<span class="sep">·</span><span>{t("card.by", { author: r.entry.author })}</span>{/if}
              {#if r.i.folder !== r.title}<span class="sep">·</span><span class="mono">{r.i.folder}</span>{/if}
            </small>
          </div>

          <div class="acts">
            {#if r.update && r.entry}
              <WhatsNew
                compact
                modId={r.entry.id}
                installedVersion={r.i.marker?.version ?? null}
                latestVersion={r.entry.version}
              />
            {/if}
            {#if r.update}
              <button type="button" class="btn gold sm" disabled={busyUpdate || app.updatingAll} aria-busy={busyUpdate} onclick={() => app.install(r.entry!.id)}>
                {#if busyUpdate}
                  <span class="spinner" aria-hidden="true"></span>{t("common.updating")}
                {:else if app.updatingAll}
                  <Icon name="clock" size={13} />{t("installed.queued")}
                {:else}
                  <Icon name="download" size={13} />{t("lovely.updateTo", { version: r.entry!.version })}
                {/if}
              </button>
            {/if}
            <button
              type="button"
              class="btn ghost sm icon-only"
              title={t("installed.openFolder")}
              aria-label={t("installed.openFolderAria", { title: r.title })}
              disabled={rowBusy}
              onclick={() => openModFolder(r.i.folder)}
            >
              <Icon name="folder" size={15} />
            </button>
            <button
              type="button"
              class="btn ghost sm icon-only"
              title={t("installed.modSettings")}
              aria-label={t("installed.configure", { title: r.title })}
              disabled={rowBusy}
              onclick={() => (configFor = { folder: r.i.folder, title: r.title })}
            >
              <Icon name="sliders" size={15} />
            </button>
            <button type="button" class="btn ghost sm" data-confirm-return disabled={rowBusy} aria-label={t("installed.removeAria", { title: r.title })} onclick={() => (confirming = r.i.folder)}>
              {#if busyRemove}<span class="spinner" aria-hidden="true"></span>{t("task.removing")}{:else}<Icon name="trash" size={14} />{t("common.remove")}{/if}
            </button>
          </div>
          </div>

          {#if confirming === r.i.folder}
            {@const q = t("installed.confirmQ").split("{title}")}
            <div class="confirm" role="alertdialog" aria-label={t("installed.confirmAria", { title: r.title })} tabindex="-1" onkeydown={onConfirmKeydown}>
              <span class="q"><Icon name="alert-triangle" size={15} />{q[0]}<strong>{r.title}</strong>{q[1] ?? ""}</span>
              <span class="btns">
                <button type="button" class="btn danger sm" onclick={() => { confirming = null; app.uninstall(r.i.folder); }}>
                  <Icon name="trash" size={14} />{t("bulk.confirmRemove")}
                </button>
                <button type="button" class="btn ghost sm" use:confirmFocus onclick={() => (confirming = null)}>{t("common.cancel")}</button>
              </span>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    {#if filtered}
      <p class="muted foot">{t("installed.showing", { shown: visible.length, total: counts.all })}</p>
    {/if}
  {/if}
{/if}

{#if configFor}
  <ModConfigDialog folder={configFor.folder} title={configFor.title} onclose={() => (configFor = null)} />
{/if}

{#if healthOpen}
  <HealthCheckDialog onclose={() => (healthOpen = false)} />
{/if}

<style>
  .heavy-tip {
    margin-bottom: var(--space-3);
    font-size: 0.88rem;
  }
  .heavy-text {
    flex: 1;
    min-width: 0;
  }
  .summary {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
    margin-bottom: var(--space-3);
  }
  .stats {
    display: flex;
    gap: var(--space-2);
  }
  .stat {
    display: flex;
    align-items: baseline;
    gap: 6px;
    padding: 6px 12px;
    border-radius: var(--radius-md);
    background: var(--panel);
    border: 1px solid var(--line);
  }
  .stat.hot {
    border-color: var(--gold-border);
    background: var(--gold-soft);
  }
  .num {
    font-size: 1.15rem;
    font-weight: 800;
    font-variant-numeric: tabular-nums;
  }
  .num.ok {
    color: var(--green-text);
  }
  .num.gold {
    color: var(--gold-text);
  }
  .lbl {
    font-size: 0.78rem;
    color: var(--muted);
    font-weight: 600;
  }
  .actions {
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .batch {
    background: var(--gold-soft);
    border: 1px solid var(--gold-border);
    border-radius: var(--radius-md);
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .batch-top {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
    align-items: center;
    font-size: 0.9rem;
    color: var(--gold-text);
  }
  .batch-label {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .batch-count {
    font-weight: 700;
    flex: none;
  }

  .addlink {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .addlink-label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }
  .addlink-row {
    display: flex;
    gap: var(--space-2);
  }
  .addlink-row input {
    flex: 1;
    min-width: 0;
  }
  .hint {
    margin: 0;
    font-size: 0.78rem;
    color: var(--muted);
  }
  .hint.warn {
    color: var(--gold-text);
  }

  .toolbar {
    display: flex;
    gap: var(--space-3);
    align-items: center;
    flex-wrap: wrap;
    margin-bottom: var(--space-3);
  }
  .search {
    position: relative;
    flex: 1 1 260px;
    min-width: 0;
    max-width: 420px;
  }
  .search input {
    width: 100%;
    padding-left: 2.2rem;
    padding-right: 2.2rem;
  }
  .search :global(.s-ico) {
    position: absolute;
    left: 12px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--muted);
    pointer-events: none;
  }
  .clear {
    position: absolute;
    right: 6px;
    top: 50%;
    transform: translateY(-50%);
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .clear:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  .chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .chip .n {
    font-size: 0.72rem;
    font-variant-numeric: tabular-nums;
    opacity: 0.75;
  }

  ul {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  li {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--space-3);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: 10px 14px;
    box-shadow: var(--shadow-card);
    contain: layout style;
    transition:
      border-color var(--dur-fast) var(--ease-out),
      background-color var(--dur-fast) var(--ease-out);
  }
  li:hover {
    border-color: var(--line-hi);
  }
  li.off {
    background: var(--bg-subtle);
    border-style: dashed;
  }
  li.off .thumbwrap {
    filter: grayscale(0.85) brightness(0.8);
  }
  li.off .link,
  li.off .plain {
    color: var(--muted);
  }
  li.busy {
    border-color: var(--gold-border);
  }
  li.selected {
    border-color: var(--blue-border);
    background: var(--blue-soft);
  }
  li:has(:global(.whatsnew.open)) {
    z-index: 4;
  }
  .sel {
    width: 16px;
    height: 16px;
    margin: 0;
    accent-color: var(--blue);
    cursor: pointer;
    flex: none;
  }
  .row-main {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex: 1;
    min-width: 0;
  }

  .thumbwrap {
    flex: none;
    width: 72px;
  }
  .thumbwrap :global(.thumb) {
    border-radius: var(--radius-sm);
  }
  .thumbwrap :global(.mono-mark) {
    font-size: 1.05rem;
  }
  .thumbwrap :global(.pip),
  .thumbwrap :global(.watermark) {
    display: none;
  }
  .thumbwrap :global(.emblem::after) {
    inset: 3px;
  }

  .name {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .title-line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .meta {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 0.8rem;
  }
  .meta .sep {
    margin: 0 4px;
    opacity: 0.6;
  }
  .meta .to {
    color: var(--gold-text);
  }
  .link,
  .plain {
    background: none;
    border: none;
    color: var(--text);
    padding: 0;
    font: inherit;
    font-weight: 700;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .link {
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }

  .acts {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }

  /* Confirmation overlays the row's own action area, so nothing reflows. */
  .confirm {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 0 14px;
    border-radius: inherit;
    background: linear-gradient(90deg, var(--panel) 0%, #2a1a1f 100%);
    border: 1px solid var(--red-border);
    z-index: 1;
    animation: bmm-fade-in var(--dur-fast) var(--ease-out) both;
  }
  .confirm .q {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    color: var(--red-text);
    font-size: 0.9rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .confirm .btns {
    display: flex;
    gap: 6px;
    flex: none;
  }

  .foot {
    margin: var(--space-3) 0 0;
    font-size: 0.8rem;
    text-align: center;
  }

  @media (max-width: 820px) {
    .row-main {
      flex-wrap: wrap;
    }
    .name {
      flex: 1 1 calc(100% - 180px);
    }
    .acts {
      flex: 1 1 100%;
      justify-content: flex-end;
      padding-top: 6px;
      border-top: 1px solid var(--line-subtle);
    }
    .confirm {
      flex-wrap: wrap;
      padding: 8px 14px;
      justify-content: center;
    }
    .stats {
      flex-wrap: wrap;
    }
  }
</style>
