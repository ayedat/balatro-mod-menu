<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { boosterPreviewLines, cssHex } from "./creator";
  import type { Booster, CreatorMod } from "./types";

  interface Props {
    booster: Booster;
    mod?: CreatorMod;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { booster, mod, artUrl = null, compact = false }: Props = $props();
  const lines = $derived(boosterPreviewLines(booster, mod));
  const colour = $derived(cssHex(booster.colour, "7A4E9A"));
  const bg = $derived(cssHex(booster.placeholder.bg, "3A2414"));
  const fg = $derived(cssHex(booster.placeholder.fg, "F2C48A"));
</script>

<article class="card" class:compact style:border-color={colour}>
  <div class="art-wrap" style:background={colour}>
    <span class="cost">${booster.cost}</span>
    {#if artUrl}
      <img class="art" src={artUrl} alt="" />
    {:else}
      <div class="art placeholder" style:background={bg} style:color={fg}>{booster.placeholder.glyph || "P"}</div>
    {/if}
  </div>
  <h3 class="name">{booster.name || t("cr.unnamed.pack")}</h3>
  <p class="kind">{t("cr.booster.chooseChooseOfSize", { choose: booster.choose, size: booster.size })}</p>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">{t("cr.booster.noContentsYet")}</p>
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
    border: 2px solid #7a4e9a;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #241c2e, #120f16);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: center;
  }

  .compact {
    width: 168px;
  }

  .art-wrap {
    width: 96px;
    border-radius: 10px;
    padding: 6px;
    position: relative;
  }

  .cost {
    position: absolute;
    top: 2px;
    left: 6px;
    font-size: 0.75rem;
    font-weight: 800;
    color: #fff;
    text-shadow: 0 1px 1px rgb(0 0 0 / 0.6);
  }

  .art {
    display: block;
    width: 100%;
    aspect-ratio: 71 / 95;
    border-radius: 6px;
    object-fit: cover;
  }

  .placeholder {
    display: grid;
    place-items: center;
    font-size: 1.6rem;
    font-weight: 800;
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
