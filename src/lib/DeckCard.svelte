<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { cssHex, describeDeck } from "./creator";
  import type { CreatorMod, Deck } from "./types";

  interface Props {
    deck: Deck;
    mod?: CreatorMod;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { deck, mod, artUrl = null, compact = false }: Props = $props();

  const lines = $derived(deck.description_auto ? describeDeck(deck, mod) : deck.description);
  const bg = $derived(cssHex(deck.placeholder.bg, "1E3A5F"));
  const fg = $derived(cssHex(deck.placeholder.fg, "F4E4C4"));
</script>

<article class="card" class:compact>
  <div class="art-wrap">
    {#if artUrl}
      <img class="art" src={artUrl} alt="" />
    {:else}
      <div class="art back" style:background={bg} style:color={fg} aria-hidden="true">
        <span class="pip">{deck.placeholder.glyph || "D"}</span>
      </div>
    {/if}
  </div>
  <h3 class="name">{deck.name || t("cr.unnamed.deck")}</h3>
  <p class="kind">{t("cr.challenge.deck")}</p>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">{t("cr.deck.noStartingChanges")}</p>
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
    width: 142px;
  }

  .compact .art-wrap {
    width: 104px;
  }

  .art {
    display: block;
    width: 100%;
    aspect-ratio: 71 / 95;
    border-radius: 8px;
    object-fit: cover;
  }

  .back {
    display: grid;
    place-items: center;
    background-image:
      repeating-linear-gradient(45deg, transparent, transparent 6px, rgb(255 255 255 / 0.12) 6px, rgb(255 255 255 / 0.12) 7px),
      repeating-linear-gradient(-45deg, transparent, transparent 6px, rgb(0 0 0 / 0.18) 6px, rgb(0 0 0 / 0.18) 7px);
  }

  .pip {
    width: 46%;
    aspect-ratio: 1;
    display: grid;
    place-items: center;
    border: 2px solid currentColor;
    border-radius: 8px;
    background: rgb(0 0 0 / 0.28);
    font-size: 1.4rem;
    font-weight: 800;
  }

  .name {
    margin: 4px 0 0;
    font-size: 0.95rem;
    font-weight: 800;
  }

  .kind,
  .empty {
    margin: 0;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 700;
  }

  .desc {
    width: 100%;
    font-size: 0.78rem;
  }
</style>
