<script lang="ts">
  import BrowseFilterBar from "./BrowseFilterBar.svelte";
  import {
    filterMods,
    hasActiveFilters,
    sortedCategories,
    type BrowseViewMode,
    type InstallFilter,
    type SortMode,
    type SourceFilter,
  } from "./filters";
  import ModCard from "./ModCard.svelte";
  import { app } from "./state.svelte";
  import type { ModEntry } from "./types";

  let { onopen }: { onopen: (m: ModEntry) => void } = $props();

  let query = $state("");
  let source = $state<SourceFilter>("all");
  let sort = $state<SortMode>("updated");
  let shown = $state(60);
  let view = $state<BrowseViewMode>("all");
  let installFilter = $state<InstallFilter>("all");
  let compatibleOnly = $state(false);
  let selectedTags = $state<string[]>([]);

  const mods = $derived((app.index?.mods ?? []).filter((m) => m.source !== "builtin" && m.source !== "url"));

  // all categories, most used first
  const allCategories = $derived(sortedCategories(mods));

  const activeFilters = $derived(
    hasActiveFilters({ query, source, view, installFilter, compatibleOnly, selectedTags }),
  );

  const filtered = $derived(
    filterMods(mods, {
      view,
      source,
      sort,
      query,
      installFilter,
      compatibleOnly,
      selectedTags,
      favorites: app.favorites,
      installed: app.installed,
      installedById: app.installedById,
      indexById: app.byId,
    }),
  );

  function clearFilters() {
    query = "";
    source = "all";
    view = "all";
    installFilter = "all";
    compatibleOnly = false;
    selectedTags = [];
  }

  // reset paging whenever the filters change
  $effect(() => {
    void [query, source, sort, view, installFilter, compatibleOnly, selectedTags.join("\0")];
    shown = 60;
  });

  function more(node: HTMLElement) {
    const io = new IntersectionObserver((e) => e[0].isIntersecting && (shown += 60), { rootMargin: "600px" });
    io.observe(node);
    return { destroy: () => io.disconnect() };
  }
</script>

<div class="bar">
  <input class="search" placeholder="search mods, authors, or tags..." bind:value={query} />
  <select bind:value={source} aria-label="source">
    <option value="all">all sources</option>
    <option value="bmi">mod index</option>
    <option value="thunderstore">thunderstore</option>
    <option value="github">found on github</option>
  </select>
  <select bind:value={sort} aria-label="sort">
    <option value="updated">recently updated</option>
    <option value="name">name</option>
    <option value="downloads">most downloads</option>
  </select>
</div>

<div class="views">
  <button class="chip" class:on={view === "all"} onclick={() => (view = "all")}>everything</button>
  <button class="chip" class:on={view === "favorites"} onclick={() => (view = "favorites")}>★ favorites {app.favorites.size ? `(${app.favorites.size})` : ""}</button>
  <button class="chip" class:on={view === "fresh"} onclick={() => (view = "fresh")}>🔥 fresh this week</button>
  <button class="chip" class:on={view === "recent"} onclick={() => (view = "recent")}>🕒 recently updated</button>
  <button class="chip" class:on={view === "popular"} onclick={() => (view = "popular")}>📈 most downloaded</button>
</div>

<BrowseFilterBar
  bind:installFilter
  bind:compatibleOnly
  bind:selectedTags
  {allCategories}
  hasActive={activeFilters}
  onclear={clearFilters}
/>

{#if app.loadingIndex && !app.index}
  <div class="grid">
    {#each Array(12) as _}<div class="skeleton"></div>{/each}
  </div>
{:else if app.indexError && !app.index}
  <div class="empty">
    <p>couldn't load the mod list: {app.indexError}</p>
    <button class="btn red" onclick={() => app.loadIndex(true)}>try again</button>
  </div>
{:else if filtered.length === 0}
  <div class="empty">
    <p>{view === "favorites" && !app.favorites.size ? "no favorites yet. hit the ☆ on a mod to save it here." : "no mods match that."}</p>
    {#if activeFilters}
      <button type="button" class="btn ghost sm" onclick={clearFilters}>clear filters</button>
    {/if}
  </div>
{:else}
  <p class="count">{filtered.length} mods</p>
  <div class="grid">
    {#each filtered.slice(0, shown) as mod (mod.id)}
      <ModCard {mod} {onopen} />
    {/each}
  </div>
  {#if shown < filtered.length}<div use:more class="sentinel"></div>{/if}
{/if}

<style>
  .bar {
    display: flex;
    gap: 8px;
  }
  .search {
    flex: 1;
  }
  .views {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 12px;
  }
  .count {
    color: var(--muted);
    font-size: 0.8rem;
    margin: 0 0 8px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 14px;
  }
  .skeleton {
    height: 290px;
    border-radius: 14px;
    background: linear-gradient(90deg, var(--panel), var(--bg-2), var(--panel));
    background-size: 200% 100%;
    animation: shimmer 1.2s infinite linear;
  }
  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }
  .empty {
    text-align: center;
    padding: 60px 0;
    color: var(--muted);
  }
  .sentinel {
    height: 1px;
  }
</style>
