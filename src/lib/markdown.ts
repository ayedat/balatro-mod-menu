import { marked } from "marked";
import DOMPurify from "dompurify";

/** Render untrusted mod descriptions safely. */
export function renderMarkdown(md: string): string {
  const html = marked.parse(md, { async: false, gfm: true }) as string;
  return DOMPurify.sanitize(html, { FORBID_TAGS: ["style", "form", "input", "iframe"] });
}
