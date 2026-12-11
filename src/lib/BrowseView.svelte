<script lang="ts">
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import ModCard from "./ModCard.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { app } from "./state.svelte";
  import type { ModEntry } from "./types";

  let { onopen }: { onopen: (m: ModEntry) => void } = $props();

  type SourceFilter = "all" | "bmi" | "thunderstore" | "github";
  type SortBy = "updated" | "name" | "downloads";
  type QuickView = "all" | "favorites" | "fresh" | "popular";

  let query = $state("");
  let category = $state("all");
  let source = $state<SourceFilter>("all");
  let sort = $state<SortBy>("updated");
  let savedSortBeforePopular = $state<SortBy | null>(null);
  let shown = $state(60);
  let view = $state<QuickView>("all");
  let searchEl = $state<HTMLInputElement | null>(null);
  const WEEK = 7 * 86400;

  const mods = $derived((app.index?.mods ?? []).filter((m) => m.source !== "builtin" && m.source !== "url"));

  // top categories, most used first
  const categories = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const m of mods) for (const c of m.categories) counts.set(c, (counts.get(c) ?? 0) + 1);
    return [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, 10).map(([c]) => c);
  });

  const hasActiveFilters = $derived(
    query.trim().length > 0 || category !== "all" || source !== "all" || view !== "all",
  );

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const now = Date.now() / 1000;
    const list = mods.filter(
      (m) =>
        (view !== "favorites" || app.favorites.has(m.id)) &&
        (view !== "fresh" || (m.updated_at ?? 0) > now - WEEK) &&
        (view !== "popular" || (m.downloads ?? 0) > 0) &&
        (source === "all" || m.source === source) &&
        (category === "all" || m.categories.includes(category)) &&
        (!q || m.title.toLowerCase().includes(q) || m.author.toLowerCase().includes(q) || m.summary.toLowerCase().includes(q)),
    );
    const by = {
      updated: (a: ModEntry, b: ModEntry) => (b.updated_at ?? 0) - (a.updated_at ?? 0),
      name: (a: ModEntry, b: ModEntry) => a.title.localeCompare(b.title),
      downloads: (a: ModEntry, b: ModEntry) => (b.downloads ?? 0) - (a.downloads ?? 0),
    }[sort];
    return list.sort(by);
  });

  // reset paging whenever the filters change
  $effect(() => {
    void [query, category, source, sort, view];
    shown = 60;
  });

  function selectView(next: QuickView) {
    if (next === "popular" && view !== "popular") {
      savedSortBeforePopular = sort;
      sort = "downloads";
    } else if (next !== "popular" && view === "popular" && savedSortBeforePopular) {
      sort = savedSortBeforePopular;
      savedSortBeforePopular = null;
    }
    view = next;
  }

  function onSortChange(e: Event) {
    sort = (e.currentTarget as HTMLSelectElement).value as SortBy;
    savedSortBeforePopular = null;
  }

  function clearSearch() {
    query = "";
    searchEl?.focus();
  }

  function clearFilters() {
    query = "";
    category = "all";
    source = "all";
    view = "all";
    if (savedSortBeforePopular) {
      sort = savedSortBeforePopular;
      savedSortBeforePopular = null;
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

  function more(node: HTMLElement) {
    const io = new IntersectionObserver((e) => e[0].isIntersecting && (shown += 60), { rootMargin: "600px" });
    io.observe(node);
    return { destroy: () => io.disconnect() };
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
        class:on={view === "popular"}
        aria-pressed={view === "popular"}
        onclick={() => selectView("popular")}
      >
        <Icon name="trending-up" size={14} />
        <span>Most downloaded</span>
      </button>
    </div>

    {#if categories.length}
      <div class="chips" role="group" aria-label="Categories">
        <button
          type="button"
          class="chip cat"
          class:on={category === "all"}
          aria-pressed={category === "all"}
          onclick={() => (category = "all")}
        >
          All categories
        </button>
        {#each categories as c (c)}
          <button
            type="button"
            class="chip cat"
            class:on={category === c}
            aria-pressed={category === c}
            onclick={() => (category = c)}
          >
            {c}
          </button>
        {/each}
      </div>
    {/if}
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
  {#if view === "favorites" && !app.favorites.size && !query.trim() && category === "all" && source === "all"}
    <EmptyState
      icon="star"
      title="No favorites yet"
      description="Click the star on any mod card to save it here for quick access."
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

  <div class="grid">
    {#each filtered.slice(0, shown) as mod (mod.id)}
      <ModCard {mod} {onopen} />
    {/each}
  </div>
  {#if shown < filtered.length}<div use:more class="sentinel"></div>{/if}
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

  /* hide native WebKit search clear button so our custom Icon button is the sole clear control */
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

  .views,
  .chips {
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

  .chip.cat {
    font-size: 0.8rem;
    padding: 0.28rem 0.72rem;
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

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 14px;
  }

  .sentinel {
    height: 1px;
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
