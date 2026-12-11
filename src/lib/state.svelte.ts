import { api, errText } from "./api";
import type { Crash, InstallReport, InstalledMod, ModEntry, ModIndex, PackReport, Profile, Settings, Status } from "./types";

type Toast = { id: number; text: string; kind: "ok" | "err" };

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

function sourceRank(source: ModEntry["source"]): number {
  if (source === "bmi") return 0;
  if (source === "github") return 1;
  if (source === "thunderstore") return 2;
  return 3;
}

class App {
  index = $state<ModIndex | null>(null);
  indexError = $state<string | null>(null);
  loadingIndex = $state(false);
  installed = $state<InstalledMod[]>([]);
  status = $state<Status | null>(null);
  /** mod ids / folders with something running */
  busy = $state<Record<string, boolean>>({});
  toasts = $state<Toast[]>([]);
  lovelyLatest = $state<string | null>(null);
  settings = $state<Settings | null>(null);
  profiles = $state<Profile[]>([]);
  activeProfile = $state<string | null>(null);
  crash = $state<Crash | null>(null);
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

  /** what the lovely button should say */
  lovely = $derived.by((): "nogame" | "missing" | "update" | "ok" => {
    const s = this.status;
    if (!s?.game_found) return "nogame";
    const l = s.lovely;
    if (!l?.installed) return "missing";
    if (l.version && this.lovelyLatest && l.version !== this.lovelyLatest) return "update";
    return "ok";
  });

  byId = $derived(new Map((this.index?.mods ?? []).map((m) => [m.id, m])));
  installedById = $derived(
    new Map(this.installed.filter((i) => i.marker).map((i) => [i.marker!.id, i])),
  );
  updates = $derived(
    this.installed.filter((i) => {
      const m = i.marker && this.byId.get(i.marker.id);
      return m && m.version !== i.marker!.version;
    }),
  );

  toast(text: string, kind: Toast["kind"] = "ok") {
    const id = Date.now() + Math.random();
    this.toasts.push({ id, text, kind });
    setTimeout(() => (this.toasts = this.toasts.filter((t) => t.id !== id)), kind === "err" ? 7000 : 3500);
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
      if (req === this.statusReq) this.toast(errText(e), "err");
    }
  }

  async refreshInstalled() {
    const req = ++this.installedReq;
    try {
      const list = await api.listInstalled();
      if (req === this.installedReq) this.installed = list;
    } catch (e) {
      if (req === this.installedReq) this.toast(errText(e), "err");
    }
  }

  async loadIndex(force = false) {
    if (!force && this.indexInFlight) {
      return this.indexInFlight;
    }
    const req = ++this.indexReq;
    this.loadingIndex = true;
    this.indexError = null;
    const task = (async () => {
      try {
        const idx = await api.loadIndex(force);
        if (req === this.indexReq) this.index = idx;
      } catch (e) {
        if (req === this.indexReq) this.indexError = errText(e);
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

  async init() {
    api.lovelyLatest().then((v) => (this.lovelyLatest = v)).catch(() => {});
    await Promise.all([
      this.refreshStatus(),
      this.refreshInstalled(),
      this.loadIndex(),
      this.refreshProfiles(),
      api.getSettings().then((s) => (this.settings = s)).catch(() => {}),
    ]);
    await this.checkCrash();
    if (this.settings?.auto_update_mods && this.updates.length) {
      this.toast(`updating ${this.updates.length} mod${this.updates.length === 1 ? "" : "s"}...`);
      await this.updateAll();
    }
  }

  async checkCrash() {
    try {
      const c = await api.lastCrash();
      // only bring up crashes they haven't seen yet
      const seen = Number(readStorage("crashSeen") ?? 0);
      this.crash = c && c.time > seen ? c : null;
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
    return this.enqueueSettings(async () => {
      await api.saveSettings(plain);
      this.settings = plain;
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
        this.toast(errText(e), "err");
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
    this.busy["profile"] = true;
    try {
      const off = await api.profileSwitch(name);
      this.toast(`switched to ${name}${off.length ? ` (turned off ${off.length} mod${off.length === 1 ? "" : "s"})` : ""}. your saves were backed up first.`);
      return true;
    } catch (e) {
      this.toast(errText(e), "err");
      return false;
    } finally {
      delete this.busy["profile"];
      await Promise.all([this.refreshProfiles(), this.refreshInstalled()]);
    }
  }

  async createProfile(name: string): Promise<boolean> {
    if (this.busy["profile"]) return false;
    this.busy["profile"] = true;
    try {
      await api.profileCreate(name);
      this.toast(`made profile ${name} from your current mods and saves`);
      return true;
    } catch (e) {
      this.toast(errText(e), "err");
      return false;
    } finally {
      delete this.busy["profile"];
      await this.refreshProfiles();
    }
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
      if (this.status) this.status.lovely = s;
      this.toast(`lovely ${wasUpdate ? "updated" : "installed"}${s.version ? ` (${s.version})` : ""}. mods will load next time you start the game.`);
      if (s.launch_option) {
        writeStorage("lovelyLaunchDone", null);
        this.launchDone = false;
      }
    } catch (e) {
      this.toast(errText(e), "err");
    } finally {
      this.lovelyBusy = false;
    }
  }

  async uninstallLovely() {
    if (this.lovelyBusy) return;
    this.lovelyBusy = true;
    try {
      const s = await api.uninstallLovely();
      if (this.status) this.status.lovely = s;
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

  async install(id: string): Promise<boolean> {
    if (this.busy[id]) return false;
    this.busy[id] = true;
    try {
      this.report(await api.installMod(id));
      return true;
    } catch (e) {
      this.toast(errText(e), "err");
      return false;
    } finally {
      delete this.busy[id];
      await this.refreshInstalled();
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
    if (this.busy[url]) return false;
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

  /** Index entry for a Steamodded dependency name, matching crates/mm-core/src/manifest.rs. */
  findByModId(id: string): ModEntry | undefined {
    const n = norm(id);
    if (n === "steamodded" || n === "smods") return this.byId.get("bmi:Steamodded@smods");
    if (n === "talisman" || n === "amulet" || n === "cdataman") return this.byId.get("builtin:talisman");
    const mods = this.index?.mods ?? [];
    const pickBest = (list: ModEntry[]) =>
      list.reduce<ModEntry | undefined>((best, m) => (!best || sourceRank(m.source) < sourceRank(best.source) ? m : best), undefined);
    const byModId = pickBest(mods.filter((m) => m.mod_ids?.some((i) => norm(i) === n)));
    if (byModId) return byModId;
    return pickBest(mods.filter((m) => norm(m.title) === n || (m.folder_name ? norm(m.folder_name) === n : false)));
  }

  async setEnabled(folder: string, enabled: boolean): Promise<boolean> {
    if (this.busy[folder]) return false;
    this.busy[folder] = true;
    try {
      await api.setEnabled(folder, enabled);
      return true;
    } catch (e) {
      this.toast(errText(e), "err");
      return false;
    } finally {
      delete this.busy[folder];
      await this.refreshInstalled();
    }
  }

  async uninstall(folder: string): Promise<boolean> {
    if (this.busy[folder]) return false;
    this.busy[folder] = true;
    try {
      await api.uninstall(folder);
      this.toast(`removed ${folder}`);
      return true;
    } catch (e) {
      this.toast(errText(e), "err");
      return false;
    } finally {
      delete this.busy[folder];
      await this.refreshInstalled();
    }
  }

  async updateAll() {
    if (this.updatingAll) return;
    this.updatingAll = true;
    try {
      const ids = this.updates.map((i) => i.marker!.id);
      for (const id of ids) {
        const cur = this.installedById.get(id);
        const entry = this.byId.get(id);
        if (!cur || !entry || cur.marker!.version === entry.version) continue;
        await this.install(id);
      }
    } finally {
      this.updatingAll = false;
    }
  }
}

export const app = new App();

export const norm = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** "Cryptid | Talisman (>=2)" -> ["Cryptid", "Talisman"] */
export const depAlternatives = (dep: string) =>
  dep.split("|").map((d) => d.split(/[(<>=]/)[0].trim()).filter(Boolean);

export function timeAgo(unix?: number): string {
  if (!unix) return "";
  const s = Date.now() / 1000 - unix;
  const units: [number, string][] = [[31536000, "y"], [2592000, "mo"], [604800, "w"], [86400, "d"], [3600, "h"], [60, "m"]];
  for (const [n, u] of units) if (s >= n) return `${Math.floor(s / n)}${u} ago`;
  return "just now";
}

export function compact(n?: number): string {
  if (n == null) return "";
  return Intl.NumberFormat("en", { notation: "compact" }).format(n);
}
