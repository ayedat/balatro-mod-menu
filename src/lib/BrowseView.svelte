<script module lang="ts">
  import type { ModEntry } from "./types";

  const WEEK = 7 * 86400;
  const MIN_COL = 230;
  const GAP = 14;
  const OVERSCAN = 2;
  const DEFAULT_ROW_HEIGHT = 290;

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

  const SKELETONS = Array.from({ length: 12 }, (_, i) => i);
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import ModCard from "./ModCard.svelte";
  import { app } from "./state.svelte";

  let { onopen }: { onopen: (m: ModEntry) => void } = $props();

  let query = $state("");
  let category = $state("all");
  let source = $state<"all" | "bmi" | "thunderstore" | "github">("all");
  let sort = $state<"updated" | "name" | "downloads">("updated");
  let view = $state<"all" | "favorites" | "fresh" | "popular">("all");

  const mods = $derived((app.index?.mods ?? []).filter((m) => m.source !== "builtin" && m.source !== "url"));

  // top categories, most used first
  const categories = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const m of mods) for (const c of m.categories) counts.set(c, (counts.get(c) ?? 0) + 1);
    return [...counts.entries()].sort((a, b) => b[1] - a[1]).slice(0, 10).map(([c]) => c);
  });

  const effectiveSort = $derived(view === "popular" ? "downloads" : sort);

  // Pre-sort once per (mods, effectiveSort) so typing/filtering never re-sorts
  const sortedMods = $derived.by(() => {
    const list = mods.slice();
    if (effectiveSort === "name") {
      list.sort((a, b) => collator.compare(a.title, b.title));
    } else if (effectiveSort === "downloads") {
      list.sort((a, b) => (b.downloads ?? 0) - (a.downloads ?? 0));
    } else {
      list.sort((a, b) => (b.updated_at ?? 0) - (a.updated_at ?? 0));
    }
    return list;
  });

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (view === "all" && source === "all" && category === "all" && !q) {
      return sortedMods;
    }
    const favs = view === "favorites" ? app.favorites : null;
    const cutoff = view === "fresh" ? Date.now() / 1000 - WEEK : 0;
    const out: ModEntry[] = [];
    for (const m of sortedMods) {
      if (favs && !favs.has(m.id)) continue;
      if (view === "fresh" && (m.updated_at ?? 0) <= cutoff) continue;
      if (view === "popular" && (m.downloads ?? 0) <= 0) continue;
      if (source !== "all" && m.source !== source) continue;
      if (category !== "all" && !m.categories.includes(category)) continue;
      if (q && !searchText(m).includes(q)) continue;
      out.push(m);
    }
    return out;
  });

  // Virtualized grid state (window-scrolling, preserving exact responsive CSS grid)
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

  // Derive primitive row indices so intermediate scroll frames within the same row do zero DOM work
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

  // Reset scroll cleanly & clear cached row heights whenever filters/search/sort/view change
  let prevFilterKey: string | null = null;
  $effect(() => {
    const key = `${query}\0${category}\0${source}\0${sort}\0${view}`;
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

  // Clear cached row heights when the underlying filtered list changes (e.g. index refresh)
  let prevFilteredRef: ModEntry[] | null = null;
  $effect(() => {
    const list = filtered;
    if (prevFilteredRef !== null && prevFilteredRef !== list) {
      rowHeights.clear();
      measureTick++;
    }
    prevFilteredRef = list;
  });

  // Observe container width & window scroll/resize with rAF throttling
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
        estRowHeight = Math.max(200, Math.round((colW - 22) * (9 / 16) + 150));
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

  // Measure rendered rows (one card per row since CSS Grid stretches row tracks equally)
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
  {#each categories as c (c)}
    <button class="chip" class:on={category === c} onclick={() => (category = c)}>{c.toLowerCase()}</button>
  {/each}
</div>

{#if app.loadingIndex && !app.index}
  <div class="grid">
    {#each SKELETONS as i (i)}<div class="skeleton"></div>{/each}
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
  .vlist {
    position: relative;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 14px;
  }
  .vgrid {
    position: absolute;
    inset: 0 0 auto 0;
    grid-template-columns: repeat(var(--cols, 4), minmax(0, 1fr));
    will-change: transform;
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
</style>
