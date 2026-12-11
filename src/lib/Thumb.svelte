<script module lang="ts">
  // Shared across all Thumb instances:
  // - LRU cache of loaded/failed URLs so virtualized remounts & tab switches never flash or retry 404s
  // - Single shared IntersectionObserver instead of one per card
  // - Bounded concurrency queue prioritizing thumbnails closest to the viewport
  const MAX_CACHE = 2000;
  const MAX_ACTIVE = 6;
  const urlStatus = new Map<string, "ok" | "fail">();
  const hueCache = new Map<string, number>();

  function rememberStatus(url: string, state: "ok" | "fail") {
    urlStatus.delete(url);
    urlStatus.set(url, state);
    if (urlStatus.size > MAX_CACHE) {
      const oldest = urlStatus.keys().next().value;
      if (oldest !== undefined) urlStatus.delete(oldest);
    }
  }

  function titleHue(title: string): number {
    let h = hueCache.get(title);
    if (h !== undefined) return h;
    h = 7;
    for (const ch of title) h = (h * 31 + ch.charCodeAt(0)) % 360;
    if (hueCache.size >= MAX_CACHE) {
      const oldest = hueCache.keys().next().value;
      if (oldest !== undefined) hueCache.delete(oldest);
    }
    hueCache.set(title, h);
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

    // Fast path: everything queued fits in available slots — no layout reads needed
    if (waiting.size <= slots) {
      for (const w of [...waiting]) startWatcher(w);
      return;
    }

    // Read geometry once per queued element, then admit those closest to the viewport first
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
  let { src, title, big = false }: { src?: string; title: string; big?: boolean } = $props();
  let el = $state<HTMLDivElement>();
  let failedUrl = $state<string | undefined>(undefined);
  let startedUrl = $state<string | undefined>(undefined);
  let holdingUrl: string | null = null;

  const cached = $derived(src ? urlStatus.get(src) : undefined);
  const failed = $derived(!!src && (cached === "fail" || failedUrl === src));
  const shouldLoad = $derived(!!src && !failed && (big || cached === "ok" || startedUrl === src));
  // stable color per mod so the fallback tiles don't all look the same
  const hue = $derived(titleHue(title));

  function releaseSlot(url?: string) {
    if (holdingUrl !== null && (url === undefined || holdingUrl === url)) {
      holdingUrl = null;
      release();
    }
  }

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
</script>

<div class="thumb" class:big style="--h: {hue}" bind:this={el}>
  {#if src && !failed}
    {#if shouldLoad}
      {#key src}
        <img
          {src}
          alt=""
          decoding="async"
          fetchpriority={big ? "high" : "low"}
          onload={(e) => {
            const loadedUrl = e.currentTarget.getAttribute("src");
            if (loadedUrl) {
              rememberStatus(loadedUrl, "ok");
              releaseSlot(loadedUrl);
            }
          }}
          onerror={(e) => {
            const errUrl = e.currentTarget.getAttribute("src");
            if (errUrl) {
              rememberStatus(errUrl, "fail");
              if (errUrl === src) failedUrl = errUrl;
              releaseSlot(errUrl);
            }
          }}
        />
      {/key}
    {/if}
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
    contain: layout style paint;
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
