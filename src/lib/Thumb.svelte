<script module lang="ts">
  // Shared across all Thumb instances:
  // - LRU cache of loaded/failed URLs so virtualized remounts never flash or retry 404s
  // - Single shared IntersectionObserver instead of one per card
  // - Bounded concurrency queue prioritizing thumbnails closest to the viewport
  const MAX_CACHE = 2000;
  const MAX_ACTIVE = 6;
  const urlStatus = new Map<string, "ok" | "fail">();
  const hashCache = new Map<string, number>();

  function rememberStatus(url: string, state: "ok" | "fail") {
    urlStatus.delete(url);
    urlStatus.set(url, state);
    if (urlStatus.size > MAX_CACHE) {
      const oldest = urlStatus.keys().next().value;
      if (oldest !== undefined) urlStatus.delete(oldest);
    }
  }

  function seedHash(seed: string): number {
    let h = hashCache.get(seed);
    if (h !== undefined) return h;
    h = 7;
    for (const ch of seed) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
    if (hashCache.size >= MAX_CACHE) {
      const oldest = hashCache.keys().next().value;
      if (oldest !== undefined) hashCache.delete(oldest);
    }
    hashCache.set(seed, h);
    return h;
  }

  type Watcher = { el: Element; start: () => void };
  const watchers = new Map<Element, Watcher>();
  const waiting = new Set<Watcher>();
  let active = 0;
  let sharedObserver: IntersectionObserver | undefined;

  function getObserver(): IntersectionObserver {
    return (sharedObserver ??= new IntersectionObserver(
      (entries) => {
        let added = false;
        for (const e of entries) {
          const w = watchers.get(e.target);
          if (!w) continue;
          if (e.isIntersecting) {
            waiting.add(w);
            added = true;
          } else {
            waiting.delete(w);
          }
        }
        if (added) pump();
      },
      { rootMargin: "300px 0px" },
    ));
  }

  function startWatcher(w: Watcher) {
    waiting.delete(w);
    watchers.delete(w.el);
    sharedObserver?.unobserve(w.el);
    active++;
    w.start();
  }

  function pump() {
    const slots = MAX_ACTIVE - active;
    if (slots <= 0 || waiting.size === 0) return;

    if (waiting.size <= slots) {
      for (const w of [...waiting]) startWatcher(w);
      return;
    }

    const vh = window.innerHeight;
    const scored: { w: Watcher; dist: number }[] = [];
    for (const w of waiting) {
      const r = w.el.getBoundingClientRect();
      const dist = r.top > vh ? r.top - vh : r.bottom < 0 ? -r.bottom : 0;
      scored.push({ w, dist });
    }
    scored.sort((a, b) => a.dist - b.dist);
    for (let i = 0; i < slots && i < scored.length; i++) {
      startWatcher(scored[i].w);
    }
  }

  function release() {
    if (active > 0) active--;
    pump();
  }
</script>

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

  let el = $state<HTMLDivElement>();
  let failedUrl = $state<string | undefined>(undefined);
  let startedUrl = $state<string | undefined>(undefined);
  let loaded = $state(false);
  let pixelated = $state(false);
  let holdingUrl: string | null = null;

  const cached = $derived(src ? urlStatus.get(src) : undefined);
  const failed = $derived(!!src && (cached === "fail" || failedUrl === src));
  const shouldLoad = $derived(!!src && !failed && (big || cached === "ok" || startedUrl === src));
  const showImage = $derived(Boolean(src) && !failed);

  const SUITS: IconName[] = ["spade", "heart", "diamond", "club"];
  const PALETTES = [
    { a: "#3a1e28", b: "#1c1824", accent: "#fe5f55", ink: "#ffb4ae" },
    { a: "#1b2c44", b: "#141a29", accent: "#4b9cf5", ink: "#a8d2ff" },
    { a: "#1b362b", b: "#131d1e", accent: "#3fbf74", ink: "#98e8b8" },
    { a: "#3b2f19", b: "#1d1a18", accent: "#f2b93b", ink: "#ffe09a" },
    { a: "#2e2242", b: "#181626", accent: "#a978ff", ink: "#d6beff" },
    { a: "#1a343b", b: "#131c22", accent: "#3ec6d1", ink: "#a3edf2" },
  ] as const;

  const hash = $derived(seedHash(category ? `${title}:${category}` : title));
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

  function releaseSlot(url?: string) {
    if (holdingUrl !== null && (url === undefined || holdingUrl === url)) {
      holdingUrl = null;
      release();
    }
  }

  $effect(() => {
    void src;
    loaded = false;
    pixelated = false;
  });

  $effect(() => {
    const url = src;
    const node = el;
    if (!url || !node || big) return;
    const state = urlStatus.get(url);
    if (state === "ok" || state === "fail") return;

    if (typeof IntersectionObserver === "undefined") {
      startedUrl = url;
      return;
    }

    const w: Watcher = {
      el: node,
      start() {
        holdingUrl = url;
        startedUrl = url;
      },
    };
    watchers.set(node, w);
    getObserver().observe(node);

    return () => {
      watchers.delete(node);
      sharedObserver?.unobserve(node);
      waiting.delete(w);
      releaseSlot(url);
    };
  });

  function onImgLoad(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    const loadedUrl = img.getAttribute("src");
    if (loadedUrl) {
      rememberStatus(loadedUrl, "ok");
      releaseSlot(loadedUrl);
    }
    if (img.naturalWidth > 0) {
      pixelated = img.naturalWidth <= 256 || img.naturalHeight <= 256;
    }
    loaded = true;
  }

  function onImgError(e: Event) {
    const img = e.currentTarget as HTMLImageElement;
    const errUrl = img.getAttribute("src");
    if (errUrl) {
      rememberStatus(errUrl, "fail");
      if (errUrl === src) failedUrl = errUrl;
      releaseSlot(errUrl);
    }
    loaded = false;
    pixelated = false;
  }
</script>

<div
  class="thumb"
  class:big
  bind:this={el}
  style="--p-a: {palette.a}; --p-b: {palette.b}; --p-accent: {palette.accent}; --p-ink: {palette.ink};"
>
  {#if showImage}
    {#if !loaded}
      <div class="skeleton placeholder" aria-hidden="true"></div>
    {/if}
    {#if shouldLoad}
      {#key src}
        <img
          {src}
          {alt}
          decoding="async"
          fetchpriority={big ? "high" : "low"}
          class:loaded
          class:pixelated
          onload={onImgLoad}
          onerror={onImgError}
        />
      {/key}
    {/if}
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
    contain: layout style paint;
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
