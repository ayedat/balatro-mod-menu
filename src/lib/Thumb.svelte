<script lang="ts">
  import Icon, { type IconName } from "./Icon.svelte";

  interface Props {
    src?: string;
    title: string;
    big?: boolean;
    alt?: string;
    category?: string;
  }

  let { src, title, big = false, alt = "", category }: Props = $props();

  let loaded = $state(false);
  let failed = $state(false);
  let pixelated = $state(false);
  let imgEl = $state<HTMLImageElement | null>(null);

  function syncImageMetrics(el: HTMLImageElement | null) {
    if (!el || !el.complete || el.naturalWidth <= 0) return false;
    pixelated = el.naturalWidth <= 256 || el.naturalHeight <= 256;
    loaded = true;
    return true;
  }

  // Reset image loading state whenever the mod / src changes (e.g. navigating deps in ModDetail)
  $effect(() => {
    void src;
    failed = false;
    pixelated = false;
    loaded = false;
    syncImageMetrics(imgEl);
  });

  const SUITS: IconName[] = ["spade", "heart", "diamond", "club"];
  // Curated Balatro-friendly card accents (crimson, chips blue, emerald, gold, violet, teal)
  const PALETTES = [
    { a: "#3a1e28", b: "#1c1824", accent: "#fe5f55", ink: "#ffb4ae" },
    { a: "#1b2c44", b: "#141a29", accent: "#4b9cf5", ink: "#a8d2ff" },
    { a: "#1b362b", b: "#131d1e", accent: "#3fbf74", ink: "#98e8b8" },
    { a: "#3b2f19", b: "#1d1a18", accent: "#f2b93b", ink: "#ffe09a" },
    { a: "#2e2242", b: "#181626", accent: "#a978ff", ink: "#d6beff" },
    { a: "#1a343b", b: "#131c22", accent: "#3ec6d1", ink: "#a3edf2" },
  ] as const;

  const hash = $derived.by(() => {
    const seed = category ? `${title}:${category}` : title;
    return [...seed].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7);
  });

  const palette = $derived(PALETTES[hash % PALETTES.length]);
  const suit = $derived(SUITS[(hash >>> 3) % SUITS.length]);

  const monogram = $derived.by(() => {
    const words = title
      .replace(/[^\p{L}\p{N}\s]/gu, " ")
      .trim()
      .split(/\s+/)
      .filter(Boolean);
    if (words.length >= 2) return (words[0][0] + words[1][0]).toUpperCase();
    const first = words[0] ?? title.trim();
    return first.slice(0, 2).toUpperCase() || "?";
  });

  const showImage = $derived(Boolean(src) && !failed);
</script>

<div
  class="thumb"
  class:big
  style="--p-a: {palette.a}; --p-b: {palette.b}; --p-accent: {palette.accent}; --p-ink: {palette.ink};"
>
  {#if showImage}
    {#if !loaded}
      <div class="skeleton placeholder" aria-hidden="true"></div>
    {/if}
    <img
      bind:this={imgEl}
      {src}
      {alt}
      loading="lazy"
      decoding="async"
      class:loaded
      class:pixelated
      onload={(e) => syncImageMetrics(e.currentTarget as HTMLImageElement)}
      onerror={() => {
        failed = true;
        loaded = false;
        pixelated = false;
      }}
    />
  {:else}
    <div class="emblem" aria-hidden="true">
      <span class="pip tl"><Icon name={suit} size={big ? 16 : 12} /></span>
      <span class="pip br"><Icon name={suit} size={big ? 16 : 12} /></span>
      <span class="watermark"><Icon name={suit} size={big ? 96 : 64} /></span>
      <span class="mono-mark">{monogram}</span>
    </div>
  {/if}
</div>

<style>
  .thumb {
    position: relative;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-md);
    overflow: hidden;
    background: linear-gradient(135deg, var(--p-a), var(--p-b));
    border: 1px solid var(--line-subtle);
    display: grid;
    place-items: center;
  }

  .placeholder {
    position: absolute;
    inset: 0;
    border-radius: 0;
  }

  img {
    position: relative;
    width: 100%;
    height: 100%;
    object-fit: cover;
    image-rendering: auto;
    opacity: 0;
    transition: opacity var(--dur-med) var(--ease-out);
  }

  img.pixelated {
    image-rendering: pixelated;
  }

  img.loaded {
    opacity: 1;
  }

  .emblem {
    position: relative;
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    background:
      radial-gradient(circle at 25% 20%, color-mix(in srgb, var(--p-accent) 22%, transparent), transparent 62%),
      linear-gradient(145deg, var(--p-a) 0%, var(--p-b) 100%);
    user-select: none;
  }

  .emblem::after {
    content: "";
    position: absolute;
    inset: 6px;
    border-radius: var(--radius-sm);
    border: 1px solid color-mix(in srgb, var(--p-accent) 28%, transparent);
    pointer-events: none;
  }

  .pip {
    position: absolute;
    color: color-mix(in srgb, var(--p-accent) 65%, transparent);
    line-height: 0;
  }

  .pip.tl {
    top: 11px;
    left: 12px;
  }

  .pip.br {
    right: 12px;
    bottom: 11px;
    transform: rotate(180deg);
  }

  .watermark {
    position: absolute;
    color: color-mix(in srgb, var(--p-accent) 12%, transparent);
    line-height: 0;
    transform: rotate(-10deg);
  }

  .mono-mark {
    position: relative;
    font-size: 2.15rem;
    font-weight: 800;
    letter-spacing: 0.04em;
    color: var(--p-ink);
    text-shadow: 0 2px 12px rgb(0 0 0 / 0.45);
  }

  .big .mono-mark {
    font-size: 3.4rem;
  }

  @media (prefers-reduced-motion: reduce) {
    img {
      transition: none;
    }
  }
</style>
