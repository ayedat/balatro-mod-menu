import { marked } from "marked";
import DOMPurify from "dompurify";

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
  "target", "rel", "loading", "referrerpolicy",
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

let hookInstalled = false;

function ensureHook() {
  if (hookInstalled || !DOMPurify.isSupported) return;
  hookInstalled = true;
  DOMPurify.addHook("afterSanitizeAttributes", (node) => {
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
        node.setAttribute("src", parsed.href);
        node.setAttribute("loading", "lazy");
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

/** Render untrusted mod descriptions safely. */
export function renderMarkdown(md: string): string {
  ensureHook();
  const html = marked.parse(md, { async: false, gfm: true }) as string;
  return DOMPurify.sanitize(html, {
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
