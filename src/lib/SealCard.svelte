<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { cssHex, describeSeal } from "./creator";
  import type { Seal } from "./types";

  interface Props {
    seal: Seal;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { seal, artUrl = null, compact = false }: Props = $props();
  const lines = $derived(seal.description_auto ? describeSeal(seal) : seal.description);
  const badge = $derived(cssHex(seal.badge_colour, "5B8DEF"));
  const bg = $derived(cssHex(seal.placeholder.bg, "1A2744"));
  const fg = $derived(cssHex(seal.placeholder.fg, "C9D8FF"));
</script>

<article class="card" class:compact>
  <div class="face">
    {#if artUrl}
      <img src={artUrl} alt="" />
    {:else}
      <div class="mark" style:background={bg} style:color={fg} style:box-shadow="0 0 0 3px {badge}">{seal.placeholder.glyph || "S"}</div>
    {/if}
    <span class="badge" style:background={badge}>{t("cr.action.seal")}</span>
  </div>
  <h3 class="name">{seal.name || t("cr.unnamed.seal")}</h3>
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
    border: 2px solid #3d6eae;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #1a2230, #10141c);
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
    background: #f3efe6;
    position: relative;
    overflow: hidden;
    display: grid;
    place-items: center;
  }

  .face img,
  .mark {
    width: 70%;
    aspect-ratio: 1;
    border-radius: 50%;
    object-fit: cover;
    display: grid;
    place-items: center;
    font-weight: 800;
    font-size: 1.3rem;
  }

  .badge {
    position: absolute;
    left: 6px;
    bottom: 6px;
    border-radius: 999px;
    padding: 1px 6px;
    color: #fff;
    font-size: 0.68rem;
    font-weight: 800;
  }

  .name {
    margin: 4px 0 0;
    font-size: 1rem;
  }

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
