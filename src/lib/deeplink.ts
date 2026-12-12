/** Pure parser & validator for balatro-mod-menu:// deep links. */

export type ParsedDeepLink =
  | { kind: "mod"; id: string }
  | { kind: "link"; link: string; host: string }
  | { kind: "pack"; code: string }
  | { kind: "bad"; why: string };

export type UrlCheck = { ok: true; url: string; host: string } | { ok: false; why: string };

const SCHEME = /^balatro-mod-menu:\/\//i;
const CTRL_CHARS = /[\u0000-\u001f\u007f]/;
const GITHUB_SEG = /^[A-Za-z0-9_.-]+$/;

function isDisallowedHost(host: string): boolean {
  const h = host.toLowerCase();
  if (!h) return true;
  if (h === "localhost" || h.endsWith(".localhost") || h.endsWith(".local") || h.endsWith(".internal")) {
    return true;
  }
  // Reject IPv6 literals (loopback [::1], link-local, unique-local, mapped IPv4, etc.)
  if (h.startsWith("[") || h.includes(":")) return true;
  // Require a public-looking multi-label hostname or public IPv4
  if (!h.includes(".")) return true;

  const ipv4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/.exec(h);
  if (ipv4) {
    const [a, b] = [Number(ipv4[1]), Number(ipv4[2])];
    if (a === 0 || a === 10 || a === 127) return true;
    if (a === 169 && b === 254) return true;
    if (a === 172 && b >= 16 && b <= 31) return true;
    if (a === 192 && b === 168) return true;
    if (a === 100 && b >= 64 && b <= 127) return true;
  }
  return false;
}

function isSupportedInstallTarget(u: URL): boolean {
  const host = u.hostname.toLowerCase();
  const path = u.pathname;
  if (host === "github.com" || host === "www.github.com") {
    const parts = path.split("/").filter(Boolean);
    if (parts.length >= 2) {
      const owner = parts[0];
      const repo = parts[1].replace(/\.git$/i, "");
      if (
        owner !== "." &&
        owner !== ".." &&
        repo !== "." &&
        repo !== ".." &&
        GITHUB_SEG.test(owner) &&
        GITHUB_SEG.test(repo)
      ) {
        return true;
      }
    }
  }
  const file = path.split("/").pop() ?? "";
  return /\.zip$/i.test(file) && file.length > 4;
}

/** Validate an external install URL (must be public https:// GitHub repo or .zip). */
export function validateInstallUrl(raw: string): UrlCheck {
  const trimmed = raw.trim();
  if (!trimmed || CTRL_CHARS.test(trimmed)) {
    return { ok: false, why: "that link isn't a valid https:// URL" };
  }
  let u: URL;
  try {
    u = new URL(trimmed);
  } catch {
    return { ok: false, why: "that link isn't a valid https:// URL" };
  }
  if (u.protocol !== "https:") {
    return { ok: false, why: "only https:// links are allowed" };
  }
  if (u.username || u.password) {
    return { ok: false, why: "links with embedded credentials aren't allowed" };
  }
  if (isDisallowedHost(u.hostname)) {
    return { ok: false, why: "links to local or private hosts aren't allowed" };
  }
  if (!isSupportedInstallTarget(u)) {
    return { ok: false, why: "only GitHub repository links or direct .zip links can be installed" };
  }
  return { ok: true, url: u.href, host: u.hostname };
}

function safeDecode(s: string): string | null {
  try {
    return decodeURIComponent(s);
  } catch {
    return null;
  }
}

/**
 * Parse a `balatro-mod-menu://` deep link without network calls or side effects.
 * Supported forms:
 *   balatro-mod-menu://install?url=<https url>
 *   balatro-mod-menu://install?id=<mod id>
 *   balatro-mod-menu://install/<mod id>
 *   balatro-mod-menu://link/<url>  | balatro-mod-menu://link?url=<https url>
 *   balatro-mod-menu://pack/<code> | balatro-mod-menu://pack?code=<code>
 */
export function parseDeepLink(raw: string): ParsedDeepLink {
  const trimmed = raw.trim();
  if (!trimmed || CTRL_CHARS.test(trimmed) || !SCHEME.test(trimmed)) {
    return { kind: "bad", why: "that link isn't something this app understands" };
  }

  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { kind: "bad", why: "that link is malformed" };
  }

  if (parsed.protocol.toLowerCase() !== "balatro-mod-menu:") {
    return { kind: "bad", why: "that link isn't something this app understands" };
  }

  let action = parsed.hostname.toLowerCase();
  let rawPath = parsed.pathname.replace(/^\/+/, "");
  if (!action) {
    const slash = rawPath.indexOf("/");
    if (slash === -1) {
      action = rawPath.toLowerCase();
      rawPath = "";
    } else {
      action = rawPath.slice(0, slash).toLowerCase();
      rawPath = rawPath.slice(slash + 1);
    }
  }

  const queryUrl = parsed.searchParams.get("url");
  const queryId = parsed.searchParams.get("id");
  const queryCode = parsed.searchParams.get("code");

  if (action === "install") {
    if (queryUrl !== null) {
      const check = validateInstallUrl(queryUrl);
      return check.ok ? { kind: "link", link: check.url, host: check.host } : { kind: "bad", why: check.why };
    }
    if (queryId !== null) {
      const id = queryId.trim();
      return id ? { kind: "mod", id } : { kind: "bad", why: "missing mod id in link" };
    }
    if (!rawPath) {
      return { kind: "bad", why: "missing mod or url in link" };
    }
    const decoded = safeDecode(rawPath);
    if (decoded === null) return { kind: "bad", why: "that link is malformed" };
    const id = decoded.replace(/\/+$/, "").trim();
    return id ? { kind: "mod", id } : { kind: "bad", why: "missing mod id in link" };
  }

  if (action === "link") {
    let candidate: string;
    if (queryUrl !== null) {
      candidate = queryUrl;
    } else if (rawPath) {
      if (/^https?:\/\//i.test(rawPath)) {
        // Unencoded URL in path: preserve its query string without double-decoding
        candidate = parsed.search ? `${rawPath}${parsed.search}` : rawPath;
      } else {
        const decoded = safeDecode(rawPath);
        if (decoded === null) return { kind: "bad", why: "that link is malformed" };
        candidate = decoded;
      }
    } else {
      return { kind: "bad", why: "missing url in link" };
    }
    const check = validateInstallUrl(candidate);
    return check.ok ? { kind: "link", link: check.url, host: check.host } : { kind: "bad", why: check.why };
  }

  if (action === "pack") {
    let code: string;
    if (queryCode !== null) {
      code = queryCode.trim();
    } else if (rawPath) {
      const decoded = safeDecode(rawPath);
      if (decoded === null) return { kind: "bad", why: "that link is malformed" };
      code = decoded.replace(/\/+$/, "").trim();
    } else {
      return { kind: "bad", why: "missing modpack code in link" };
    }
    return code ? { kind: "pack", code } : { kind: "bad", why: "missing modpack code in link" };
  }

  return { kind: "bad", why: "that link isn't something this app understands" };
}
