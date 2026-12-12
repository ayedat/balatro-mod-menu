import { api, errText, primeSettingsCache } from "./api";
import { i18n, t } from "./i18n/index.svelte";
import type {
  BrowseFilterOptions,
  Crash,
  InstallReport,
  InstalledMod,
  ModEntry,
  ModIndex,
  PackReport,
  Profile,
  Settings,
  Status,
} from "./types";

export type ToastTone = "info" | "ok" | "warn" | "err";

export interface Toast {
  id: number;
  message: string;
  /** Backwards-compatible alias for `message` */
  text: string;
  tone: ToastTone;
  /** Backwards-compatible alias ("err" for err, "ok" otherwise) */
  kind: "ok" | "err";
  detail?: string;
  duration: number;
  dismissible: boolean;
}

export interface ToastOptions {
  tone?: ToastTone;
  detail?: string;
  duration?: number;
  dismissible?: boolean;
}

export interface BatchProgress {
  label: string;
  /** 1-based index of the item currently running. */
  current: number;
  total: number;
  currentItem?: string;
}

/** Share of a batch that should fill a progress bar (0–1). */
export function batchFraction(batch: BatchProgress): number {
  if (batch.total <= 0) return 0;
  return Math.min(1, Math.max(0, batch.current / batch.total));
}

type SortKey = "updated" | "name" | "downloads";

const WEEK_SECS = 7 * 86400;
const TIME_UNITS: readonly [number, Intl.RelativeTimeFormatUnit][] = [
  [31536000, "year"],
  [2592000, "month"],
  [604800, "week"],
  [86400, "day"],
  [3600, "hour"],
  [60, "minute"],
];

const titleCollator = new Intl.Collator();
const EMPTY_MODS: ModEntry[] = [];
const EMPTY_FAVS = new Set<string>();
const MAX_TOASTS = 5;

const DEFAULT_DURATIONS: Record<ToastTone, number> = {
  ok: 3800,
  info: 4200,
  warn: 6000,
  err: 7500,
};

export const norm = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** "Cryptid | Talisman (>=2)" -> ["Cryptid", "Talisman"] */
export const depAlternatives = (dep: string) =>
  dep.split("|").map((d) => d.split(/[(<>=]/)[0].trim()).filter(Boolean);

export function timeAgo(unix?: number): string {
  if (!unix) return "";
  const s = Date.now() / 1000 - unix;
  if (s < 60) return t("time.justNow");
  for (const [n, u] of TIME_UNITS) {
    if (s >= n) {
      try {
        return new Intl.RelativeTimeFormat(i18n.locale, { numeric: "always", style: "narrow" }).format(-Math.floor(s / n), u);
      } catch {
        return `${Math.floor(s / n)} ${u}`;
      }
    }
  }
  return t("time.justNow");
}

export function compact(n?: number): string {
  if (n == null) return "";
  return i18n.number(n, { notation: "compact" });
}

/**
 * Clean up raw Rust/Tauri error strings into a concise human-readable message
 * and an optional technical detail string.
 */
export function formatError(e: unknown): { message: string; detail?: string } {
  const raw = errText(e).trim();
  if (!raw) return { message: t("common.somethingWrong") };

  const stripPrefixes = (s: string) =>
    s
      .replace(/^["']|["']$/g, "")
      .replace(/^(?:Error|TauriError|InvokeError|anyhow::Error|io error|IO error):\s*/i, "")
      .replace(/^failed to invoke\s+`?[\w-]+`?:\s*/i, "")
      .replace(/^error sending request for url\s*\([^)]*\):\s*/i, `${t("err.network")} `)
      .trim();

  const parts = raw
    .split(/\r?\n+\s*(?:Caused by:\s*)?|\s+Caused by:\s*/i)
    .map((p) => stripPrefixes(p))
    .filter(Boolean);

  let message = parts[0] ?? stripPrefixes(raw);
  let detail = parts.length > 1 ? parts.slice(1).join(" — ") : undefined;

  if (/\(os error 2\)/i.test(message)) {
    detail = detail ?? message;
    message = message.replace(/\s*\(os error 2\)/i, "") + ` (${t("err.notFound")})`;
  } else if (/\(os error 5\)/i.test(message)) {
    detail = detail ?? message;
    message = message.replace(/\s*\(os error 5\)/i, "") + ` (${t("err.denied")})`;
  } else if (/\(os error 32\)/i.test(message)) {
    detail = detail ?? message;
    message = message.replace(/\s*\(os error 32\)/i, "") + ` (${t("err.inUse")})`;
  }

  if (message.length > 160) {
    detail = detail ? `${message}\n${detail}` : message;
    message = message.slice(0, 157).trimEnd() + "…";
  }

  if (detail && detail.length > 260) {
    detail = detail.slice(0, 257).trimEnd() + "…";
  }

  return detail && detail !== message ? { message, detail } : { message };
}

interface IndexedMod {
  mod: ModEntry;
  id: string;
  source: ModEntry["source"];
  categories: string[];
  updatedAt: number;
  downloads: number;
  searchText: string;
}

interface SortedBucket {
  indexed: IndexedMod[];
  mods: ModEntry[];
}

interface ModIdMaps {
  byModId: Map<string, ModEntry>;
  byNormTitle: Map<string, ModEntry>;
}

export interface IndexCache {
  mods: ModEntry[];
  byId: Map<string, ModEntry>;
  modIdMaps: ModIdMaps | null;
  browseMods: ModEntry[];
  categoryCounts: Map<string, number>;
  topCategories: string[];
  indexed: IndexedMod[];
  sorted: Partial<Record<SortKey, SortedBucket>>;
}

export function buildIndexCache(index: ModIndex | null): IndexCache {
  const byId = new Map<string, ModEntry>();
  const browseMods: ModEntry[] = [];
  const categoryCounts = new Map<string, number>();
  const indexed: IndexedMod[] = [];

  const mods = index?.mods ?? EMPTY_MODS;
  for (let i = 0; i < mods.length; i++) {
    const m = mods[i];
    byId.set(m.id, m);

    if (m.source !== "builtin" && m.source !== "url") {
      browseMods.push(m);
      const cats = m.categories;
      for (let j = 0; j < cats.length; j++) {
        const c = cats[j];
        categoryCounts.set(c, (categoryCounts.get(c) ?? 0) + 1);
      }
      indexed.push({
        mod: m,
        id: m.id,
        source: m.source,
        categories: cats,
        updatedAt: m.updated_at ?? 0,
        downloads: m.downloads ?? 0,
        searchText: `${m.title}\0${m.author}\0${m.summary}`.toLowerCase(),
      });
    }
  }

  const topCategories = [...categoryCounts.entries()]
    .sort((a, b) => b[1] - a[1])
    .slice(0, 10)
    .map(([c]) => c);

  return {
    mods,
    byId,
    modIdMaps: null,
    browseMods,
    categoryCounts,
    topCategories,
    indexed,
    sorted: {},
  };
}

function sourceRank(source: ModEntry["source"]): number {
  if (source === "bmi") return 0;
  if (source === "github") return 1;
  if (source === "thunderstore") return 2;
  return 3;
}

function considerMod(map: Map<string, ModEntry>, key: string, mod: ModEntry) {
  if (!key) return;
  const prev = map.get(key);
  // Lower rank wins. Equal rank keeps the earlier index entry (same as a linear scan).
  if (!prev || sourceRank(mod.source) < sourceRank(prev.source)) map.set(key, mod);
}

function getModIdMaps(cache: IndexCache): ModIdMaps {
  if (cache.modIdMaps) return cache.modIdMaps;
  const byModId = new Map<string, ModEntry>();
  const byNormTitle = new Map<string, ModEntry>();
  const mods = cache.mods;
  for (let i = 0; i < mods.length; i++) {
    const m = mods[i];
    if (m.mod_ids) {
      for (let j = 0; j < m.mod_ids.length; j++) {
        considerMod(byModId, norm(m.mod_ids[j]), m);
      }
    }
    considerMod(byNormTitle, norm(m.title), m);
    if (m.folder_name) considerMod(byNormTitle, norm(m.folder_name), m);
  }
  return (cache.modIdMaps = { byModId, byNormTitle });
}

function getSortedBucket(cache: IndexCache, key: SortKey): SortedBucket {
  const existing = cache.sorted[key];
  if (existing) return existing;

  const indexed = cache.indexed.slice();
  if (key === "updated") {
    indexed.sort((a, b) => b.updatedAt - a.updatedAt);
  } else if (key === "downloads") {
    indexed.sort((a, b) => b.downloads - a.downloads);
  } else {
    indexed.sort((a, b) => titleCollator.compare(a.mod.title, b.mod.title));
  }

  const mods = new Array<ModEntry>(indexed.length);
  for (let i = 0; i < indexed.length; i++) mods[i] = indexed[i].mod;

  const bucket: SortedBucket = { indexed, mods };
  cache.sorted[key] = bucket;
  return bucket;
}

export function filterIndexedMods(
  cache: IndexCache,
  favorites: Set<string>,
  opts: BrowseFilterOptions = {},
): ModEntry[] {
  const view = opts.view ?? "all";
  const source = opts.source ?? "all";
  const category = opts.category ?? "all";
  const q = opts.query ? opts.query.trim().toLowerCase() : "";
  const effectiveSort: SortKey = view === "popular" ? "downloads" : (opts.sort ?? "updated");

  const bucket = getSortedBucket(cache, effectiveSort);

  if (view === "all" && source === "all" && category === "all" && !q) {
    return bucket.mods;
  }

  const list = bucket.indexed;
  const len = list.length;
  const out: ModEntry[] = [];
  const checkFav = view === "favorites";
  const checkFresh = view === "fresh";
  const checkPop = view === "popular";
  const checkSource = source !== "all";
  const checkCat = category !== "all";
  const checkQ = q.length > 0;
  const cutoff = checkFresh ? (opts.nowSec ?? Date.now() / 1000) - WEEK_SECS : 0;

  for (let i = 0; i < len; i++) {
    const item = list[i];
    if (checkSource && item.source !== source) continue;
    if (checkPop && item.downloads <= 0) continue;
    if (checkFresh && item.updatedAt <= cutoff) continue;
    if (checkFav && !favorites.has(item.id)) continue;
    if (checkCat && !item.categories.includes(category)) continue;
    if (checkQ && !item.searchText.includes(q)) continue;
    out.push(item.mod);
  }
  return out;
}

function scheduleIdle(fn: () => void, timeoutMs = 1500) {
  if (typeof window === "undefined") return;
  const ric = (
    window as Window & { requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number }
  ).requestIdleCallback;
  if (ric) {
    ric(fn, { timeout: timeoutMs });
  } else {
    setTimeout(fn, Math.min(timeoutMs, 250));
  }
}

function readStorage(key: string): string | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
  } catch {
    return null;
  }
}

function writeStorage(key: string, value: string | null) {
  try {
    if (typeof localStorage === "undefined") return;
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    /* ignore storage failures */
  }
}

class App {
  // Large or immutable backend snapshots use $state.raw to avoid deep Svelte 5 Proxy wrapping.
  index = $state.raw<ModIndex | null>(null);
  indexError = $state<string | null>(null);
  loadingIndex = $state(false);
  installed = $state.raw<InstalledMod[]>([]);
  status = $state.raw<Status | null>(null);
  /** mod ids / folders with something running (kept deeply reactive for per-key button updates) */
  busy = $state<Record<string, boolean>>({});
  /** optional human-readable stage label for each busy key */
  busyLabel = $state<Record<string, string>>({});
  /** multi-step batch progress (e.g. Update All) */
  batch = $state<BatchProgress | null>(null);
  toasts = $state.raw<Toast[]>([]);
  lovelyLatest = $state<string | null>(null);
  settings = $state.raw<Settings | null>(null);
  profiles = $state.raw<Profile[]>([]);
  activeProfile = $state<string | null>(null);
  crash = $state.raw<Crash | null>(null);
  favorites = $derived(new Set(this.settings?.favorites ?? []));
  lovelyBusy = $state(false);
  updatingAll = $state(false);
  launchDone = $state(!!readStorage("lovelyLaunchDone"));

  private statusReq = 0;
  private installedReq = 0;
  private profilesReq = 0;
  private indexReq = 0;
  private indexInFlight: Promise<void> | null = null;
  private settingsQueue: Promise<unknown> = Promise.resolve();

  #initPromise: Promise<void> | null = null;
  #toastTimers = new Map<number, ReturnType<typeof setTimeout>>();
  #toastSeq = 0;

  #lastFilter: {
    cache: IndexCache;
    favs: Set<string> | null;
    view: string;
    source: string;
    category: string;
    q: string;
    sort: SortKey;
    freshBucket: number;
    result: ModEntry[];
  } | null = null;

  /** what the lovely button should say */
  lovely = $derived.by((): "nogame" | "missing" | "update" | "ok" => {
    const s = this.status;
    if (!s?.game_found) return "nogame";
    const l = s.lovely;
    if (!l?.installed) return "missing";
    if (l.version && this.lovelyLatest && l.version !== this.lovelyLatest) return "update";
    return "ok";
  });

  #indexCache = $derived.by(() => buildIndexCache(this.index));

  byId = $derived(this.#indexCache.byId);
  browseMods = $derived(this.#indexCache.browseMods);
  categoryCounts = $derived(this.#indexCache.categoryCounts);
  topCategories = $derived(this.#indexCache.topCategories);

  #installedIndex = $derived.by(() => {
    const byId = new Map<string, InstalledMod>();
    const byFolder = new Map<string, InstalledMod>();
    const enabledNormNames = new Set<string>();
    let enabledCount = 0;

    const list = this.installed;
    for (let i = 0; i < list.length; i++) {
      const item = list[i];
      byFolder.set(item.folder, item);
      if (item.marker) byId.set(item.marker.id, item);
      if (item.enabled) {
        enabledCount++;
        enabledNormNames.add(norm(item.folder));
        if (item.marker?.title) enabledNormNames.add(norm(item.marker.title));
      }
    }
    return { byId, byFolder, enabledCount, enabledNormNames };
  });

  installedById = $derived(this.#installedIndex.byId);
  installedByFolder = $derived(this.#installedIndex.byFolder);
  enabledCount = $derived(this.#installedIndex.enabledCount);
  enabledNormNames = $derived(this.#installedIndex.enabledNormNames);

  updates = $derived.by(() => {
    const out: InstalledMod[] = [];
    const byId = this.byId;
    const list = this.installed;
    for (let i = 0; i < list.length; i++) {
      const item = list[i];
      const marker = item.marker;
      if (!marker) continue;
      const m = byId.get(marker.id);
      if (m && m.version !== marker.version) out.push(item);
    }
    return out;
  });

  /** Single concise description of the highest-priority active task, if any. */
  activeTask = $derived.by((): string | null => {
    if (this.batch) {
      const { label, current, total, currentItem } = this.batch;
      const count = total > 0 ? ` (${Math.min(current, total)}/${total})` : "";
      return currentItem ? `${label}${count}: ${currentItem}` : `${label}${count}`;
    }
    if (this.lovelyBusy) return this.lovely === "update" ? t("task.updatingLovely") : t("task.installingLovely");
    const labels = Object.values(this.busyLabel);
    if (labels.length) return labels[0];
    if (this.loadingIndex) return t("task.refreshing");
    return null;
  });

  /** Sub-millisecond pre-indexed, pre-sorted browse filter (memoized). */
  filterMods(opts: BrowseFilterOptions = {}): ModEntry[] {
    const cache = this.#indexCache;
    const view = opts.view ?? "all";
    const source = opts.source ?? "all";
    const category = opts.category ?? "all";
    const q = opts.query ? opts.query.trim().toLowerCase() : "";
    const sort: SortKey = view === "popular" ? "downloads" : (opts.sort ?? "updated");
    const favs = view === "favorites" ? this.favorites : null;
    const freshBucket =
      view === "fresh" ? Math.floor((opts.nowSec ?? Date.now() / 1000) / 60) : 0;

    const prev = this.#lastFilter;
    if (
      prev &&
      prev.cache === cache &&
      prev.favs === favs &&
      prev.view === view &&
      prev.source === source &&
      prev.category === category &&
      prev.q === q &&
      prev.sort === sort &&
      prev.freshBucket === freshBucket
    ) {
      return prev.result;
    }

    const result = filterIndexedMods(cache, favs ?? EMPTY_FAVS, opts);
    this.#lastFilter = { cache, favs, view, source, category, q, sort, freshBucket, result };
    return result;
  }

  toast(text: string, toneOrOptions: ToastTone | ToastOptions = "ok", detail?: string): number {
    const opts: ToastOptions =
      typeof toneOrOptions === "string" ? { tone: toneOrOptions, detail } : toneOrOptions;
    const tone: ToastTone = opts.tone ?? "ok";
    const dismissible = opts.dismissible ?? true;
    const duration = opts.duration ?? DEFAULT_DURATIONS[tone];

    let message = text;
    let resolvedDetail = opts.detail;
    if (tone === "err" && !resolvedDetail) {
      const formatted = formatError(text);
      message = formatted.message;
      resolvedDetail = formatted.detail;
    }

    const id = ++this.#toastSeq;
    const entry: Toast = {
      id,
      message,
      text: message,
      tone,
      kind: tone === "err" ? "err" : "ok",
      detail: resolvedDetail,
      duration,
      dismissible,
    };

    let next = this.toasts;
    while (next.length >= MAX_TOASTS) {
      const dropIdx = next.findIndex((t) => t.tone !== "err");
      const victim = next[dropIdx === -1 ? 0 : dropIdx];
      if (!victim) break;
      this.#clearToastTimer(victim.id);
      next = next.filter((t) => t.id !== victim.id);
    }
    this.toasts = [...next, entry];
    if (duration > 0) this.#scheduleToastDismiss(id, duration);
    return id;
  }

  toastError(e: unknown, prefix?: string): number {
    const { message, detail } = formatError(e);
    return this.toast(prefix ? `${prefix}: ${message}` : message, { tone: "err", detail });
  }

  dismissToast(id: number) {
    this.#clearToastTimer(id);
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  clearToasts() {
    for (const timer of this.#toastTimers.values()) clearTimeout(timer);
    this.#toastTimers.clear();
    this.toasts = [];
  }

  pauseToast(id: number) {
    this.#clearToastTimer(id);
  }

  resumeToast(id: number) {
    const t = this.toasts.find((item) => item.id === id);
    if (!t || t.duration <= 0 || this.#toastTimers.has(id)) return;
    this.#scheduleToastDismiss(id, Math.min(t.duration, 2500));
  }

  #clearToastTimer(id: number) {
    const timer = this.#toastTimers.get(id);
    if (timer) {
      clearTimeout(timer);
      this.#toastTimers.delete(id);
    }
  }

  #scheduleToastDismiss(id: number, ms: number) {
    this.#clearToastTimer(id);
    const timer = setTimeout(() => {
      this.#toastTimers.delete(id);
      this.toasts = this.toasts.filter((t) => t.id !== id);
    }, ms);
    this.#toastTimers.set(id, timer);
  }

  #setBusy(key: string, label: string) {
    this.busy[key] = true;
    this.busyLabel[key] = label;
  }

  #clearBusy(key: string) {
    delete this.busy[key];
    delete this.busyLabel[key];
  }

  dismissLaunchOption() {
    writeStorage("lovelyLaunchDone", "1");
    this.launchDone = true;
  }

  async refreshStatus() {
    const req = ++this.statusReq;
    try {
      const s = await api.status();
      if (req === this.statusReq) this.status = s;
    } catch (e) {
      if (req === this.statusReq) this.toastError(e);
    }
  }

  async refreshInstalled() {
    const req = ++this.installedReq;
    try {
      const list = await api.listInstalled();
      if (req === this.installedReq) this.installed = list;
    } catch (e) {
      if (req === this.installedReq) this.toastError(e);
    }
  }

  async loadIndex(force = false, opts?: { background?: boolean; toast?: boolean }) {
    if (!force && this.indexInFlight) {
      return this.indexInFlight;
    }
    const req = ++this.indexReq;
    const background = !!opts?.background;
    const hadIndex = this.index !== null;
    this.loadingIndex = true;
    if (!background) this.indexError = null;
    const task = (async () => {
      try {
        const idx = await api.loadIndex(force);
        if (req !== this.indexReq) return;
        this.index = idx;
        this.indexError = null;
      } catch (e) {
        if (req !== this.indexReq) return;
        const { message, detail } = formatError(e);
        // A background stale-while-revalidate refresh must not cover a good list with an error.
        // A foreground refresh still records the error so Browse can show its warning banner.
        const showBanner = !background || !this.index;
        if (showBanner) this.indexError = message;
        // Toast only when the caller asks, or by default when the banner is not the surface
        // the user is looking at (other tabs, Settings saving a new index URL).
        const wantToast = opts?.toast ?? (!background && (hadIndex || force));
        if (wantToast) {
          this.toast(message, {
            tone: "err",
            detail: this.index ? (detail ?? t("toast.lastList")) : detail,
          });
        }
      } finally {
        if (req === this.indexReq) {
          this.loadingIndex = false;
          this.indexInFlight = null;
        }
      }
    })();
    this.indexInFlight = task;
    return task;
  }

  /** Run work while the header task line shows `label`. */
  async track<T>(key: string, label: string, work: () => Promise<T>): Promise<T> {
    this.#setBusy(key, label);
    try {
      return await work();
    } finally {
      this.#clearBusy(key);
    }
  }

  async init() {
    if (this.#initPromise) return this.#initPromise;
    this.#initPromise = this.#runInit().finally(() => {
      this.#initPromise = null;
    });
    return this.#initPromise;
  }

  async #runInit() {
    let bootstrapped = false;
    let indexFresh = false;
    try {
      const data = await api.bootstrap();
      if (data && data.status) {
        bootstrapped = true;
        this.status = data.status;
        this.settings = data.settings;
        primeSettingsCache(data.settings);
        this.installed = data.installed;
        this.profiles = data.profiles.profiles;
        this.activeProfile = data.profiles.active ?? null;
        this.#applyCrash(data.crash);
        if (data.cached_index) {
          this.index = data.cached_index;
        }
        indexFresh = data.index_fresh;
      }
    } catch {
      // Fall back to parallel individual IPC commands on older backends.
    }

    let deferredAutoUpdate = false;
    if (!bootstrapped) {
      await Promise.all([
        this.refreshStatus(),
        this.refreshInstalled(),
        this.loadIndex(),
        this.refreshProfiles(),
        api
          .getSettings()
          .then((s) => (this.settings = s))
          .catch(() => {}),
      ]);
      scheduleIdle(() => void this.checkCrash(), 300);
    } else if (!indexFresh) {
      if (this.index) {
        deferredAutoUpdate = true;
        void this.loadIndex(false, { background: true }).then(() => this.#maybeAutoUpdate());
      } else {
        await this.loadIndex(false);
      }
    }

    scheduleIdle(() => {
      api
        .lovelyLatest()
        .then((v) => (this.lovelyLatest = v))
        .catch(() => {});
    }, 1000);

    if (!deferredAutoUpdate) {
      await this.#maybeAutoUpdate();
    }
  }

  async #maybeAutoUpdate() {
    if (this.settings?.auto_update_mods && this.updates.length) {
      this.toast(t("toast.autoUpdating", { count: this.updates.length }), "info");
      await this.updateAll();
    }
  }

  #applyCrash(c: Crash | null) {
    const seen = Number(readStorage("crashSeen") ?? 0);
    this.crash = c && c.time > seen ? c : null;
  }

  async checkCrash() {
    try {
      this.#applyCrash(await api.lastCrash());
    } catch {
      this.crash = null;
    }
  }

  dismissCrash() {
    if (this.crash) writeStorage("crashSeen", String(this.crash.time));
    this.crash = null;
  }

  private enqueueSettings<T>(fn: () => Promise<T>): Promise<T> {
    const next = this.settingsQueue.then(fn, fn);
    this.settingsQueue = next.catch(() => {});
    return next;
  }

  saveSettings(s: Settings): Promise<void> {
    const plain = $state.snapshot(s);
    const clean: Settings = { ...plain, favorites: [...plain.favorites] };
    return this.enqueueSettings(async () => {
      await api.saveSettings(clean);
      this.settings = clean;
    });
  }

  toggleFavorite(id: string): Promise<void> {
    return this.enqueueSettings(async () => {
      if (!this.settings) return;
      const cur = $state.snapshot(this.settings);
      const favs = new Set(cur.favorites);
      if (favs.has(id)) favs.delete(id);
      else favs.add(id);
      const updated: Settings = { ...cur, favorites: [...favs] };
      try {
        await api.saveSettings(updated);
        this.settings = updated;
      } catch (e) {
        this.toastError(e);
      }
    });
  }

  async refreshProfiles() {
    const req = ++this.profilesReq;
    try {
      const r = await api.profilesList();
      if (req === this.profilesReq) {
        this.profiles = r.profiles;
        this.activeProfile = r.active ?? null;
      }
    } catch {
      /* no profiles yet */
    }
  }

  async switchProfile(name: string): Promise<boolean> {
    if (this.busy["profile"]) return false;
    this.#setBusy("profile", t("task.switchingProfile", { name }));
    try {
      const off = await api.profileSwitch(name);
      this.toast(
        off.length ? t("toast.switchedOff", { name, count: off.length }) : t("toast.switched", { name }),
        { tone: "ok", detail: t("toast.savesBackedUp") },
      );
      return true;
    } catch (e) {
      this.toastError(e);
      return false;
    } finally {
      this.#clearBusy("profile");
      await Promise.all([this.refreshProfiles(), this.refreshInstalled()]);
    }
  }

  async createProfile(name: string): Promise<boolean> {
    if (this.busy["profile"]) return false;
    this.#setBusy("profile", t("task.creatingProfile", { name }));
    let mirrored = false;
    try {
      const created = await api.profileCreate(name);
      this.toast(t("toast.profileCreated", { name }), "ok");
      if (created && created.name) {
        const prevActive = this.activeProfile;
        const updated = this.profiles
          .filter((p) => p.name !== created.name)
          .map((p) => (prevActive && p.name === prevActive ? { ...p, enabled: [...created.enabled] } : p));
        this.profiles = [...updated, created];
        this.activeProfile = created.name;
        mirrored = true;
      }
      return true;
    } catch (e) {
      this.toastError(e);
      return false;
    } finally {
      this.#clearBusy("profile");
      if (!mirrored) await this.refreshProfiles();
    }
  }

  packReport(name: string, r: PackReport) {
    const parts = [t("toast.packInstalled", { name })];
    if (r.installed.length) parts.push(t("toast.packNew", { count: r.installed.length }));
    if (r.turned_off.length) parts.push(t("toast.packTurnedOff", { count: r.turned_off.length }));
    this.toast(parts.join(", "), "ok");
    const lost = [...r.not_found, ...r.missing];
    if (lost.length) {
      this.toast(t("toast.couldntFind", { names: i18n.list(lost) }), {
        tone: "warn",
        detail: t("toast.installManually", { count: lost.length }),
      });
    }
  }

  async installLovely() {
    if (this.lovelyBusy) return;
    const wasUpdate = this.lovely === "update";
    this.lovelyBusy = true;
    try {
      const s = await api.installLovely();
      if (this.status) this.status = { ...this.status, lovely: s };
      this.toast(
        s.version
          ? t(wasUpdate ? "toast.lovelyUpdatedV" : "toast.lovelyInstalledV", { version: s.version })
          : t(wasUpdate ? "toast.lovelyUpdated" : "toast.lovelyInstalled"),
        { tone: "ok", detail: t("toast.lovelyNextStart") },
      );
      if (s.launch_option) {
        writeStorage("lovelyLaunchDone", null);
        this.launchDone = false;
      }
    } catch (e) {
      this.toastError(e);
    } finally {
      this.lovelyBusy = false;
    }
  }

  async uninstallLovely() {
    if (this.lovelyBusy) return;
    this.lovelyBusy = true;
    try {
      const s = await api.uninstallLovely();
      if (this.status) this.status = { ...this.status, lovely: s };
      this.toast(t("toast.lovelyRemoved"), {
        tone: "info",
        detail: t("toast.lovelyRemovedDetail"),
      });
    } catch (e) {
      this.toastError(e);
    } finally {
      this.lovelyBusy = false;
    }
  }

  state(m: ModEntry): "none" | "installed" | "update" {
    const i = this.installedById.get(m.id);
    if (!i) return "none";
    return i.marker!.version !== m.version ? "update" : "installed";
  }

  async install(id: string, opts?: { quiet?: boolean; skipRefresh?: boolean }): Promise<boolean> {
    if (this.busy[id]) return false;
    const isUpdate = this.installedById.has(id);
    this.#setBusy(id, isUpdate ? t("common.updating") : t("common.installing"));
    try {
      this.report(await api.installMod(id), { quiet: opts?.quiet, updated: isUpdate });
      return true;
    } catch (e) {
      this.toastError(e);
      return false;
    } finally {
      this.#clearBusy(id);
      if (!opts?.skipRefresh) await this.refreshInstalled();
    }
  }

  report(r: InstallReport, opts?: { quiet?: boolean; updated?: boolean }) {
    const [main, ...extra] = r.installed;
    if (main && !opts?.quiet) {
      const updated = !!opts?.updated;
      if (extra.length) {
        this.toast(t(updated ? "toast.updatedWithDeps" : "toast.installedWithDeps", { name: main, count: extra.length }), {
          tone: "ok",
          detail: extra.join(", "),
        });
      } else {
        this.toast(t(updated ? "toast.updatedMod" : "toast.installedMod", { name: main }), "ok");
      }
    }
    if (r.replaced?.length) {
      this.toast(t("toast.turnedOff", { names: i18n.list(r.replaced) }), {
        tone: "info",
        detail: t("toast.turnedOffDetail"),
      });
    }
    for (const c of r.conflicts ?? []) {
      this.toast(t("toast.headsUp", { text: c }), {
        tone: "warn",
        detail: t("toast.headsUpDetail"),
      });
    }
    if (r.missing.length) {
      this.toast(t("toast.missingDeps", { count: r.missing.length, names: r.missing.join(", ") }), {
        tone: "warn",
        detail: t("toast.missingDepsDetail", { count: r.missing.length }),
      });
    }
  }

  async installFromUrl(url: string): Promise<boolean> {
    if (this.busy[url]) return false;
    this.#setBusy(url, t("task.installingLink"));
    try {
      this.report(await api.installFromUrl(url));
      return true;
    } catch (e) {
      this.toastError(e);
      return false;
    } finally {
      this.#clearBusy(url);
      await this.refreshInstalled();
    }
  }

  /** Index entry for a Steamodded dependency name (O(1), source-rank aware). */
  findByModId(id: string): ModEntry | undefined {
    const n = norm(id);
    if (n === "steamodded" || n === "smods") return this.byId.get("bmi:Steamodded@smods");
    if (n === "talisman" || n === "amulet" || n === "cdataman") return this.byId.get("builtin:talisman");
    const maps = getModIdMaps(this.#indexCache);
    return maps.byModId.get(n) ?? maps.byNormTitle.get(n);
  }

  async setEnabled(folder: string, enabled: boolean): Promise<boolean> {
    if (this.busy[folder]) return false;
    this.busy[folder] = true;
    const prev = this.installed;
    let changed = false;
    const next = prev.map((m) => {
      if (m.folder !== folder) return m;
      changed = true;
      return m.enabled === enabled ? m : { ...m, enabled };
    });
    if (changed) this.installed = next;
    try {
      await api.setEnabled(folder, enabled);
      if (!changed) await this.refreshInstalled();
      return true;
    } catch (e) {
      this.toastError(e);
      if (changed) this.installed = prev;
      await this.refreshInstalled();
      return false;
    } finally {
      delete this.busy[folder];
    }
  }

  async uninstall(folder: string): Promise<boolean> {
    if (this.busy[folder]) return false;
    this.#setBusy(folder, t("task.removing"));
    try {
      await api.uninstall(folder);
      this.installed = this.installed.filter((m) => m.folder !== folder);
      this.toast(t("toast.removed", { name: folder }), "info");
      return true;
    } catch (e) {
      this.toastError(e);
      await this.refreshInstalled();
      return false;
    } finally {
      this.#clearBusy(folder);
    }
  }

  async updateAll() {
    if (this.updatingAll) return;
    const queue = this.updates.filter((item) => item.marker && !this.busy[item.marker.id]);
    if (!queue.length) return;
    const total = queue.length;
    let updated = 0;
    let failed = 0;
    const first = queue[0];
    this.updatingAll = true;
    this.batch = {
      label: t("task.updatingMods"),
      current: 1,
      total,
      currentItem: first.marker?.title ?? first.folder,
    };
    try {
      for (let idx = 0; idx < queue.length; idx++) {
        const item = queue[idx];
        const modId = item.marker?.id;
        if (!modId) continue;
        const title = item.marker?.title ?? item.folder;
        this.batch = {
          label: t("task.updatingMods"),
          current: idx + 1,
          total,
          currentItem: title,
        };
        const cur = this.installedById.get(modId);
        const entry = this.byId.get(modId);
        if (!cur?.marker || !entry || cur.marker.version === entry.version) continue;
        if (this.busy[modId]) continue;
        const ok = await this.install(modId, { quiet: true, skipRefresh: true });
        if (ok) updated += 1;
        else failed += 1;
      }
      await this.refreshInstalled();
    } finally {
      this.batch = null;
      this.updatingAll = false;
    }
    if (updated > 0 && failed === 0) {
      this.toast(t("toast.updatedMods", { count: updated }), "ok");
    } else if (updated > 0) {
      this.toast(t("toast.updatedSome", { updated, total }), {
        tone: "warn",
        detail: t("toast.updatedSomeDetail", { failed }),
      });
    } else if (failed > 0) {
      this.toast(t("toast.couldntUpdate", { count: failed }), "err");
    }
  }
}

export const app = new App();
