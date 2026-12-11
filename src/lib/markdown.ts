import { marked } from "marked";
import DOMPurify from "dompurify";

let hookRegistered = false;

function ensurePurifyHook() {
  if (hookRegistered || typeof window === "undefined") return;
  hookRegistered = true;

  DOMPurify.addHook("afterSanitizeAttributes", (node) => {
    if (node.tagName === "A") {
      const href = node.getAttribute("href");
      if (href && /^https?:\/\//i.test(href)) {
        node.setAttribute("target", "_blank");
        node.setAttribute("rel", "noopener noreferrer");
      } else if (href && !/^mailto:/i.test(href) && !href.startsWith("#")) {
        node.removeAttribute("href");
      }
    }

    if (node.tagName === "IMG") {
      const src = node.getAttribute("src");
      if (src && !/^https?:\/\//i.test(src)) {
        node.removeAttribute("src");
      } else {
        node.setAttribute("loading", "lazy");
        node.setAttribute("decoding", "async");
      }
    }
  });
}

/** Render untrusted mod descriptions safely. */
export function renderMarkdown(md: string): string {
  if (!md || !md.trim()) return "";

  ensurePurifyHook();

  const rawHtml = marked.parse(md, { async: false, gfm: true }) as string;
  // Wrap GFM tables in a horizontally scrollable container before sanitization.
  const wrapped = rawHtml
    .replace(/<table(\s|>)/gi, '<div class="md-table"><table$1')
    .replace(/<\/table>/gi, "</table></div>");

  return DOMPurify.sanitize(wrapped, {
    FORBID_TAGS: ["style", "form", "input", "textarea", "select", "button", "iframe", "object", "embed", "script"],
    FORBID_ATTR: ["style", "onerror", "onload"],
    ADD_ATTR: ["target", "rel", "loading", "decoding"],
  });
}
