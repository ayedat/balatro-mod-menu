type MarkedMod = typeof import("marked").marked;
type PurifyMod = typeof import("dompurify").default;

const SANITIZE_OPTS = { FORBID_TAGS: ["style", "form", "input", "iframe"] };
const MAX_CACHE_ENTRIES = 48;

let markedMod: MarkedMod | null = null;
let purifyMod: PurifyMod | null = null;
let loadPromise: Promise<void> | null = null;

// Bounded LRU cache of rendered HTML keyed by raw markdown string.
const renderCache = new Map<string, string>();

function cacheGet(md: string): string | undefined {
  const hit = renderCache.get(md);
  if (hit === undefined) return undefined;
  // Refresh recency
  renderCache.delete(md);
  renderCache.set(md, hit);
  return hit;
}

function cacheSet(md: string, html: string): void {
  if (renderCache.size >= MAX_CACHE_ENTRIES) {
    const oldest = renderCache.keys().next().value;
    if (oldest !== undefined) renderCache.delete(oldest);
  }
  renderCache.set(md, html);
}

function renderWithLoaded(md: string): string {
  const cached = cacheGet(md);
  if (cached !== undefined) return cached;
  const html = markedMod!.parse(md, { async: false, gfm: true }) as string;
  const clean = purifyMod!.sanitize(html, SANITIZE_OPTS);
  cacheSet(md, clean);
  return clean;
}

/** Preload `marked` and `dompurify` chunks on demand so they stay out of the startup bundle. */
export function preloadMarkdown(): Promise<void> {
  if (markedMod && purifyMod) return Promise.resolve();
  if (!loadPromise) {
    loadPromise = Promise.all([import("marked"), import("dompurify")])
      .then(([m, d]) => {
        markedMod = m.marked;
        purifyMod = d.default;
      })
      .catch((err) => {
        loadPromise = null;
        throw err;
      });
  }
  return loadPromise;
}

/** Render untrusted mod descriptions safely, lazily loading `marked` and `dompurify`. */
export async function renderMarkdownAsync(md: string): Promise<string> {
  if (!md) return "";
  await preloadMarkdown();
  return renderWithLoaded(md);
}

/**
 * Render untrusted mod descriptions safely (backwards-compatible synchronous signature).
 * Uses lazily loaded `marked` + `dompurify` once `preloadMarkdown()` has resolved,
 * with a safe HTML-escaped fallback if invoked before preload completes.
 */
export function renderMarkdown(md: string): string {
  if (!md) return "";
  if (markedMod && purifyMod) return renderWithLoaded(md);
  void preloadMarkdown();
  const escaped = md
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/\r?\n\r?\n+/g, "</p><p>")
    .replace(/\r?\n/g, "<br>");
  return `<p>${escaped}</p>`;
}
