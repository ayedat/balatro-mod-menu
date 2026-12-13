<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import type { TexturePatch } from "./types";

  interface Props {
    patch: TexturePatch;
    artUrl?: string | null;
    compact?: boolean;
  }

  let { patch, artUrl = null, compact = false }: Props = $props();
</script>

<article class="card" class:compact>
  <div class="swatch">
    {#if artUrl}
      <img src={artUrl} alt="" />
    {:else}
      <span>{patch.x},{patch.y}</span>
    {/if}
  </div>
  <h3 class="name">{patch.atlas || t("cr.texture.atlas")}</h3>
  <p class="kind">{t("cr.texture.cellXY", { x: patch.x, y: patch.y })}{patch.has_art ? "" : ` · ${t("cr.texture.noSprite")}`}</p>
</article>

<style>
  .compact {
    width: 148px;
  }

  .card {
    width: 168px;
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

  .swatch {
    width: 72px;
    height: 96px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: #1c2430;
    color: var(--muted);
    font-weight: 800;
    overflow: hidden;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    image-rendering: pixelated;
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
