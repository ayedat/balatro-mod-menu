import { api, errText, primeSettingsCache } from "./api";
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

type Toast = { id: number; text: string; kind: "ok" | "err" };
type SortKey = "updated" | "name" | "downloads";

const WEEK_SECS = 7 * 86400;
const TIME_UNITS: readonly [number, string][] = [
  [31536000, "y"],
  [2592000, "mo"],
  [604800, "w"],
  [86400, "d"],
  [3600, "h"],
  [60, "m"],
];
const compactFormatter = new Intl.NumberFormat("en", { notation: "compact" });
const titleCollator = new Intl.Collator();
const EMPTY_MODS: ModEntry[] = [];
const EMPTY_FAVS = new Set<string>();

export const norm = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** "Cryptid | Talisman (>=2)" -> ["Cryptid", "Talisman"] */
export const depAlternatives = (dep: string) =>
  dep.split("|").map((d) => d.split(/[(<>=]/)[0].trim()).filter(Boolean);

export function timeAgo(unix?: number): string {
  if (!unix) return "";
  const s = Date.now() / 1000 - unix;
  for (let i = 0; i < TIME_UNITS.length; i++) {
    const [n, u] = TIME_UNITS[i];
    if (s >= n) return `${Math.floor(s / n)}${u} ago`;
  }
  return "just now";
}

export function compact(n?: number): string {
  if (n == null) return "";
  return compactFormatter.format(n);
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

function getModIdMaps(cache: IndexCache): ModIdMaps {
  if (cache.modIdMaps) return cache.modIdMaps;
  const byModId = new Map<string, ModEntry>();
  const byNormTitle = new Map<string, ModEntry>();
  const mods = cache.mods;
  for (let i = 0; i < mods.length; i++) {
    const m = mods[i];
    if (m.mod_ids) {
      for (let j = 0; j < m.mod_ids.length; j++) {
        const nid = norm(m.mod_ids[j]);
        if (nid && !byModId.has(nid)) byModId.set(nid, m);
      }
    }
    const nt = norm(m.title);
    if (nt && !byNormTitle.has(nt)) byNormTitle.set(nt, m);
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

  // Zero-allocation fast path when no filters are active.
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

class App {
  // Large or immutable backend snapshots use $state.raw to avoid deep Svelte 5 Proxy wrapping.
  index = $state.raw<ModIndex | null>(null);
  indexError = $state<string | null>(null);
  loadingIndex = $state(false);
  installed = $state.raw<InstalledMod[]>([]);
  status = $state.raw<Status | null>(null);
  /** mod ids / folders with something running (kept deeply reactive for per-key button updates) */
  busy = $state<Record<string, boolean>>({});
  toasts = $state.raw<Toast[]>([]);
  lovelyLatest = $state<string | null>(null);
  settings = $state.raw<Settings | null>(null);
  profiles = $state.raw<Profile[]>([]);
  activeProfile = $state<string | null>(null);
  crash = $state.raw<Crash | null>(null);
  favorites = $derived(new Set(this.settings?.favorites ?? []));
  lovelyBusy = $state(false);

  #initPromise: Promise<void> | null = null;
  #indexReqId = 0;

  // Last filterMods() memoization slot (avoids recomputation on unrelated re-renders).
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

  toast(text: string, kind: Toast["kind"] = "ok") {
    const id = Date.now() + Math.random();
    this.toasts = [...this.toasts, { id, text, kind }];
    setTimeout(() => (this.toasts = this.toasts.filter((t) => t.id !== id)), kind === "err" ? 7000 : 3500);
  }

  async refreshStatus() {
    try {
      this.status = await api.status();
    } catch (e) {
      this.toast(errText(e), "err");
    }
  }

  async refreshInstalled() {
    try {
      this.installed = await api.listInstalled();
    } catch (e) {
      this.toast(errText(e), "err");
    }
  }

  async loadIndex(force = false, opts?: { background?: boolean }) {
    const reqId = ++this.#indexReqId;
    this.loadingIndex = true;
    if (!opts?.background) this.indexError = null;
    try {
      const idx = await api.loadIndex(force);
      if (reqId !== this.#indexReqId) return;
      this.index = idx;
      this.indexError = null;
    } catch (e) {
      if (reqId !== this.#indexReqId) return;
      if (!this.index) this.indexError = errText(e);
    } finally {
      if (reqId === this.#indexReqId) this.loadingIndex = false;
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
        // Stale-while-revalidate: UI is already painted with cached_index; refresh in background.
        deferredAutoUpdate = true;
        void this.loadIndex(false, { background: true }).then(() => this.#maybeAutoUpdate());
      } else {
        await this.loadIndex(false);
      }
    }

    // Defer network-bound lovely update check until after first paint / idle.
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
      this.toast(`updating ${this.updates.length} mod${this.updates.length === 1 ? "" : "s"}...`);
      await this.updateAll();
    }
  }

  #applyCrash(c: Crash | null) {
    // only bring up crashes they haven't seen yet
    const seen = typeof localStorage !== "undefined" ? Number(localStorage.getItem("crashSeen") ?? 0) : 0;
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
    if (this.crash && typeof localStorage !== "undefined") {
      localStorage.setItem("crashSeen", String(this.crash.time));
    }
    this.crash = null;
  }

  async saveSettings(s: Settings) {
    const clean: Settings = { ...s, favorites: [...s.favorites] };
    await api.saveSettings(clean);
    this.settings = clean;
  }

  async toggleFavorite(id: string) {
    if (!this.settings) return;
    const favs = new Set(this.favorites);
    if (favs.has(id)) favs.delete(id);
    else favs.add(id);
    try {
      await this.saveSettings({ ...this.settings, favorites: [...favs] });
    } catch (e) {
      this.toast(errText(e), "err");
    }
  }

  async refreshProfiles() {
    try {
      const r = await api.profilesList();
      this.profiles = r.profiles;
      this.activeProfile = r.active ?? null;
    } catch {
      /* no profiles yet */
    }
  }

  async switchProfile(name: string) {
    this.busy["profile"] = true;
    try {
      const off = await api.profileSwitch(name);
      this.toast(`switched to ${name}${off.length ? ` (turned off ${off.length} mod${off.length === 1 ? "" : "s"})` : ""}. your saves were backed up first.`);
    } catch (e) {
      this.toast(errText(e), "err");
    } finally {
      delete this.busy["profile"];
      await Promise.all([this.refreshProfiles(), this.refreshInstalled()]);
    }
  }

  async createProfile(name: string) {
    try {
      const created = await api.profileCreate(name);
      this.toast(`made profile ${name} from your current mods and saves`);
      if (created && created.name) {
        const prevActive = this.activeProfile;
        // Backend `profile_create` saves the previously active profile's enabled list first,
        // so mirror that update in-memory alongside inserting the new profile.
        const updated = this.profiles
          .filter((p) => p.name !== created.name)
          .map((p) => (prevActive && p.name === prevActive ? { ...p, enabled: [...created.enabled] } : p));
        this.profiles = [...updated, created];
        this.activeProfile = created.name;
        return;
      }
    } catch (e) {
      this.toast(errText(e), "err");
    }
    await this.refreshProfiles();
  }

  packReport(name: string, r: PackReport) {
    const parts = [`installed ${name}`];
    if (r.installed.length) parts.push(`${r.installed.length} new`);
    if (r.turned_off.length) parts.push(`turned off ${r.turned_off.length} other mod${r.turned_off.length === 1 ? "" : "s"}`);
    this.toast(parts.join(", "));
    const lost = [...r.not_found, ...r.missing];
    if (lost.length) this.toast(`couldn't find ${lost.join(", ")}. you may need to get ${lost.length === 1 ? "it" : "them"} yourself.`, "err");
  }

  async installLovely() {
    if (this.lovelyBusy) return;
    const wasUpdate = this.lovely === "update";
    this.lovelyBusy = true;
    try {
      const s = await api.installLovely();
      if (this.status) this.status = { ...this.status, lovely: s };
      this.toast(`lovely ${wasUpdate ? "updated" : "installed"}${s.version ? ` (${s.version})` : ""}. mods will load next time you start the game.`);
      if (s.launch_option && typeof localStorage !== "undefined") localStorage.removeItem("lovelyLaunchDone");
    } catch (e) {
      this.toast(errText(e), "err");
    } finally {
      this.lovelyBusy = false;
    }
  }

  async uninstallLovely() {
    this.lovelyBusy = true;
    try {
      const s = await api.uninstallLovely();
      if (this.status) this.status = { ...this.status, lovely: s };
      this.toast("lovely removed. the game will start without mods.");
    } catch (e) {
      this.toast(errText(e), "err");
    } finally {
      this.lovelyBusy = false;
    }
  }

  state(m: ModEntry): "none" | "installed" | "update" {
    const i = this.installedById.get(m.id);
    if (!i) return "none";
    return i.marker!.version !== m.version ? "update" : "installed";
  }

  async install(id: string, opts?: { skipRefresh?: boolean }) {
    if (this.busy[id]) return;
    this.busy[id] = true;
    try {
      this.report(await api.installMod(id));
    } catch (e) {
      this.toast(errText(e), "err");
    } finally {
      delete this.busy[id];
      if (!opts?.skipRefresh) await this.refreshInstalled();
    }
  }

  report(r: InstallReport) {
    const [main, ...extra] = r.installed;
    if (main) this.toast(extra.length ? `installed ${main} + ${extra.length} dependenc${extra.length === 1 ? "y" : "ies"} (${extra.join(", ")})` : `installed ${main}`);
    if (r.replaced?.length) this.toast(`turned off ${r.replaced.join(", ")} so ${r.replaced.length === 1 ? "it doesn't" : "they don't"} clash with the newer copy.`);
    for (const c of r.conflicts ?? []) this.toast(`heads up: ${c}. you may want to turn one off.`, "err");
    if (r.missing.length) this.toast(`couldn't find ${r.missing.join(", ")} anywhere. you may need to install ${r.missing.length === 1 ? "it" : "them"} yourself.`, "err");
  }

  async installFromUrl(url: string): Promise<boolean> {
    this.busy[url] = true;
    try {
      this.report(await api.installFromUrl(url));
      return true;
    } catch (e) {
      this.toast(errText(e), "err");
      return false;
    } finally {
      delete this.busy[url];
      await this.refreshInstalled();
    }
  }

  /** Index entry for a Steamodded dependency name, like the backend does it (O(1) lookup). */
  findByModId(id: string): ModEntry | undefined {
    const n = norm(id);
    if (n === "steamodded" || n === "smods") return this.byId.get("bmi:Steamodded@smods");
    if (n === "talisman") return this.byId.get("builtin:talisman");
    const maps = getModIdMaps(this.#indexCache);
    return maps.byModId.get(n) ?? maps.byNormTitle.get(n);
  }

  async setEnabled(folder: string, enabled: boolean) {
    let changed = false;
    const next = this.installed.map((m) => {
      if (m.folder !== folder) return m;
      changed = true;
      return m.enabled === enabled ? m : { ...m, enabled };
    });
    if (changed) this.installed = next;
    try {
      await api.setEnabled(folder, enabled);
      if (!changed) await this.refreshInstalled();
    } catch (e) {
      this.toast(errText(e), "err");
      await this.refreshInstalled();
    }
  }

  async uninstall(folder: string) {
    this.busy[folder] = true;
    try {
      await api.uninstall(folder);
      this.installed = this.installed.filter((m) => m.folder !== folder);
      this.toast(`removed ${folder}`);
    } catch (e) {
      this.toast(errText(e), "err");
      await this.refreshInstalled();
    } finally {
      delete this.busy[folder];
    }
  }

  async updateAll() {
    const pending = [...this.updates];
    if (!pending.length) return;
    try {
      for (const i of pending) {
        if (i.marker) await this.install(i.marker.id, { skipRefresh: true });
      }
    } finally {
      await this.refreshInstalled();
    }
  }
}

export const app = new App();
