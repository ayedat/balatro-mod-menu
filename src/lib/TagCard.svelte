<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";
  import { cssHex, describeTag } from "./creator";
  import type { CreatorMod, Tag } from "./types";

  interface Props {
    tag: Tag;
    mod?: CreatorMod;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { tag, mod, artUrl = null, compact = false }: Props = $props();
  const lines = $derived(tag.description_auto ? describeTag(tag, mod) : tag.description);
  const bg = $derived(cssHex(tag.placeholder.bg, "1F4A38"));
  const fg = $derived(cssHex(tag.placeholder.fg, "D6F5E3"));
</script>

<article class="card" class:compact>
  <div class="art-wrap">
    {#if artUrl}
      <img class="art" src={artUrl} alt="" />
    {:else}
      <div class="art placeholder" style:background={bg} style:color={fg} aria-hidden="true">{tag.placeholder.glyph || "T"}</div>
    {/if}
  </div>
  <h3 class="name">{tag.name || t("cr.unnamed.tag")}</h3>
  <p class="kind">{t("cr.tag.tagAnteMinAnte", { min_ante: tag.min_ante })}</p>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">{t("cr.tag.noRewardYet")}</p>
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
    border: 2px solid #3d9a6a;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #2a261f, #14120f);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: center;
  }

  .compact {
    width: 168px;
  }

  .art-wrap {
    width: 96px;
  }

  .art {
    display: block;
    width: 100%;
    aspect-ratio: 1;
    border-radius: 8px;
    object-fit: cover;
  }

  .placeholder {
    display: grid;
    place-items: center;
    font-size: 1.8rem;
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
