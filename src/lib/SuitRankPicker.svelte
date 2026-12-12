<script lang="ts">
  import { RANKS, SUITS, rankShort } from "./creator";
  import type { SuitName } from "./types";

  interface Props {
    suits: SuitName[] | null;
    ranks: number[] | null;
    onsuit: (suits: SuitName[] | null) => void;
    onrank: (ranks: number[] | null) => void;
  }

  let { suits, ranks, onsuit, onrank }: Props = $props();

  function suitOn(suit: SuitName): boolean {
    return suits === null || suits.includes(suit);
  }

  function toggleSuit(suit: SuitName) {
    const current = suits ?? [...SUITS];
    if (current.includes(suit) && current.length === 1) return;
    const next = current.includes(suit) ? current.filter((item) => item !== suit) : [...current, suit];
    const ordered = SUITS.filter((item) => next.includes(item));
    onsuit(ordered.length === SUITS.length ? null : [...ordered]);
  }

  function rankOn(rank: number): boolean {
    return ranks === null || ranks.includes(rank);
  }

  function toggleRank(rank: number) {
    const current = ranks ?? [...RANKS];
    if (current.includes(rank) && current.length === 1) return;
    const next = current.includes(rank) ? current.filter((item) => item !== rank) : [...current, rank];
    const ordered = RANKS.filter((item) => next.includes(item));
    onrank(ordered.length === RANKS.length ? null : [...ordered]);
  }
</script>

<fieldset class="checks">
  <legend class="field-label">Suits</legend>
  <p class="hint">{suits === null ? "All four suits." : "Only the checked suits."}</p>
  <div class="row">
    {#each SUITS as suit (suit)}
      <label><input type="checkbox" checked={suitOn(suit)} onchange={() => toggleSuit(suit)} /> {suit}</label>
    {/each}
  </div>
</fieldset>
<fieldset class="checks">
  <legend class="field-label">Ranks</legend>
  <p class="hint">{ranks === null ? "Every rank, 2 through Ace." : "Only the checked ranks."}</p>
  <div class="row">
    {#each RANKS as rank (rank)}
      <label><input type="checkbox" checked={rankOn(rank)} onchange={() => toggleRank(rank)} /> {rankShort(rank)}</label>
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
</style>
