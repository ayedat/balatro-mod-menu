<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import CardFace from "./CardFace.svelte";
  import { rankShort } from "./creator";
  import type { CustomRank } from "./types";

  interface Props {
    rank: CustomRank;
    compact?: boolean;
  }

  let { rank, compact = false }: Props = $props();
  const afterLabel = $derived(typeof rank.after === "number" ? rankShort(rank.after) : rank.after);
</script>

<article class="card" class:compact>
  <CardFace corner={rank.shorthand || "?"} glyph={rank.face ? rank.shorthand || "?" : "•"} colour="1A1208" {compact} />
  <h3 class="name">{rank.name || t("cr.unnamed.rank")}</h3>
  <p class="kind">
    {t("cr.rank.chipsAfter", { nominal: rank.nominal, after: afterLabel })}{rank.face ? ` · ${t("cr.rank.face")}` : ""}{rank.straight_edge ? ` · ${t("cr.rank.straightEdgeLower")}` : ""}
  </p>
  <p class="kind">{rank.in_pool === "deck_only" ? t("cr.pool.deckOnly") : t("cr.pool.always")}</p>
</article>

<style>
  .card {
    width: 168px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 12px 12px 14px;
    border-radius: 16px;
    border: 2px solid #8a7a4a;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #262218, #14120e);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: center;
  }

  .name {
    margin: 4px 0 0;
    font-size: 1rem;
  }

  .kind {
    margin: 0;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 700;
  }
</style>
