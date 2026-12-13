<script lang="ts">
  import Icon from "./Icon.svelte";
  import { heavyReason, isHeavy } from "./perf";
  import ModButton from "./ModButton.svelte";
  import Thumb from "./Thumb.svelte";
  import { app, compact, timeAgo } from "./state.svelte";
  import type { ModEntry } from "./types";
  import { t } from "./i18n/index.svelte";

  let { mod, onopen }: { mod: ModEntry; onopen: (m: ModEntry) => void } = $props();

  const isFav = $derived(app.favorites.has(mod.id));
  const modState = $derived(app.state(mod));
  const primaryCategory = $derived(mod.categories[0]);
  const downloadsText = $derived(mod.downloads ? compact(mod.downloads) : "");
  const updatedText = $derived(mod.updated_at ? timeAgo(mod.updated_at) : "");

  /** Strip common markdown syntax (including truncated trailing links) for plain-text card summaries. */
  function plainSummary(raw: string): string {
    if (!raw) return "";
    return raw
      .replace(/!\[([^\]]*)\]\([^)]*\)/g, "$1")
      .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1")
      .replace(/\[([^\]]+)\]\([^)]*$/g, "$1")
      .replace(/\[([^\]]+)\]\[[^\]]*\]/g, "$1")
      .replace(/\[([^\]]+)\](?=\s*(?:\.\.\.|…|$))/g, "$1")
      .replace(/`([^`]+)`/g, "$1")
      .replace(/(\*\*|__|~~)(.*?)\1/g, "$2")
      .replace(/(^|[^\w])\*([^*]+)\*(?!\w)/g, "$1$2")
      .replace(/(^|[^\w])_([^_]+)_(?!\w)/g, "$1$2")
      .replace(/^\s{0,3}#{1,6}\s+/gm, "")
      .replace(/^\s{0,3}>\s?/gm, "")
      .replace(/<[^>]+>/g, "")
      .replace(/\s+/g, " ")
      .trim();
  }

  const summaryText = $derived(plainSummary(mod.summary));
  const heavy = $derived(isHeavy(mod));
</script>

<article
  class="card"
  class:is-installed={modState === "installed"}
  class:has-update={modState === "update"}
>
  <div class="tw">
    <Thumb src={mod.thumbnail_url} title={mod.title} category={primaryCategory} />

    {#if modState === "update"}
      <span class="status-badge pill warn">
        <Icon name="sparkles" size={11} />
        <span>{t("common.update")}</span>
      </span>
    {:else if modState === "installed"}
      <span class="status-badge pill ok">
        <Icon name="check" size={11} />
        <span>{t("common.installed")}</span>
      </span>
    {/if}

    <button
      type="button"
      class="star"
      class:on={isFav}
      aria-pressed={isFav}
      aria-label={isFav ? t("card.unfavAria", { title: mod.title }) : t("card.favAria", { title: mod.title })}
      title={isFav ? t("card.unfav") : t("card.fav")}
      onclick={() => app.toggleFavorite(mod.id)}
    >
      <Icon name={isFav ? "star-filled" : "star"} size={15} />
    </button>
  </div>

  <div class="body">
    <h3 title={mod.title}>
      <button type="button" class="card-trigger" onclick={() => onopen(mod)}>
        <span class="title-text">{mod.title}</span>
      </button>
    </h3>
    <p class="by">{t("card.by", { author: mod.author })}</p>

    {#if mod.source === "thunderstore" || mod.source === "github" || primaryCategory || heavy || mod.made_with_app}
      <div class="tags">
        {#if mod.source === "thunderstore"}
          <span class="pill ts">Thunderstore</span>
        {:else if mod.source === "github"}
          <span class="pill gh">
            <Icon name="github" size={11} />
            <span>GitHub</span>
          </span>
        {/if}
        {#if mod.made_with_app}
          <span class="pill info" title={t("card.creationTitle")}>
            <Icon name="sparkles" size={11} />
            <span>{t("card.creation")}</span>
          </span>
        {/if}
        {#if primaryCategory}
          <span class="pill cat-pill">{primaryCategory}</span>
        {/if}
        {#if heavy}
          <span class="pill warn heavy-pill" title={heavyReason(mod)}>
            <Icon name="flame" size={11} />
            <span>{t("card.heavy")}</span>
          </span>
        {/if}
      </div>
    {/if}

    {#if summaryText}
      <p class="sum">{summaryText}</p>
    {/if}
  </div>

  <div class="foot">
    <span class="meta">
      {#if downloadsText}
        <span class="stat" title={t("card.downloads", { count: mod.downloads ?? 0 })}>
          <Icon name="download" size={12} />
          <span>{downloadsText}</span>
        </span>
      {/if}
      {#if updatedText}
        <span class="stat" title={t("card.updated", { when: updatedText })}>
          <Icon name="clock" size={12} />
          <span>{updatedText}</span>
        </span>
      {/if}
    </span>
    <div class="cta">
      <ModButton {mod} size="sm" />
    </div>
  </div>
</article>

<style>
  .card {
    position: relative;
    background: linear-gradient(180deg, color-mix(in srgb, var(--panel) 96%, #fff 4%) 0%, var(--panel) 100%);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
    box-shadow: var(--shadow-card);
    contain: layout style paint;
    transition:
      transform var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      box-shadow var(--dur-fast) var(--ease-out);
  }

  .card:hover {
    transform: translateY(-2px);
    border-color: var(--line-hi);
    box-shadow: var(--shadow-card-hover);
  }

  .card.has-update {
    border-color: color-mix(in srgb, var(--line) 55%, var(--gold) 45%);
  }

  .card.is-installed {
    border-color: color-mix(in srgb, var(--line) 68%, var(--green) 32%);
  }

  .card:has(.card-trigger:focus-visible) {
    border-color: var(--blue);
    box-shadow: var(--focus-ring), var(--shadow-card-hover);
  }

  .tw {
    position: relative;
  }

  .status-badge {
    position: absolute;
    top: 7px;
    left: 7px;
    z-index: 2;
    pointer-events: none;
    backdrop-filter: blur(6px);
    box-shadow: 0 2px 8px rgb(0 0 0 / 0.45);
  }

  .status-badge.ok {
    background: rgb(16 38 26 / 0.84);
  }

  .status-badge.warn {
    background: rgb(42 32 12 / 0.88);
  }

  .star {
    position: absolute;
    top: 6px;
    right: 6px;
    z-index: 2;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    border: 1px solid rgb(255 255 255 / 0.12);
    background: rgb(14 16 20 / 0.72);
    backdrop-filter: blur(6px);
    color: var(--text-2);
    cursor: pointer;
    opacity: 0;
    transform: scale(0.94);
    transition:
      opacity var(--dur-fast) var(--ease-out),
      transform var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out),
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }

  .card:hover .star,
  .card:focus-within .star,
  .star:focus-visible,
  .star.on {
    opacity: 1;
    transform: scale(1);
  }

  .star:hover {
    background: rgb(22 25 32 / 0.92);
    border-color: var(--line-strong);
    color: var(--text);
  }

  .star.on {
    color: var(--gold);
    border-color: var(--gold-border);
    background: rgb(28 24 14 / 0.85);
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 0 2px;
  }

  h3 {
    margin: 0;
    font-size: 0.98rem;
    font-weight: 700;
    line-height: 1.3;
    min-width: 0;
  }

  .card-trigger {
    display: block;
    width: 100%;
    padding: 0;
    border: none;
    background: none;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    border-radius: var(--radius-xs);
  }

  /* Stretched trigger covers the whole card without nesting interactive buttons */
  .card-trigger::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: var(--radius-lg);
    z-index: 1;
  }

  .card-trigger:focus-visible {
    outline: none;
  }

  .title-text {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .card:hover .title-text {
    color: #ffffff;
  }

  .by {
    margin: 0;
    color: var(--muted);
    font-size: 0.79rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tags {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
    margin-top: 2px;
  }

  .cat-pill {
    max-width: 130px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sum {
    margin: 2px 0 0;
    font-size: 0.83rem;
    line-height: 1.42;
    color: var(--text-2);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-top: 8px;
    border-top: 1px solid var(--line-subtle);
  }

  .meta {
    display: flex;
    gap: 10px;
    font-size: 0.75rem;
    color: var(--muted);
    align-items: center;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .stat {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .cta {
    position: relative;
    z-index: 2;
    flex: none;
  }

  @media (prefers-reduced-motion: reduce) {
    .card:hover {
      transform: none;
    }
  }
</style>
