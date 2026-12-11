<script lang="ts">
  import ModCard from "./ModCard.svelte";
  import { app } from "./state.svelte";
  import type { ModEntry } from "./types";

  let { onopen }: { onopen: (m: ModEntry) => void } = $props();

  let query = $state("");
  let category = $state("all");
  let source = $state<"all" | "bmi" | "thunderstore" | "github">("all");
  let sort = $state<"updated" | "name" | "downloads">("updated");
  let shown = $state(60);
  let view = $state<"all" | "favorites" | "fresh" | "popular">("all");
  const WEEK = 7 * 86400;

  const mods = $derived((app.index?.mods ?? []).filter((m) => m.source !== "builtin" && m.source !== "url"));

  // top categories, most used first
  const categories = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const m of mods) for (const c of m.categories) counts.set(c, (counts.get(c) ?? 0) + 1);
    return [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, 10).map(([c]) => c);
  });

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
    }[view === "popular" ? "downloads" : sort];
    return list.sort(by);
  });

  // reset paging whenever the filters change
  $effect(() => {
    void [query, category, source, sort, view];
    shown = 60;
  });

  function more(node: HTMLElement) {
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) shown += 60;
    }, { rootMargin: "600px" });
    io.observe(node);
    return { destroy: () => io.disconnect() };
  }
</script>

<div class="bar">
  <input class="search" placeholder="search mods..." bind:value={query} />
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
  <button class="chip" class:on={view === "popular"} onclick={() => (view = "popular")}>📈 most downloaded</button>
</div>

<div class="chips">
  <button class="chip" class:on={category === "all"} onclick={() => (category = "all")}>all</button>
  {#each categories as c}
    <button class="chip" class:on={category === c} onclick={() => (category = c)}>{c.toLowerCase()}</button>
  {/each}
</div>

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
  <div class="empty"><p>{view === "favorites" && !app.favorites.size ? "no favorites yet. hit the ☆ on a mod to save it here." : "no mods match that."}</p></div>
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
  .chips {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin: 12px 0;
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
