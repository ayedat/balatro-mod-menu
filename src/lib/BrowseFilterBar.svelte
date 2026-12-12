<script lang="ts">
  import type { InstallFilter } from "./filters";
  import { t, type TKey } from "./i18n/index.svelte";

  let {
    installFilter = $bindable<InstallFilter>("all"),
    compatibleOnly = $bindable(false),
    selectedTags = $bindable<string[]>([]),
    allCategories,
    hasActive,
    onclear,
  }: {
    installFilter: InstallFilter;
    compatibleOnly: boolean;
    selectedTags: string[];
    allCategories: string[];
    hasActive: boolean;
    onclear: () => void;
  } = $props();

  const TOP_LIMIT = 10;
  let expanded = $state(false);

  const installOptions: { value: InstallFilter; label: TKey }[] = [
    { value: "all", label: "filters.all" },
    { value: "installed", label: "filters.installed" },
    { value: "not_installed", label: "filters.notInstalled" },
    { value: "needs_update", label: "filters.needsUpdate" },
  ];

  const visibleCategories = $derived.by(() => {
    if (expanded || allCategories.length <= TOP_LIMIT) return allCategories;
    const top = allCategories.slice(0, TOP_LIMIT);
    const topSet = new Set(top);
    const extraSelected = selectedTags.filter((tag) => !topSet.has(tag));
    return [...top, ...extraSelected];
  });

  const hiddenCount = $derived(Math.max(0, allCategories.length - visibleCategories.length));

  function toggleTag(tag: string) {
    if (selectedTags.includes(tag)) {
      selectedTags = selectedTags.filter((x) => x !== tag);
    } else {
      selectedTags = [...selectedTags, tag];
    }
  }
</script>

<div class="filter-bar">
  <div class="row">
    <div class="group" role="group" aria-label={t("filters.installStatus")}>
      {#each installOptions as opt (opt.value)}
        <button
          type="button"
          class="chip"
          class:on={installFilter === opt.value}
          aria-pressed={installFilter === opt.value}
          onclick={() => (installFilter = opt.value)}
        >
          {t(opt.label)}
        </button>
      {/each}
    </div>

    <span class="sep" aria-hidden="true"></span>

    <button
      type="button"
      class="chip"
      class:on={compatibleOnly}
      aria-pressed={compatibleOnly}
      title={t("filters.compatibleTitle")}
      onclick={() => (compatibleOnly = !compatibleOnly)}
    >
      {t("filters.compatible")}
    </button>

    {#if hasActive}
      <button type="button" class="btn ghost sm clear" onclick={onclear}>
        {t("filters.clear")}
      </button>
    {/if}
  </div>

  {#if allCategories.length > 0}
    <div class="chips" role="group" aria-label={t("filters.categories")}>
      <button
        type="button"
        class="chip"
        class:on={selectedTags.length === 0}
        aria-pressed={selectedTags.length === 0}
        onclick={() => (selectedTags = [])}
      >
        {t("filters.allTags")}
      </button>
      {#each visibleCategories as c (c)}
        {@const active = selectedTags.includes(c)}
        <button
          type="button"
          class="chip"
          class:on={active}
          aria-pressed={active}
          onclick={() => toggleTag(c)}
        >
          {c.toLowerCase()}
        </button>
      {/each}
      {#if allCategories.length > TOP_LIMIT}
        <button
          type="button"
          class="chip more"
          onclick={() => (expanded = !expanded)}
        >
          {expanded ? t("filters.fewerTags") : t("filters.moreTags", { count: hiddenCount })}
        </button>
      {/if}
      {#if selectedTags.length > 1}
        <span class="tag-note muted">{t("filters.matchingAll", { count: selectedTags.length })}</span>
      {/if}
    </div>
  {/if}
</div>

<style>
  .filter-bar {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .group {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .sep {
    width: 1px;
    height: 18px;
    background: var(--line-hi);
    margin: 0 4px;
  }
  .clear {
    margin-left: auto;
  }
  .chips {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .more {
    border-style: dashed;
    color: var(--muted);
  }
  .tag-note {
    font-size: 0.78rem;
    margin-left: 4px;
  }
</style>
