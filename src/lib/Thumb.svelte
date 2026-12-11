<script lang="ts">
  let { src, title, big = false }: { src?: string; title: string; big?: boolean } = $props();
  let failed = $state(false);
  $effect(() => {
    void src;
    failed = false;
  });
  // stable color per mod so the fallback tiles don't all look the same
  const hue = $derived([...title].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7));
</script>

<div class="thumb" class:big style="--h: {hue}">
  {#if src && !failed}
    <img {src} alt="" loading="lazy" onerror={() => (failed = true)} />
  {:else}
    <span>{title.slice(0, 1).toUpperCase()}</span>
  {/if}
</div>

<style>
  .thumb {
    aspect-ratio: 16 / 9;
    border-radius: 10px;
    overflow: hidden;
    background: linear-gradient(135deg, hsl(var(--h) 45% 32%), hsl(calc(var(--h) + 40) 50% 20%));
    display: grid;
    place-items: center;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    image-rendering: pixelated;
  }
  span {
    font-size: 2.6rem;
    font-weight: 800;
    color: hsl(var(--h) 60% 80% / 0.8);
  }
  .big span {
    font-size: 4rem;
  }
</style>
