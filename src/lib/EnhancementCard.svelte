<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { cssHex, enhancementPreviewLines } from "./creator";
  import type { Enhancement } from "./types";

  interface Props {
    card: Enhancement;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { card, artUrl = null, compact = false }: Props = $props();
  const lines = $derived(enhancementPreviewLines(card));
  const bg = $derived(cssHex(card.placeholder.bg, "4A2418"));
  const fg = $derived(cssHex(card.placeholder.fg, "F6C07A"));
</script>

<article class="card" class:compact>
  <div class="face">
    <div class="pips" aria-hidden="true">A</div>
    {#if artUrl}
      <img class="overlay" src={artUrl} alt="" />
    {:else}
      <div class="overlay placeholder" style:background={bg} style:color={fg}>{card.placeholder.glyph || "E"}</div>
    {/if}
  </div>
  <h3 class="name">{card.name || t("cr.unnamed.enhancement")}</h3>
  <p class="kind">{t("cr.action.enhancement")}</p>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">{t("cr.edition.noEffectYet")}</p>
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
    border: 2px solid #a85a32;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #2a1c16, #140f0c);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: center;
  }

  .compact {
    width: 168px;
  }

  .face {
    width: 96px;
    aspect-ratio: 71 / 95;
    border-radius: 8px;
    background: linear-gradient(180deg, #f4efe4, #d9d0c2);
    position: relative;
    overflow: hidden;
  }

  .pips {
    position: absolute;
    inset: 6px auto auto 8px;
    color: #1a120c;
    font-weight: 800;
    font-size: 0.85rem;
  }

  .overlay {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .placeholder {
    display: grid;
    place-items: center;
    font-size: 1.6rem;
    font-weight: 800;
    opacity: 0.92;
  }

  .name {
    margin: 4px 0 0;
    font-size: 1rem;
  }

  .kind,
  .empty {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
  }

  .desc {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
  }
</style>
