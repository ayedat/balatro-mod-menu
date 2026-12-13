<script lang="ts">
  import CardFace from "./CardFace.svelte";
  import type { CustomSuit } from "./types";

  interface Props {
    suit: CustomSuit;
    iconUrl?: string | null;
    compact?: boolean;
  }

  let { suit, iconUrl = null, compact = false }: Props = $props();
</script>

<article class="card" class:compact>
  <div class="faces">
    <div class="pair">
      {#if !compact}<span class="tag">Low contrast</span>{/if}
      <CardFace corner="A" glyph={suit.glyph || "★"} colour={suit.lc_colour} {compact} />
    </div>
    {#if !compact}
      <div class="pair">
        <span class="tag">High contrast</span>
        <CardFace corner="A" glyph={suit.glyph || "★"} colour={suit.hc_colour} />
      </div>
    {/if}
  </div>
  <h3 class="name">{suit.name || "Unnamed suit"}</h3>
  <p class="kind">{suit.in_pool === "deck_only" ? "Deck only" : "Always in the pool"}{suit.has_icon ? " · custom icon" : ""}</p>
  {#if iconUrl && !compact}
    <img class="icon" src={iconUrl} alt="" width="36" height="36" />
  {/if}
</article>

<style>
  .card {
    width: 240px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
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

  .compact {
    width: 168px;
  }

  .faces {
    display: flex;
    gap: 8px;
    justify-content: center;
  }

  .pair {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }

  .tag,
  .kind {
    margin: 0;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 700;
  }

  .name {
    margin: 0;
    font-size: 1rem;
  }

  .icon {
    width: 36px;
    height: 36px;
    image-rendering: pixelated;
    background: #111;
    border-radius: 4px;
  }
</style>
