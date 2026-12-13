<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { cssHex, describeVoucher } from "./creator";
  import type { CreatorMod, Voucher } from "./types";

  interface Props {
    voucher: Voucher;
    mod?: CreatorMod;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { voucher, mod, artUrl = null, compact = false }: Props = $props();
  const lines = $derived(voucher.description_auto ? describeVoucher(voucher, mod) : voucher.description);
  const bg = $derived(cssHex(voucher.placeholder.bg, "3A2A14"));
  const fg = $derived(cssHex(voucher.placeholder.fg, "F2D48A"));
</script>

<article class="card" class:compact>
  <div class="art-wrap">
    <span class="cost" aria-label={t("cr.consumable.costCost", { cost: voucher.cost })}>${voucher.cost}</span>
    {#if artUrl}
      <img class="art" src={artUrl} alt="" />
    {:else}
      <div class="art placeholder" style:background={bg} style:color={fg} aria-hidden="true">{voucher.placeholder.glyph || "V"}</div>
    {/if}
  </div>
  <h3 class="name">{voucher.name || t("cr.unnamed.voucher")}</h3>
  <p class="kind">{t("cr.voucher.voucher")}</p>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">{t("cr.joker.noEffectsYet")}</p>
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
    border: 2px solid #c9a227;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #2a261f, #14120f);
    box-shadow: var(--shadow-card);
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
    border-radius: 8px;
    object-fit: cover;
  }

  .placeholder {
    display: grid;
    place-items: center;
    font-size: 2.4rem;
    font-weight: 800;
  }

  .cost {
    position: absolute;
    top: 6px;
    left: 6px;
    z-index: 1;
    min-width: 1.6rem;
    padding: 2px 6px;
    border-radius: 99px;
    background: #1a1408;
    color: #f2d48a;
    font-size: 0.75rem;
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
