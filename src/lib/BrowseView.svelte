<script module lang="ts">
  import type { ModEntry } from "./types";

  // Matches `.grid`: `repeat(auto-fill, minmax(240px, 1fr))` and `gap: 14px`.
  const MIN_COL = 240;
  const GAP = 14;
  const OVERSCAN = 2;
  const DEFAULT_ROW_HEIGHT = 340;

  const collator = new Intl.Collator();
  const searchCache = new WeakMap<ModEntry, string>();

  function searchText(m: ModEntry): string {
    let s = searchCache.get(m);
    if (s === undefined) {
      s = `${m.title}\0${m.author}\0${m.summary}`.toLowerCase();
      searchCache.set(m, s);
    }
    return s;
  }
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import BrowseFilterBar from "./BrowseFilterBar.svelte";
  import EmptyState from "./EmptyState.svelte";
  import { isCompatibleWithEnabled, MONTH_SECS, type InstallFilter } from "./filters";
  import Icon from "./Icon.svelte";
  import ModCard from "./ModCard.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { app } from "./state.svelte";

  let { onopen }: { onopen: (m: ModEntry) => void } = $props();

  type SourceFilter = "all" | "bmi" | "thunderstore" | "github";
  type SortBy = "updated" | "name" | "downloads";
  type QuickView = "all" | "favorites" | "fresh" | "recent" | "popular" | "community";

  let query = $state("");
  let source = $state<SourceFilter>("all");
  let sort = $state<SortBy>("updated");
  let savedSort = $state<SortBy | null>(null);
  let view = $state<QuickView>("all");
  let installFilter = $state<InstallFilter>("all");
  let compatibleOnly = $state(false);
  let selectedTags = $state<string[]>([]);
  let searchEl = $state<HTMLInputElement | null>(null);
  const WEEK = 7 * 86400;

  const mods = $derived(app.browseMods);
  const communityCount = $derived(mods.reduce((n, m) => n + (m.made_with_app ? 1 : 0), 0));
  const allCategories = $derived(
    [...app.categoryCounts.entries()]
      .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
      .map(([name]) => name),
  );

  const hasActiveFilters = $derived(
    query.trim().length > 0 ||
      source !== "all" ||
      view !== "all" ||
      installFilter !== "all" ||
      compatibleOnly ||
      selectedTags.length > 0,
  );

  const sortedMods = $derived.by(() => {
    const list = mods.slice();
    if (sort === "name") {
      list.sort((a, b) => collator.compare(a.title, b.title));
    } else if (sort === "downloads") {
      list.sort((a, b) => (b.downloads ?? 0) - (a.downloads ?? 0));
    } else {
      list.sort((a, b) => (b.updated_at ?? 0) - (a.updated_at ?? 0));
    }
    return list;
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const tags = selectedTags.map((t) => t.toLowerCase());
    if (
      view === "all" &&
      source === "all" &&
      installFilter === "all" &&
      !compatibleOnly &&
      tags.length === 0 &&
      !q
    ) {
      return sortedMods;
    }
    const favs = view === "favorites" ? app.favorites : null;
    const now = Date.now() / 1000;
    const freshCutoff = view === "fresh" ? now - WEEK : 0;
    const recentCutoff = view === "recent" ? now - MONTH_SECS : 0;
    const enabledMods = compatibleOnly ? app.installed.filter((m) => m.enabled) : [];
    const out: ModEntry[] = [];
    for (const m of sortedMods) {
      if (favs && !favs.has(m.id)) continue;
      if (view === "fresh" && (m.updated_at ?? 0) <= freshCutoff) continue;
      if (view === "recent" && (m.updated_at ?? 0) <= recentCutoff) continue;
      if (view === "popular" && (m.downloads ?? 0) <= 0) continue;
      if (view === "community" && !m.made_with_app) continue;
      if (source !== "all" && m.source !== source) continue;
      if (installFilter !== "all") {
        const inst = app.installedById.get(m.id);
        if (installFilter === "installed" && !inst) continue;
        if (installFilter === "not_installed" && inst) continue;
        if (installFilter === "needs_update" && (!inst?.marker || inst.marker.version === m.version)) continue;
      }
      if (compatibleOnly && !isCompatibleWithEnabled(m, enabledMods, app.byId)) continue;
      if (tags.length > 0) {
        const cats = m.categories.map((c) => c.toLowerCase());
        if (!tags.every((tag) => cats.includes(tag))) continue;
      }
      if (q && !searchText(m).includes(q) && !m.categories.some((c) => c.toLowerCase().includes(q))) continue;
      out.push(m);
    }
    return out;
  });

  let listEl = $state<HTMLDivElement>();
  let gridEl = $state<HTMLDivElement>();
  let containerWidth = $state(typeof window !== "undefined" ? Math.max(320, window.innerWidth - 40) : 1000);
  let viewTop = $state(0);
  let viewBottom = $state(typeof window !== "undefined" ? window.innerHeight : 900);
  let estRowHeight = $state(DEFAULT_ROW_HEIGHT);
  let measureTick = $state(0);
  const rowHeights = new Map<number, number>();

  const cols = $derived(Math.max(1, Math.floor((containerWidth + GAP) / (MIN_COL + GAP))));
  const rowCount = $derived(Math.ceil(filtered.length / cols));

  const layout = $derived.by(() => {
    void measureTick;
    const n = rowCount;
    const tops = new Float64Array(n + 1);
    const est = estRowHeight;
    let y = 0;
    for (let r = 0; r < n; r++) {
      tops[r] = y;
      const h = rowHeights.get(r) ?? est;
      y += h + (r < n - 1 ? GAP : 0);
    }
    tops[n] = y;
    return { tops, totalHeight: y };
  });

  const firstVisibleRow = $derived.by(() => {
    const n = rowCount;
    if (n === 0) return 0;
    const { tops } = layout;
    let lo = 0;
    let hi = n - 1;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (tops[mid + 1] <= viewTop) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  });

  const startRow = $derived(rowCount === 0 ? 0 : Math.max(0, firstVisibleRow - OVERSCAN));

  const endRow = $derived.by(() => {
    const n = rowCount;
    if (n === 0) return -1;
    const { tops } = layout;
    let lastVis = firstVisibleRow;
    while (lastVis + 1 < n && tops[lastVis + 1] < viewBottom) {
      lastVis++;
    }
    return Math.min(n - 1, lastVis + OVERSCAN);
  });

  const offsetY = $derived(startRow < layout.tops.length ? layout.tops[startRow] : 0);

  const visibleMods = $derived(
    endRow < startRow ? [] : filtered.slice(startRow * cols, (endRow + 1) * cols),
  );

  let prevFilterKey: string | null = null;
  $effect(() => {
    const key = `${query}\0${source}\0${sort}\0${view}\0${installFilter}\0${compatibleOnly ? 1 : 0}\0${selectedTags.join("\0")}`;
    if (prevFilterKey !== null && prevFilterKey !== key) {
      rowHeights.clear();
      measureTick++;
      viewTop = 0;
      viewBottom = typeof window !== "undefined" ? window.innerHeight : 900;
      if (typeof window !== "undefined" && window.scrollY > 0) {
        window.scrollTo(0, 0);
      }
    }
    prevFilterKey = key;
  });

  let prevFilteredRef: ModEntry[] | null = null;
  $effect(() => {
    const list = filtered;
    if (prevFilteredRef !== null && prevFilteredRef !== list) {
      rowHeights.clear();
      measureTick++;
    }
    prevFilteredRef = list;
  });

  $effect(() => {
    const el = listEl;
    if (!el) return;

    let raf = 0;
    let lastWidth = untrack(() => containerWidth);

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

    const updateWidth = (w: number) => {
      if (w > 0 && Math.abs(w - lastWidth) >= 1) {
        lastWidth = w;
        rowHeights.clear();
        const nextCols = Math.max(1, Math.floor((w + GAP) / (MIN_COL + GAP)));
        const colW = (w - (nextCols - 1) * GAP) / nextCols;
        estRowHeight = Math.max(240, Math.round((colW - 20) * (9 / 16) + 176));
        containerWidth = w;
        measureTick++;
        syncViewport();
      }
    };

    updateWidth(el.clientWidth);
    syncViewport();

    const ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (entry) updateWidth(entry.contentRect.width);
    });
    ro.observe(el);
    window.addEventListener("scroll", onScrollOrResize, { passive: true });
    window.addEventListener("resize", onScrollOrResize, { passive: true });

    return () => {
      ro.disconnect();
      window.removeEventListener("scroll", onScrollOrResize);
      window.removeEventListener("resize", onScrollOrResize);
      if (raf) cancelAnimationFrame(raf);
    };
  });

  $effect(() => {
    const g = gridEl;
    const start = startRow;
    const end = endRow;
    const c = cols;
    void visibleMods;
    void containerWidth;
    if (!g || end < start) return;

    untrack(() => {
      const children = g.children;
      let changed = false;
      let sumH = 0;
      let countH = 0;
      let scrollAdjust = 0;
      const currentViewTop = viewTop;
      const tops = layout.tops;
      const currentEst = estRowHeight;
      const wasSparse = rowHeights.size === 0;

      for (let r = start; r <= end; r++) {
        const idx = (r - start) * c;
        const child = children[idx] as HTMLElement | undefined;
        if (!child) break;
        const h = child.getBoundingClientRect().height;
        if (h <= 0) continue;
        const prev = rowHeights.get(r);
        const oldH = prev ?? currentEst;
        if (prev === undefined || Math.abs(h - prev) > 0.5) {
          rowHeights.set(r, h);
          changed = true;
          if (r < tops.length && tops[r] + oldH <= currentViewTop && window.scrollY > 0) {
            scrollAdjust += h - oldH;
          }
        }
        sumH += h;
        countH++;
      }

      if (wasSparse && countH > 0 && start === 0) {
        const avg = Math.round(sumH / countH);
        if (Math.abs(avg - currentEst) > 1) {
          estRowHeight = avg;
          changed = true;
        }
      }

      if (scrollAdjust !== 0) {
        window.scrollBy(0, scrollAdjust);
      }
      if (changed) {
        measureTick++;
      }
    });
  });

  function selectView(next: QuickView) {
    const forces = next === "popular" || next === "recent";
    const currentForces = view === "popular" || view === "recent";
    if (forces && !currentForces) savedSort = sort;
    if (!forces && currentForces && savedSort) {
      sort = savedSort;
      savedSort = null;
    }
    if (next === "popular") sort = "downloads";
    if (next === "recent") sort = "updated";
    view = next;
  }

  function onSortChange(e: Event) {
    sort = (e.currentTarget as HTMLSelectElement).value as SortBy;
    savedSort = null;
  }

  function clearSearch() {
    query = "";
    searchEl?.focus();
  }

  function clearFilters() {
    query = "";
    source = "all";
    view = "all";
    installFilter = "all";
    compatibleOnly = false;
    selectedTags = [];
    if (savedSort) {
      sort = savedSort;
      savedSort = null;
    }
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (e.key !== "/" || e.ctrlKey || e.metaKey || e.altKey) return;
    const target = e.target as HTMLElement | null;
    if (
      target &&
      (target.tagName === "INPUT" ||
        target.tagName === "TEXTAREA" ||
        target.tagName === "SELECT" ||
        target.isContentEditable)
    ) {
      return;
    }
    if (document.querySelector('[role="dialog"]')) return;
    e.preventDefault();
    searchEl?.focus();
    searchEl?.select();
  }

  function onSearchKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (query) {
        e.preventDefault();
        query = "";
      } else {
        searchEl?.blur();
      }
    }
  }
</script>

<svelte:window onkeydown={onWindowKeydown} />

<div class="toolbar">
  <div class="bar">
    <div class="search-wrap">
      <span class="search-icon" aria-hidden="true">
        <Icon name="search" size={16} />
      </span>
      <input
        bind:this={searchEl}
        type="search"
        class="search"
        placeholder="Search mods by title, author, or description..."
        aria-label="Search mods"
        bind:value={query}
        onkeydown={onSearchKeydown}
      />
      {#if query}
        <button
          type="button"
          class="clear-btn"
          aria-label="Clear search"
          title="Clear search"
          onclick={clearSearch}
        >
          <Icon name="x" size={14} />
        </button>
      {:else}
        <kbd class="kbd" aria-hidden="true" title="Press / to focus search">/</kbd>
      {/if}
    </div>

    <div class="select-group">
      <div class="select-wrap">
        <span class="select-icon" aria-hidden="true"><Icon name="filter" size={14} /></span>
        <select bind:value={source} aria-label="Filter by source">
          <option value="all">All sources</option>
          <option value="bmi">Mod Index</option>
          <option value="thunderstore">Thunderstore</option>
          <option value="github">GitHub</option>
        </select>
      </div>

      <div class="select-wrap">
        <span class="select-icon" aria-hidden="true"><Icon name="sort" size={14} /></span>
        <select value={sort} onchange={onSortChange} aria-label="Sort mods">
          <option value="updated">Recently updated</option>
          <option value="name">Name (A–Z)</option>
          <option value="downloads">Most downloads</option>
        </select>
      </div>
    </div>
  </div>

  <div class="filter-rows">
    <div class="views" role="group" aria-label="Quick views">
      <button
        type="button"
        class="chip"
        class:on={view === "all"}
        aria-pressed={view === "all"}
        onclick={() => selectView("all")}
      >
        <Icon name="spade" size={13} />
        <span>Everything</span>
      </button>
      <button
        type="button"
        class="chip"
        class:on={view === "favorites"}
        aria-pressed={view === "favorites"}
        onclick={() => selectView("favorites")}
      >
        <Icon name={view === "favorites" ? "star-filled" : "star"} size={14} />
        <span>Favorites</span>
        {#if app.favorites.size}
          <span class="chip-count">{app.favorites.size}</span>
        {/if}
      </button>
      <button
        type="button"
        class="chip"
        class:on={view === "fresh"}
        aria-pressed={view === "fresh"}
        onclick={() => selectView("fresh")}
      >
        <Icon name="flame" size={14} />
        <span>Fresh this week</span>
      </button>
      <button
        type="button"
        class="chip"
        class:on={view === "recent"}
        aria-pressed={view === "recent"}
        onclick={() => selectView("recent")}
      >
        <Icon name="clock" size={14} />
        <span>Recently updated</span>
      </button>
      <button
        type="button"
        class="chip"
        class:on={view === "popular"}
        aria-pressed={view === "popular"}
        onclick={() => selectView("popular")}
      >
        <Icon name="trending-up" size={14} />
        <span>Most downloaded</span>
      </button>
      <button
        type="button"
        class="chip"
        class:on={view === "community"}
        aria-pressed={view === "community"}
        title="Mods people made in the Create tab and shared"
        onclick={() => selectView("community")}
      >
        <Icon name="sparkles" size={14} />
        <span>Community creations</span>
        {#if communityCount}
          <span class="chip-count">{communityCount}</span>
        {/if}
      </button>
    </div>

    <BrowseFilterBar
      bind:installFilter
      bind:compatibleOnly
      bind:selectedTags
      {allCategories}
      hasActive={hasActiveFilters}
      onclear={clearFilters}
    />
  </div>
</div>

{#if app.index && app.indexError}
  <div class="banner warn stale-index" role="alert">
    <Icon name="alert-triangle" size={16} />
    <span class="stale-copy">
      <strong>Couldn't refresh the mod list.</strong>
      Showing the last copy. {app.indexError}
    </span>
    <button type="button" class="btn gold sm" disabled={app.loadingIndex} onclick={() => app.loadIndex(true, { toast: false })}>
      Try again
    </button>
  </div>
{/if}

{#if app.loadingIndex && !app.index}
  <div class="grid" aria-busy="true" aria-label="Loading mods">
    <Skeleton variant="card" count={12} />
  </div>
{:else if app.indexError && !app.index}
  <EmptyState
    icon="alert-circle"
    tone="error"
    title="Couldn't load the mod list"
    description={app.indexError}
    actionLabel="Try again"
    actionTone="red"
    onaction={() => app.loadIndex(true, { toast: false })}
  />
{:else if filtered.length === 0}
  {#if view === "favorites" && !app.favorites.size && !query.trim() && source === "all" && installFilter === "all" && !compatibleOnly && selectedTags.length === 0}
    <EmptyState
      icon="star"
      title="No favorites yet"
      description="Click the star on any mod card to save it here for quick access."
      actionLabel="Browse all mods"
      actionTone="blue"
      onaction={clearFilters}
    />
  {:else if view === "community" && communityCount === 0}
    <EmptyState
      icon="sparkles"
      title="No community creations yet"
      description="Make a joker in the Create tab and press Share. It shows up here for everyone."
      actionLabel="Browse all mods"
      actionTone="blue"
      onaction={clearFilters}
    />
  {:else}
    <EmptyState
      icon="search"
      title="No mods match your filters"
      description="Try adjusting your search keywords or resetting the active filters."
      actionLabel="Clear filters"
      actionTone="blue"
      onaction={clearFilters}
    />
  {/if}
{:else}
  <div class="results-bar">
    <p class="count">
      {#if hasActiveFilters}
        Showing <strong>{filtered.length}</strong> of {mods.length} mods
      {:else}
        <strong>{filtered.length}</strong> mods available
      {/if}
    </p>
    {#if hasActiveFilters}
      <button type="button" class="reset-link" onclick={clearFilters}>
        <Icon name="x" size={13} />
        <span>Clear filters</span>
      </button>
    {/if}
  </div>

  <div class="vlist" bind:this={listEl} style:height="{layout.totalHeight}px">
    <div
      class="grid vgrid"
      bind:this={gridEl}
      style:--cols={cols}
      style:transform="translate3d(0, {offsetY}px, 0)"
    >
      {#each visibleMods as mod (mod.id)}
        <ModCard {mod} {onopen} />
      {/each}
    </div>
  </div>
{/if}

<style>
  .toolbar {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-bottom: 14px;
  }

  .stale-index {
    margin-bottom: 14px;
    align-items: flex-start;
  }

  .stale-copy {
    flex: 1;
    min-width: 0;
    line-height: 1.45;
  }

  .stale-copy strong {
    font-weight: 700;
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .search-wrap {
    position: relative;
    flex: 1 1 280px;
    min-width: 0;
    display: flex;
    align-items: center;
  }

  .search-icon {
    position: absolute;
    left: 12px;
    color: var(--muted);
    display: inline-flex;
    pointer-events: none;
    transition: color var(--dur-fast) var(--ease-out);
  }

  .search-wrap:focus-within .search-icon {
    color: var(--blue);
  }

  .search {
    width: 100%;
    padding-left: 38px;
    padding-right: 38px;
  }

  .search::-webkit-search-cancel-button {
    -webkit-appearance: none;
    appearance: none;
  }

  .clear-btn {
    position: absolute;
    right: 6px;
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border: none;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .clear-btn:hover {
    background: var(--surface-hover);
    color: var(--text);
  }

  .kbd {
    position: absolute;
    right: 10px;
    display: inline-grid;
    place-items: center;
    min-width: 22px;
    height: 22px;
    padding: 0 5px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--line-hi);
    background: var(--panel);
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 0.72rem;
    font-weight: 700;
    line-height: 1;
    pointer-events: none;
    box-shadow: 0 1px 0 rgb(0 0 0 / 0.35);
  }

  .select-group {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: 0 1 auto;
  }

  .select-wrap {
    position: relative;
    display: flex;
    align-items: center;
  }

  .select-icon {
    position: absolute;
    left: 11px;
    color: var(--muted);
    display: inline-flex;
    pointer-events: none;
  }

  .select-wrap select {
    padding-left: 32px;
    padding-right: 26px;
    cursor: pointer;
  }

  .filter-rows {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .views {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    align-items: center;
  }

  .chip-count {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 1.25em;
    padding: 0 5px;
    border-radius: var(--radius-pill);
    background: rgb(255 255 255 / 0.14);
    font-size: 0.72rem;
    font-weight: 800;
  }

  .results-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
    min-height: 24px;
  }

  .count {
    color: var(--muted);
    font-size: 0.82rem;
    margin: 0;
    font-variant-numeric: tabular-nums;
  }

  .count strong {
    color: var(--text-2);
    font-weight: 700;
  }

  .reset-link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    background: none;
    border: none;
    color: var(--blue-text);
    font: inherit;
    font-size: 0.8rem;
    font-weight: 600;
    padding: 3px 8px;
    border-radius: var(--radius-xs);
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .reset-link:hover {
    background: var(--blue-soft);
    color: #ffffff;
  }

  .vlist {
    position: relative;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 14px;
  }

  .vgrid {
    position: absolute;
    inset: 0 0 auto 0;
    grid-template-columns: repeat(var(--cols, 4), minmax(0, 1fr));
    will-change: transform;
  }

  @media (max-width: 780px) {
    .select-group {
      width: 100%;
    }

    .select-wrap {
      flex: 1 1 0;
      min-width: 0;
    }

    .select-wrap select {
      width: 100%;
    }
  }
</style>
