<script lang="ts">
  import ModButton from "./ModButton.svelte";
  import Thumb from "./Thumb.svelte";
  import { app, compact, timeAgo } from "./state.svelte";
  import type { ModEntry } from "./types";

  let { mod, onopen }: { mod: ModEntry; onopen: (m: ModEntry) => void } = $props();

  const fav = $derived(app.favorites.has(mod.id));
  const downloadsText = $derived(mod.downloads ? compact(mod.downloads) : "");
  const updatedText = $derived(mod.updated_at ? timeAgo(mod.updated_at) : "");

  function toggleFav(e: MouseEvent) {
    e.stopPropagation();
    app.toggleFavorite(mod.id);
  }
</script>

<div class="card" onclick={() => onopen(mod)} onkeydown={(e) => e.key === "Enter" && onopen(mod)} role="button" tabindex="0">
  <div class="tw">
    <Thumb src={mod.thumbnail_url} title={mod.title} />
    <button
      class="star"
      class:on={fav}
      title={fav ? "remove from favorites" : "add to favorites"}
      onclick={toggleFav}
    >{fav ? "★" : "☆"}</button>
  </div>
  <div class="body">
    <h3 title={mod.title}>{mod.title}</h3>
    <p class="by">by {mod.author}</p>
    <p class="sum">{mod.summary}</p>
  </div>
  <div class="foot">
    <span class="meta">
      {#if mod.source === "thunderstore"}<span class="pill ts">thunderstore</span>{:else if mod.source === "github"}<span class="pill gh">github</span>{/if}
      {#if downloadsText}<span>⬇ {downloadsText}</span>{/if}
      {#if updatedText}<span>{updatedText}</span>{/if}
    </span>
    <ModButton {mod} />
  </div>
</div>

<style>
  .card {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 14px;
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    cursor: pointer;
    transition: transform 0.12s, border-color 0.12s;
    min-width: 0;
    contain: layout style paint;
  }
  .card:hover,
  .card:focus-visible {
    transform: translateY(-2px);
    border-color: var(--line-hi);
    outline: none;
  }
  .tw {
    position: relative;
  }
  .star {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    border: none;
    background: rgb(0 0 0 / 0.55);
    color: white;
    font-size: 1rem;
    cursor: pointer;
    opacity: 0;
    transition: opacity 0.12s;
  }
  .card:hover .star,
  .star.on {
    opacity: 1;
  }
  .star.on {
    color: var(--gold);
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  h3 {
    margin: 0;
    font-size: 1rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .by {
    margin: 2px 0 6px;
    color: var(--muted);
    font-size: 0.8rem;
  }
  .sum {
    margin: 0;
    font-size: 0.85rem;
    color: var(--text-2);
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .meta {
    display: flex;
    gap: 8px;
    font-size: 0.75rem;
    color: var(--muted);
    align-items: center;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
  }
</style>
