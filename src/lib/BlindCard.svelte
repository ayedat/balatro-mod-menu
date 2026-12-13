<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { cssHex, describeBlind } from "./creator";
  import type { Blind } from "./types";

  interface Props {
    blind: Blind;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { blind, artUrl = null, compact = false }: Props = $props();
  const lines = $derived(blind.description_auto ? describeBlind(blind) : blind.description);
  const colour = $derived(cssHex(blind.colour, "C46A2B"));
  const bg = $derived(cssHex(blind.placeholder.bg, "3A2418"));
  const fg = $derived(cssHex(blind.placeholder.fg, "F0C48A"));
</script>

<article class="card" class:compact>
  <div class="chip" style:background={colour}>
    {#if artUrl}
      <img src={artUrl} alt="" />
    {:else}
      <span style:background={bg} style:color={fg}>{blind.placeholder.glyph || "B"}</span>
    {/if}
  </div>
  <h3 class="name">{blind.name || t("cr.unnamed.blind")}</h3>
  <p class="kind">{blind.boss.showdown ? t("cr.blind.showdown") : t("cr.blind.boss")} · {blind.chips_mult}x · ${blind.dollars}</p>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">{t("cr.blind.noDebuffYet")}</p>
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
    border: 2px solid #8a5a32;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #2a2218, #14110e);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: center;
  }

  .compact {
    width: 168px;
  }

  .chip {
    width: 72px;
    height: 72px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    box-shadow: inset 0 0 0 4px rgb(0 0 0 / 0.35);
  }

  .chip img,
  .chip span {
    width: 34px;
    height: 34px;
    border-radius: 4px;
    object-fit: cover;
    display: grid;
    place-items: center;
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
