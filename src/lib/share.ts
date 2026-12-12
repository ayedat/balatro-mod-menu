/** Sharing Create-tab mods: types for the share commands and art helpers. */
import type { CreatorMod } from "./types";

export const CREATION_TOPIC = "made-with-balatro-mod-menu";

export interface SharedTo {
  github_repo?: string;
  github_version?: string;
  thunderstore_package?: string;
  thunderstore_version?: string;
}

export interface ShareStatus {
  github_login: string | null;
  /** Sign-in with a code is built in; otherwise ask for a pasted token. */
  device_flow: boolean;
  thunderstore_team: string | null;
  shared: SharedTo | null;
}

export interface DeviceCode {
  device_code: string;
  user_code: string;
  verification_uri: string;
  expires_in: number;
  interval: number;
}

export type DevicePoll =
  | { status: "pending" }
  | { status: "slow_down"; interval: number }
  | { status: "done"; login: string }
  | { status: "expired" }
  | { status: "denied" };

export interface PublishRequest {
  id: string;
  repo: string;
  thumbnail_png?: string | null;
  notes?: string | null;
}

export interface PublishResult {
  repo_url: string;
  release_url: string;
  version: string;
  created: boolean;
  unchanged: boolean;
}

export interface ThunderstoreRequest {
  id: string;
  name: string;
  icon_png: string;
  website_url: string;
  dependencies: string[];
}

export interface ThunderstoreResult {
  package_url: string;
  version: string;
}

/** Same rules as the Rust side. */
export function suggestRepoName(name: string): string {
  const out = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 80);
  return out || "balatro-mod";
}

export function validRepoName(name: string): boolean {
  return (
    /^[A-Za-z0-9._-]{1,100}$/.test(name) && name !== "." && name !== ".." && !name.toLowerCase().endsWith(".git")
  );
}

export function suggestTsName(name: string): string {
  const out = name
    .trim()
    .replace(/[^A-Za-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 128);
  return out || "Balatro_Mod";
}

export function validTsName(name: string): boolean {
  return /^[A-Za-z0-9_]{1,128}$/.test(name);
}

/** Thunderstore wants plain x.y.z. */
export function tsVersion(v: string): string | null {
  const core = v.split(/[-+~]/)[0];
  return /^\d+\.\d+\.\d+$/.test(core) ? core : null;
}

/** `balatro-mod-menu://` link that installs a shared repo in the app. */
export function installLink(repoUrl: string): string {
  return `balatro-mod-menu://install?url=${encodeURIComponent(repoUrl)}`;
}

export function tokenUrl(): string {
  return "https://github.com/settings/tokens/new?scopes=public_repo&description=Balatro%20Mod%20Menu";
}

// ---------------------------------------------------------------------------
// Thumbnail (Browse cards) and Thunderstore icon, drawn from the mod's art
// ---------------------------------------------------------------------------

export interface CardArt {
  /** 2x art data URL, or null for the placeholder. */
  url: string | null;
  bg: string;
  fg: string;
  glyph: string;
}

const hex = (s: string) => (s.startsWith("#") ? s : `#${s}`);

function loadImage(url: string): Promise<HTMLImageElement | null> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => resolve(null);
    img.src = url;
  });
}

/** Cards to draw, jokers first, at most `max`. */
export function cardsOf(mod: CreatorMod, art: Record<string, string | null>, max = 5): CardArt[] {
  const items = [...mod.jokers, ...mod.consumables];
  return items.slice(0, max).map((it) => ({
    url: art[it.key] ?? null,
    bg: it.placeholder.bg,
    fg: it.placeholder.fg,
    glyph: it.placeholder.glyph,
  }));
}

async function drawCard(ctx: CanvasRenderingContext2D, card: CardArt, x: number, y: number, w: number, h: number) {
  const img = card.url ? await loadImage(card.url) : null;
  ctx.save();
  ctx.shadowColor = "rgba(0,0,0,0.55)";
  ctx.shadowBlur = Math.round(w * 0.12);
  ctx.shadowOffsetY = Math.round(w * 0.05);
  if (img) {
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(img, x, y, w, h);
  } else {
    const r = Math.round(w * 0.08);
    ctx.fillStyle = hex(card.fg);
    ctx.beginPath();
    ctx.roundRect(x, y, w, h, r);
    ctx.fill();
    ctx.shadowColor = "transparent";
    const b = Math.max(3, Math.round(w * 0.05));
    ctx.fillStyle = hex(card.bg);
    ctx.beginPath();
    ctx.roundRect(x + b, y + b, w - 2 * b, h - 2 * b, Math.max(1, r - b));
    ctx.fill();
    ctx.fillStyle = hex(card.fg);
    ctx.font = `700 ${Math.round(w * 0.42)}px system-ui, sans-serif`;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(card.glyph || "?", x + w / 2, y + h / 2);
  }
  ctx.restore();
}

function feltBackground(ctx: CanvasRenderingContext2D, w: number, h: number, badge: string) {
  const g = ctx.createRadialGradient(w / 2, h * 0.45, h * 0.1, w / 2, h / 2, Math.max(w, h) * 0.75);
  g.addColorStop(0, "#2f6b4f");
  g.addColorStop(1, "#173a2b");
  ctx.fillStyle = g;
  ctx.fillRect(0, 0, w, h);
  ctx.fillStyle = hex(badge);
  ctx.globalAlpha = 0.85;
  ctx.fillRect(0, h - Math.max(6, Math.round(h * 0.025)), w, h);
  ctx.globalAlpha = 1;
}

/** Fan of up to five cards on felt, as a base64 PNG (no `data:` prefix). */
export async function renderThumbnail(mod: CreatorMod, art: Record<string, string | null>): Promise<string> {
  const W = 640;
  const H = 360;
  const c = document.createElement("canvas");
  c.width = W;
  c.height = H;
  const ctx = c.getContext("2d");
  if (!ctx) throw new Error("no canvas");
  feltBackground(ctx, W, H, mod.badge_colour);
  const cards = cardsOf(mod, art, 5);
  const cw = 142;
  const ch = 190;
  const n = Math.max(1, cards.length);
  const spread = n === 1 ? 0 : Math.min(120, 440 / (n - 1));
  const angle = n === 1 ? 0 : Math.min(9, 36 / (n - 1));
  for (let i = 0; i < cards.length; i++) {
    const off = i - (n - 1) / 2;
    ctx.save();
    ctx.translate(W / 2 + off * spread, H / 2 + 12 + Math.abs(off) * 8);
    ctx.rotate((off * angle * Math.PI) / 180);
    await drawCard(ctx, cards[i], -cw / 2, -ch / 2, cw, ch);
    ctx.restore();
  }
  return c.toDataURL("image/png").split(",")[1];
}

/** 256x256 icon (Thunderstore's required size) from the first card. */
export async function renderIcon(mod: CreatorMod, art: Record<string, string | null>): Promise<string> {
  const S = 256;
  const c = document.createElement("canvas");
  c.width = S;
  c.height = S;
  const ctx = c.getContext("2d");
  if (!ctx) throw new Error("no canvas");
  feltBackground(ctx, S, S, mod.badge_colour);
  const [card] = cardsOf(mod, art, 1);
  if (card) {
    // 2x art is 142x190; 1.15x keeps pixels crisp enough and fits the square
    const h = 218;
    const w = Math.round((h * 71) / 95);
    await drawCard(ctx, card, (S - w) / 2, (S - h) / 2 - 4, w, h);
  }
  return c.toDataURL("image/png").split(",")[1];
}

// ---------------------------------------------------------------------------
// Remix: after copying a creation, jump to it in the Create tab
// ---------------------------------------------------------------------------

export const OPEN_CREATOR_EVENT = "bmm:open-creator";
let pendingCreator: string | null = null;

/** Ask the app to show the Create tab with this project open. */
export function requestOpenCreator(id: string) {
  pendingCreator = id;
  window.dispatchEvent(new CustomEvent(OPEN_CREATOR_EVENT, { detail: id }));
}

export function takePendingCreator(): string | null {
  const id = pendingCreator;
  pendingCreator = null;
  return id;
}
