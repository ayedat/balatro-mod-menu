<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { RANKS, SUITS, rankShort } from "./creator";
  import type { CustomRank, CustomSuit } from "./types";

  interface Props {
    suits: string[] | null;
    ranks: (number | string)[] | null;
    modSuits?: readonly CustomSuit[];
    modRanks?: readonly CustomRank[];
    onsuit: (suits: string[] | null) => void;
    onrank: (ranks: (number | string)[] | null) => void;
  }

  let { suits, ranks, modSuits = [], modRanks = [], onsuit, onrank }: Props = $props();

  const suitOptions = $derived([
    ...SUITS.map((suit) => ({ id: suit, label: suit, deckOnly: false })),
    ...modSuits.map((suit) => ({ id: suit.key, label: suit.name || suit.key, deckOnly: suit.in_pool === "deck_only" })),
  ]);
  const rankOptions = $derived([
    ...RANKS.map((rank) => ({ id: rank as number | string, label: rankShort(rank), deckOnly: false })),
    ...modRanks.map((rank) => ({ id: rank.key, label: rank.shorthand || rank.name || rank.key, deckOnly: rank.in_pool === "deck_only" })),
  ]);

  function same(a: readonly (string | number)[], b: readonly (string | number)[]): boolean {
    return a.length === b.length && a.every((item, index) => item === b[index]);
  }

  function suitOn(id: string, deckOnly: boolean): boolean {
    if (suits === null) return !deckOnly;
    return suits.includes(id);
  }

  function toggleSuit(id: string) {
    const defaults = suitOptions.filter((item) => !item.deckOnly).map((item) => item.id);
    const current = suits ?? defaults;
    if (current.includes(id) && current.length === 1) return;
    const next = current.includes(id) ? current.filter((item) => item !== id) : [...current, id];
    const order = suitOptions.map((item) => item.id);
    const extras = next.filter((item) => !order.includes(item));
    const ordered = [...order.filter((item) => next.includes(item)), ...extras];
    onsuit(same(ordered, defaults) ? null : ordered);
  }

  function rankOn(id: number | string, deckOnly: boolean): boolean {
    if (ranks === null) return !deckOnly;
    return ranks.includes(id);
  }

  function toggleRank(id: number | string) {
    const defaults = rankOptions.filter((item) => !item.deckOnly).map((item) => item.id);
    const current = ranks ?? defaults;
    if (current.includes(id) && current.length === 1) return;
    const next = current.includes(id) ? current.filter((item) => item !== id) : [...current, id];
    const order = rankOptions.map((item) => item.id);
    const extras = next.filter((item) => !order.includes(item));
    const ordered = [...order.filter((item) => next.includes(item)), ...extras];
    onrank(same(ordered, defaults) ? null : ordered);
  }
</script>

<fieldset class="checks">
  <legend class="field-label">{t("cr.suitRank.suits")}</legend>
  <p class="hint">
    {#if suits === null}
      {modSuits.some((suit) => suit.in_pool === "deck_only") ? t("cr.suitRank.everySuitInPool") : t("cr.suitRank.allFourSuits")}
    {:else}
      {t("cr.suitRank.onlyTheCheckedSuits")}
    {/if}
  </p>
  <div class="row">
    {#each suitOptions as suit (suit.id)}
      <label><input type="checkbox" checked={suitOn(suit.id, suit.deckOnly)} onchange={() => toggleSuit(suit.id)} /> {suit.label}{#if suit.deckOnly}<span class="tag">{t("cr.suitRank.deckOnly")}</span>{/if}</label>
    {/each}
  </div>
</fieldset>
<fieldset class="checks">
  <legend class="field-label">{t("cr.rule.ranks")}</legend>
  <p class="hint">
    {#if ranks === null}
      {modRanks.some((rank) => rank.in_pool === "deck_only") ? t("cr.suitRank.everyRankInPool") : t("cr.suitRank.everyRank")}
    {:else}
      {t("cr.suitRank.onlyTheCheckedRanks")}
    {/if}
  </p>
  <div class="row">
    {#each rankOptions as rank (String(rank.id))}
      <label><input type="checkbox" checked={rankOn(rank.id, rank.deckOnly)} onchange={() => toggleRank(rank.id)} /> {rank.label}{#if rank.deckOnly}<span class="tag">{t("cr.suitRank.deckOnly")}</span>{/if}</label>
    {/each}
  </div>
</fieldset>

<style>
  .checks {
    border: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
    padding: 0;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 12px;
  }

  label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 700;
  }

  .tag {
    color: var(--muted);
    font-size: 0.72rem;
    font-weight: 700;
  }
</style>
