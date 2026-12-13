<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { cssHex, describeConsumable, setAppearance } from "./creator";
  import type { CreatorMod, CustomConsumable, CustomConsumableType } from "./types";

  interface Props {
    card: CustomConsumable;
    mod?: CreatorMod;
    types?: CustomConsumableType[];
    artUrl?: string | null;
    compact?: boolean;
  }

  let { card, mod, types = [], artUrl = null, compact = false }: Props = $props();

  const lines = $derived(card.description_auto ? describeConsumable(card, mod) : card.description);
  const bg = $derived(cssHex(card.placeholder.bg, "1F232A"));
  const fg = $derived(cssHex(card.placeholder.fg, "F1F2F4"));
  const set = $derived(setAppearance(card.set, types));
</script>

<article class="card" class:compact>
  <div class="art-wrap">
    <span class="cost" aria-label={t("cr.consumable.costCost", { cost: card.cost })}>{card.cost}</span>
    <span class="badge" style:background={cssHex(set.colour)} style:color={set.ink}>{set.name}</span>
    {#if artUrl}
      <img class="art" src={artUrl} alt="" />
    {:else}
      <div class="art placeholder" style:background={bg} style:color={fg} aria-hidden="true">
        {card.placeholder.glyph || "?"}
      </div>
    {/if}
  </div>
  <h3 class="name">{card.name || t("cr.unnamed.card")}</h3>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">{t("cr.consumable.noActionsYet")}</p>
    {:else}
      {#each lines as line, i (i)}
        <BalatroText text={line} block />
      {/each}
    {/if}
  </div>
</article>

<style>
  .card {
    width: 196px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 12px 12px 14px;
    border-radius: 16px;
    border: 2px solid var(--line-hi);
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #2a261f, #14120f);
    box-shadow: var(--shadow-card), inset 0 1px 0 rgb(255 255 255 / 0.06);
    color: var(--text);
    text-align: center;
  }

  .compact {
    width: 168px;
    padding: 10px 10px 12px;
  }

  .art-wrap {
    position: relative;
    width: 142px;
  }

  .compact .art-wrap {
    width: 104px;
  }

  .art {
    display: block;
    width: 100%;
    aspect-ratio: 71 / 95;
    object-fit: cover;
    border-radius: 10px;
    border: 1px solid rgb(255 255 255 / 0.12);
    background: #111;
  }

  .placeholder {
    display: grid;
    place-items: center;
    font-size: 2.5rem;
    font-weight: 800;
    line-height: 1;
  }

  .compact .placeholder {
    font-size: 1.8rem;
  }

  .cost {
    position: absolute;
    z-index: 1;
    top: -8px;
    left: -8px;
    min-width: 1.7rem;
    height: 1.7rem;
    padding: 0 6px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-pill);
    background: var(--gold);
    color: #241700;
    font-size: 0.78rem;
    font-weight: 800;
    box-shadow: 0 2px 0 var(--gold-deep);
  }

  .badge {
    position: absolute;
    z-index: 1;
    right: -6px;
    bottom: -6px;
    max-width: calc(100% - 8px);
    padding: 2px 7px;
    border-radius: var(--radius-pill);
    font-size: 0.68rem;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    margin: 6px 0 0;
    font-size: 0.98rem;
    font-weight: 800;
    line-height: 1.2;
    overflow-wrap: anywhere;
  }

  .compact .name {
    font-size: 0.9rem;
  }

  .desc {
    width: 100%;
    margin-top: 4px;
    font-size: 0.78rem;
    line-height: 1.35;
  }

  .desc :global(.line) {
    margin: 0 0 2px;
  }

  .empty {
    margin: 0;
    color: var(--muted);
  }
</style>
