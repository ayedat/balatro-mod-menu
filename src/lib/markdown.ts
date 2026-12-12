type MarkedMod = typeof import("marked").marked;
type PurifyMod = typeof import("dompurify").default;

const ALLOWED_TAGS = [
  "h1", "h2", "h3", "h4", "h5", "h6",
  "p", "div", "span", "br", "hr", "blockquote", "pre", "code",
  "strong", "b", "em", "i", "u", "s", "del", "ins", "mark", "small", "sub", "sup",
  "kbd", "samp", "var", "abbr", "q", "cite", "time", "wbr", "center",
  "ul", "ol", "li", "dl", "dt", "dd",
  "table", "thead", "tbody", "tfoot", "tr", "th", "td", "caption", "colgroup", "col",
  "details", "summary", "figure", "figcaption",
  "a", "img",
];

const ALLOWED_ATTR = [
  "href", "src", "alt", "title", "align", "width", "height",
  "colspan", "rowspan", "scope", "start", "open",
  "target", "rel", "loading", "decoding", "referrerpolicy",
];

const FORBID_TAGS = [
  "style", "script", "iframe", "object", "embed",
  "form", "input", "button", "select", "textarea", "option", "optgroup", "fieldset", "label",
  "base", "meta", "link", "svg", "math", "dialog", "template", "noscript",
  "audio", "video", "source", "track", "canvas",
];

const FORBID_CONTENTS = [
  "style", "script", "svg", "math", "iframe", "object", "embed", "template", "noscript",
];

const FORBID_ATTR = [
  "style", "class", "id", "name", "srcdoc", "formaction", "action", "xlink:href", "ping", "autoplay", "controls",
];

const MAX_CACHE_ENTRIES = 48;

let markedMod: MarkedMod | null = null;
let purifyMod: PurifyMod | null = null;
let loadPromise: Promise<void> | null = null;
let hookInstalled = false;
/** Base for relative links and images in the document being sanitized. */
let currentBase: DocBase | null = null;

/** Where relative paths in a GitHub markdown file point. */
export interface DocBase {
  /** For images, like `https://raw.githubusercontent.com/o/r/HEAD/`. */
  raw: string;
  /** For links, like `https://github.com/o/r/blob/HEAD/`. */
  web: string;
}

function isRelativePath(v: string): boolean {
  const t = v.trim();
  if (!t || t.startsWith("#") || t.startsWith("//")) return false;
  return !/^[a-z][a-z0-9+.-]*:/i.test(t);
}

function resolveAgainst(v: string, base: string): string | null {
  try {
    const u = new URL(v.trim().replace(/^\.?\//, ""), base);
    return u.protocol === "https:" ? u.href : null;
  } catch {
    return null;
  }
}

/** `github.com/o/r/blob/x/img.png` shows an html page; ask for the file itself. */
function rawGithubImage(src: string): string {
  const m = /^https:\/\/github\.com\/([^/]+)\/([^/]+)\/blob\/(.+)$/i.exec(src);
  if (!m || /[?#]/.test(m[3])) return src;
  return `https://raw.githubusercontent.com/${m[1]}/${m[2]}/${m[3]}`;
}

// Bounded LRU cache of rendered HTML keyed by raw markdown string.
const renderCache = new Map<string, string>();

function cacheGet(md: string): string | undefined {
  const hit = renderCache.get(md);
  if (hit === undefined) return undefined;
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

function parseHttpUrl(raw: string): URL | null {
  const trimmed = raw.trim();
  if (!/^https?:\/\//i.test(trimmed)) return null;
  try {
    const u = new URL(trimmed);
    return u.protocol === "https:" || u.protocol === "http:" ? u : null;
  } catch {
    return null;
  }
}

/** True only for well-formed https:// URLs safe to pass to the external opener. */
export function isSafeHttpsUrl(raw: string): boolean {
  const trimmed = raw.trim();
  if (!/^https:\/\//i.test(trimmed)) return false;
  try {
    return new URL(trimmed).protocol === "https:";
  } catch {
    return false;
  }
}

function ensureHook() {
  if (hookInstalled || !purifyMod || !purifyMod.isSupported) return;
  hookInstalled = true;
  // Resolve relative paths before the URI allowlist drops them.
  purifyMod.addHook("uponSanitizeAttribute", (node, data) => {
    if (!currentBase) return;
    const name = data.attrName;
    if (node.tagName === "IMG" && name === "src" && isRelativePath(data.attrValue)) {
      const r = resolveAgainst(data.attrValue, currentBase.raw);
      if (r) data.attrValue = r;
    } else if (node.tagName === "A" && name === "href" && isRelativePath(data.attrValue)) {
      const r = resolveAgainst(data.attrValue, currentBase.web);
      if (r) data.attrValue = r;
    }
  });
  purifyMod.addHook("afterSanitizeAttributes", (node) => {
    if (node.tagName === "A") {
      const raw = node.getAttribute("href");
      const parsed = raw ? parseHttpUrl(raw) : null;
      if (parsed) {
        node.setAttribute("href", parsed.href);
        node.setAttribute("target", "_blank");
        node.setAttribute("rel", "noopener noreferrer");
      } else {
        node.removeAttribute("href");
        node.removeAttribute("target");
        node.removeAttribute("rel");
      }
    } else if (node.tagName === "IMG") {
      const raw = node.getAttribute("src");
      const parsed = raw ? parseHttpUrl(raw) : null;
      if (parsed) {
        node.setAttribute("src", rawGithubImage(parsed.href));
        node.setAttribute("loading", "lazy");
        node.setAttribute("decoding", "async");
        node.setAttribute("referrerpolicy", "no-referrer");
      } else {
        node.removeAttribute("src");
      }
    } else {
      node.removeAttribute("href");
      node.removeAttribute("src");
      node.removeAttribute("target");
      node.removeAttribute("rel");
    }
  });
}

function sanitize(html: string, base: DocBase | null = null): string {
  ensureHook();
  currentBase = base;
  try {
    return sanitizeWithHooks(html);
  } finally {
    currentBase = null;
  }
}

function sanitizeWithHooks(html: string): string {
  return purifyMod!.sanitize(html, {
    ALLOWED_NAMESPACES: ["http://www.w3.org/1999/xhtml"],
    ALLOWED_TAGS,
    ALLOWED_ATTR,
    FORBID_TAGS,
    FORBID_CONTENTS,
    FORBID_ATTR,
    ALLOW_DATA_ATTR: false,
    ALLOW_ARIA_ATTR: false,
    ALLOW_UNKNOWN_PROTOCOLS: false,
    SANITIZE_DOM: true,
    SANITIZE_NAMED_PROPS: true,
    ALLOWED_URI_REGEXP: /^https?:\/\//i,
  });
}

/** Wrap tables after sanitization so the scroll class is not stripped by the allowlist. */
function wrapTables(html: string): string {
  if (!html.includes("<table")) return html;
  return html
    .replace(/<table(\s|>)/gi, '<div class="md-table"><table$1')
    .replace(/<\/table>/gi, "</table></div>");
}

function renderWithLoaded(md: string, base: DocBase | null = null): string {
  const key = base ? `${base.raw}\u0000${base.web}\u0000${md}` : md;
  const cached = cacheGet(key);
  if (cached !== undefined) return cached;
  const html = markedMod!.parse(md, { async: false, gfm: true }) as string;
  const clean = wrapTables(sanitize(html, base));
  cacheSet(key, clean);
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
        ensureHook();
      })
      .catch((err) => {
        loadPromise = null;
        throw err;
      });
  }
  return loadPromise;
}

/** Render untrusted mod descriptions safely, lazily loading `marked` and `dompurify`. */
export async function renderMarkdownAsync(md: string, base: DocBase | null = null): Promise<string> {
  if (!md.trim()) return "";
  await preloadMarkdown();
  return renderWithLoaded(md, base);
}

const BADGE_HOSTS = [
  "shields.io",
  "badgen.net",
  "badge.fury.io",
  "forthebadge.com",
  "ko-fi.com",
  "buymeacoffee.com",
  "contrib.rocks",
  "star-history.com",
  "api.star-history.com",
  "codecov.io",
  "app.codacy.com",
  "visitor-badge",
  "hits.seeyoufarm.com",
  "komarev.com",
  "discordapp.com/api/guilds",
  "dcbadge",
];

/** True for badges, buttons and tiny icons that don't belong in a gallery. */
export function isBadgeImage(src: string, width?: string | null, height?: string | null): boolean {
  const lower = src.toLowerCase();
  if (BADGE_HOSTS.some((h) => lower.includes(h))) return true;
  if (/\/badge(s)?\b|badge\.svg|\/workflows\/.+\.svg|[?&]style=(flat|for-the-badge|plastic)/.test(lower)) return true;
  if (/\.svg(\?|#|$)/.test(lower)) return true;
  const w = width ? parseInt(width, 10) : NaN;
  const h = height ? parseInt(height, 10) : NaN;
  if ((!Number.isNaN(w) && w < 120) || (!Number.isNaN(h) && h < 80)) return true;
  return false;
}

/** Screenshot-like images from rendered, sanitized html, in order, without duplicates. */
export function galleryImages(html: string, limit = 12): string[] {
  if (!html || !html.includes("<img") || typeof DOMParser === "undefined") return [];
  const doc = new DOMParser().parseFromString(html, "text/html");
  const out: string[] = [];
  for (const img of Array.from(doc.querySelectorAll("img"))) {
    const src = img.getAttribute("src");
    if (!src || !isSafeHttpsUrl(src)) continue;
    if (isBadgeImage(src, img.getAttribute("width"), img.getAttribute("height"))) continue;
    if (!out.includes(src)) out.push(src);
    if (out.length >= limit) break;
  }
  return out;
}

/**
 * Render untrusted mod descriptions safely (backwards-compatible synchronous signature).
 * Uses lazily loaded `marked` + `dompurify` once `preloadMarkdown()` has resolved,
 * with a safe HTML-escaped fallback if invoked before preload completes.
 */
export function renderMarkdown(md: string): string {
  if (!md.trim()) return "";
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
