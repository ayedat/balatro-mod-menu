<script lang="ts">
  import Icon from "./Icon.svelte";
  import { backdropClose, modal } from "./modal";

  let { images, title }: { images: string[]; title: string } = $props();

  let index = $state(0);
  let viewer = $state<number | null>(null);
  // Images that failed to load drop out of the strip.
  let broken = $state<string[]>([]);

  const shown = $derived(images.filter((src) => !broken.includes(src)));
  const current = $derived(shown[Math.min(index, Math.max(shown.length - 1, 0))]);

  $effect(() => {
    // New mod: start from the first image.
    void images;
    index = 0;
    viewer = null;
    broken = [];
  });

  function fail(src: string) {
    if (!broken.includes(src)) broken = [...broken, src];
  }

  function step(delta: number) {
    if (!shown.length) return;
    if (viewer !== null) {
      viewer = (viewer + delta + shown.length) % shown.length;
      index = viewer;
    } else {
      index = (index + delta + shown.length) % shown.length;
    }
  }

  /** Move the viewer to <body> so the detail sheet's transform doesn't box it in. */
  function portal(node: HTMLElement) {
    document.body.appendChild(node);
    return {
      destroy() {
        node.remove();
      },
    };
  }

  function onViewerKey(e: KeyboardEvent) {
    if (e.key === "ArrowRight") {
      e.preventDefault();
      step(1);
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      step(-1);
    }
  }
</script>

{#if current}
  <div class="gallery" aria-label="Screenshots of {title}" role="group">
    <button
      type="button"
      class="main"
      title="View full size"
      aria-label="View image {index + 1} of {shown.length} full size"
      onclick={() => (viewer = index)}
    >
      {#key current}
        <img
          src={current}
          alt="{title} screenshot {index + 1}"
          referrerpolicy="no-referrer"
          decoding="async"
          onerror={() => fail(current)}
        />
      {/key}
      {#if shown.length > 1}
        <span class="count"><Icon name="image" size={12} /> {index + 1}/{shown.length}</span>
      {/if}
    </button>

    {#if shown.length > 1}
      <button type="button" class="nav prev" aria-label="Previous image" onclick={() => step(-1)}>
        <Icon name="chevron-left" size={18} />
      </button>
      <button type="button" class="nav next" aria-label="Next image" onclick={() => step(1)}>
        <Icon name="chevron-right" size={18} />
      </button>

      <div class="strip">
        {#each shown as src, i (src)}
          <button
            type="button"
            class="tile"
            class:on={i === index}
            aria-label="Show image {i + 1}"
            aria-current={i === index}
            onclick={() => (index = i)}
          >
            <img {src} alt="" loading="lazy" decoding="async" referrerpolicy="no-referrer" onerror={() => fail(src)} />
          </button>
        {/each}
      </div>
    {/if}
  </div>
{/if}

{#if viewer !== null && shown[viewer]}
  <div class="modal-backdrop viewer-backdrop" role="presentation" use:portal use:backdropClose={{ onclose: () => (viewer = null) }}>
    <div
      class="viewer"
      role="dialog"
      aria-modal="true"
      aria-label="{title} image {viewer + 1} of {shown.length}"
      tabindex="-1"
      onkeydown={onViewerKey}
      use:modal={{ onclose: () => (viewer = null) }}
    >
      <img src={shown[viewer]} alt="{title} screenshot {viewer + 1}" referrerpolicy="no-referrer" />
      <button type="button" class="viewer-close" aria-label="Close image" data-autofocus onclick={() => (viewer = null)}>
        <Icon name="x" size={18} />
      </button>
      {#if shown.length > 1}
        <button type="button" class="nav prev big" aria-label="Previous image" onclick={() => step(-1)}>
          <Icon name="chevron-left" size={22} />
        </button>
        <button type="button" class="nav next big" aria-label="Next image" onclick={() => step(1)}>
          <Icon name="chevron-right" size={22} />
        </button>
        <span class="viewer-count">{viewer + 1} / {shown.length}</span>
      {/if}
    </div>
  </div>
{/if}

<style>
  .gallery {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }

  .main {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 16 / 10;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--bg-subtle);
    overflow: hidden;
    cursor: zoom-in;
    box-shadow: var(--shadow-md);
  }

  .main img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
    animation: bmm-fade-in var(--dur-fast) var(--ease-out) both;
  }

  .count {
    position: absolute;
    right: 8px;
    bottom: 8px;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 8px;
    border-radius: var(--radius-pill);
    background: rgb(0 0 0 / 0.6);
    color: #fff;
    font-size: 0.72rem;
    font-weight: 600;
  }

  .nav {
    position: absolute;
    top: calc((100% - 62px) / 2);
    transform: translateY(-50%);
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    border: 1px solid rgb(255 255 255 / 0.18);
    background: rgb(0 0 0 / 0.55);
    color: #fff;
    cursor: pointer;
    opacity: 0.85;
    transition: opacity var(--dur-fast) var(--ease-out);
  }

  .nav:hover {
    opacity: 1;
  }

  .nav.prev {
    left: 8px;
  }

  .nav.next {
    right: 8px;
  }

  .strip {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    padding-bottom: 2px;
  }

  .tile {
    flex: none;
    width: 76px;
    height: 48px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
    overflow: hidden;
    cursor: pointer;
    opacity: 0.65;
    transition:
      opacity var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }

  .tile:hover {
    opacity: 1;
  }

  .tile.on {
    opacity: 1;
    border-color: var(--gold);
  }

  .tile img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .viewer-backdrop {
    z-index: calc(var(--z-modal) + 2);
    background: rgb(0 0 0 / 0.86);
  }

  .viewer {
    position: relative;
    max-width: 100%;
    max-height: 100%;
    display: grid;
    place-items: center;
    outline: none;
  }

  .viewer img {
    max-width: min(1400px, calc(100vw - 120px));
    max-height: calc(100vh - 100px);
    object-fit: contain;
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-lg);
  }

  .viewer-close {
    position: fixed;
    top: 16px;
    right: 16px;
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    border: 1px solid rgb(255 255 255 / 0.2);
    background: rgb(0 0 0 / 0.6);
    color: #fff;
    cursor: pointer;
  }

  .nav.big {
    position: fixed;
    top: 50%;
    width: 44px;
    height: 44px;
  }

  .nav.big.prev {
    left: 16px;
  }

  .nav.big.next {
    right: 16px;
  }

  .viewer-count {
    position: fixed;
    bottom: 16px;
    left: 50%;
    transform: translateX(-50%);
    color: rgb(255 255 255 / 0.8);
    font-size: 0.82rem;
    font-weight: 600;
  }
</style>
