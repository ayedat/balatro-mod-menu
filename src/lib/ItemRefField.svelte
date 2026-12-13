<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { itemLabel, pickerRows, type ItemKind } from "./creator";
  import type { CreatorMod, ItemRef } from "./types";

  interface Props {
    label: string;
    kind: ItemKind;
    mod: CreatorMod;
    value: ItemRef | null;
    allowEmpty?: boolean;
    emptyLabel?: string;
    excludeKey?: string;
    onchange: (value: ItemRef | null) => void;
  }

  let { label, kind, mod, value, allowEmpty = false, emptyLabel = "None", excludeKey, onchange }: Props = $props();

  let open = $state(false);
  let query = $state("");

  const modItems = $derived.by(() => {
    const rows =
      kind === "joker"
        ? mod.jokers
        : kind === "consumable"
          ? mod.consumables
          : kind === "voucher"
            ? mod.vouchers
            : kind === "deck"
              ? mod.decks
              : kind === "tag"
                ? mod.tags
                : kind === "blind"
                  ? (mod.blinds ?? [])
                  : kind === "booster"
                    ? (mod.boosters ?? [])
                    : kind === "enhancement"
                      ? (mod.enhancements ?? [])
                      : kind === "seal"
                        ? (mod.seals ?? [])
                        : kind === "edition"
                          ? (mod.editions ?? [])
                          : [];
    return rows.filter((item) => item.key !== excludeKey).map((item) => ({ key: item.key, name: item.name }));
  });

  const listed = $derived(pickerRows(kind, query, modItems));
  const current = $derived(value ? itemLabel(mod, kind, value) : emptyLabel);

  function choose(next: ItemRef | null) {
    onchange(next);
    open = false;
    query = "";
  }
</script>

<div class="ref">
  <span class="field-label" id="{kind}-label">{label}</span>
  <button type="button" class="pick" aria-haspopup="listbox" aria-expanded={open} onclick={() => (open = !open)}>
    <span>{current}</span>
    {#if value}<span class="key">{value.source === "mod" ? t("cr.itemRef.thisMod") : value.key}</span>{/if}
  </button>
  {#if open}
    <div class="pop">
      <input
        type="search"
        placeholder={t("cr.itemRef.searchNameOrKey")}
        aria-label={t("cr.itemRef.searchLabel", { label })}
        bind:value={query}
      />
      <ul role="listbox" aria-label={label}>
        {#if allowEmpty}
          <li>
            <button type="button" role="option" aria-selected={value === null} onclick={() => choose(null)}>{emptyLabel}</button>
          </li>
        {/if}
        {#each listed.rows as row (`${row.source}:${row.key}`)}
          <li>
            <button type="button" role="option" aria-selected={value?.source === row.source && value.key === row.key} onclick={() => choose({ source: row.source, key: row.key })}>
              <span>{row.name}</span>
              <span class="key">{row.source === "mod" ? t("cr.itemRef.thisMod") : row.key}</span>
            </button>
          </li>
        {/each}
      </ul>
      {#if listed.hidden > 0}<p class="hint">{t("cr.itemRef.hiddenMoreKeepTypingTo", { hidden: listed.hidden })}</p>{/if}
      {#if listed.rows.length === 0}<p class="hint">{t("cr.itemRef.nothingMatches")}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .ref {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    position: relative;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .pick,
  .pop button {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    align-items: center;
    width: 100%;
    text-align: left;
    font: inherit;
    color: var(--text);
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 8px 10px;
    cursor: pointer;
  }

  .pop {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 8px;
    border: 1px solid var(--line-hi);
    border-radius: var(--radius-md);
    background: var(--panel);
    box-shadow: var(--shadow-card);
  }

  .pop ul {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 240px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pop button[aria-selected="true"] {
    border-color: var(--line-strong);
  }

  .key {
    color: var(--muted);
    font-family: var(--font-mono);
    font-size: 0.72rem;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
  }
</style>
