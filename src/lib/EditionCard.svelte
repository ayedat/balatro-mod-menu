<script lang="ts">
  import BalatroText from "./BalatroText.svelte";
  import { describeEdition } from "./creator";
  import type { Edition } from "./types";

  interface Props {
    edition: Edition;
    compact?: boolean;
  }

  let { edition, compact = false }: Props = $props();
  const lines = $derived(edition.description_auto ? describeEdition(edition) : edition.description);
  const lookLabel = $derived(
    edition.look === "holo" ? "Holographic" : edition.look === "none" ? "Plain" : edition.look === "foil" ? "Foil" : edition.look === "polychrome" ? "Polychrome" : "Negative",
  );
</script>

<article class="card look-{edition.look}" class:compact>
  <div class="swatch" aria-hidden="true"></div>
  <h3 class="name">{edition.name || "Unnamed edition"}</h3>
  <p class="kind">{lookLabel}{edition.in_shop ? " · in shop" : ""}{edition.extra_cost ? ` · +$${edition.extra_cost}` : ""}</p>
  <div class="desc">
    {#if lines.length === 0}
      <p class="empty">No effect yet.</p>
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

  .swatch {
    width: 96px;
    height: 64px;
    border-radius: 10px;
    background: linear-gradient(115deg, #c8c2b4 20%, #fff 42%, #b7aa8c 60%);
  }

  .look-holo .swatch {
    background: linear-gradient(120deg, #7ec8ff, #d7a4ff 40%, #ffe08a 70%, #9ef0c8);
  }

  .look-polychrome .swatch {
    background: linear-gradient(135deg, #ff6b6b, #ffd93d 35%, #6bffb8 60%, #6bb6ff);
  }

  .look-negative .swatch {
    background: radial-gradient(circle at 50% 40%, #3a1020, #070608 70%);
    box-shadow: inset 0 0 0 2px #ff4d6a;
  }

  .look-none .swatch {
    background: #2a2824;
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
