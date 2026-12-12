<script lang="ts">
  import { cssHex } from "./creator";

  interface Props {
    corner: string;
    glyph: string;
    colour: string;
    compact?: boolean;
  }

  let { corner, glyph, colour, compact = false }: Props = $props();
  const ink = $derived(cssHex(colour, "1A1208"));
</script>

<div class="face" class:compact style:color={ink} aria-hidden="true">
  <span class="corner">{corner}</span>
  <span class="glyph">{glyph}</span>
  <span class="corner flip">{corner}</span>
</div>

<style>
  .face {
    width: 108px;
    height: 148px;
    display: grid;
    grid-template-rows: auto 1fr auto;
    padding: 8px;
    border-radius: 10px;
    border: 2px solid color-mix(in srgb, currentColor 55%, #1a1208);
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.7), transparent 55%),
      linear-gradient(180deg, #fffaf2, #f3ead8);
    box-shadow: var(--shadow-card);
    font-weight: 800;
  }

  .compact {
    width: 72px;
    height: 100px;
    padding: 6px;
    border-radius: 8px;
  }

  .corner {
    font-size: 0.95rem;
    line-height: 1;
  }

  .compact .corner {
    font-size: 0.75rem;
  }

  .flip {
    justify-self: end;
    transform: rotate(180deg);
  }

  .glyph {
    align-self: center;
    justify-self: center;
    font-size: 1.8rem;
    line-height: 1;
  }

  .compact .glyph {
    font-size: 1.25rem;
  }
</style>
