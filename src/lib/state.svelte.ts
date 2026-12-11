import { api, errText } from "./api";
import type { Crash, InstallReport, InstalledMod, ModEntry, ModIndex, PackReport, Profile, Settings, Status } from "./types";

type Toast = { id: number; text: string; kind: "ok" | "err" };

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

  async loadIndex(force = false) {
    this.loadingIndex = true;
    this.indexError = null;
    try {
      this.index = await api.loadIndex(force);
    } catch (e) {
      this.indexError = errText(e);
    } finally {
      this.loadingIndex = false;
    }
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
    this.checkCrash();
    if (this.settings?.auto_update_mods && this.updates.length) {
      this.toast(`updating ${this.updates.length} mod${this.updates.length === 1 ? "" : "s"}...`);
      await this.updateAll();
    }
  }

  async checkCrash() {
    try {
      const c = await api.lastCrash();
      // only bring up crashes they haven't seen yet
      const seen = Number(localStorage.getItem("crashSeen") ?? 0);
      this.crash = c && c.time > seen ? c : null;
    } catch {
      this.crash = null;
    }
  }

  dismissCrash() {
    if (this.crash) localStorage.setItem("crashSeen", String(this.crash.time));
    this.crash = null;
  }

  async saveSettings(s: Settings) {
    await api.saveSettings(s);
    this.settings = s;
  }

  async toggleFavorite(id: string) {
    if (!this.settings) return;
    const favs = new Set(this.settings.favorites);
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
      await api.profileCreate(name);
      this.toast(`made profile ${name} from your current mods and saves`);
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
      if (this.status) this.status.lovely = s;
      this.toast(`lovely ${wasUpdate ? "updated" : "installed"}${s.version ? ` (${s.version})` : ""}. mods will load next time you start the game.`);
      if (s.launch_option) localStorage.removeItem("lovelyLaunchDone");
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

  async install(id: string) {
    if (this.busy[id]) return;
    this.busy[id] = true;
    try {
      this.report(await api.installMod(id));
    } catch (e) {
      this.toast(errText(e), "err");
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

  /** Index entry for a Steamodded dependency name, like the backend does it. */
  findByModId(id: string): ModEntry | undefined {
    const n = norm(id);
    if (n === "steamodded" || n === "smods") return this.byId.get("bmi:Steamodded@smods");
    if (n === "talisman") return this.byId.get("builtin:talisman");
    const mods = this.index?.mods ?? [];
    return mods.find((m) => m.mod_ids?.some((i) => norm(i) === n)) ?? mods.find((m) => norm(m.title) === n);
  }

  async setEnabled(folder: string, enabled: boolean) {
    try {
      await api.setEnabled(folder, enabled);
    } catch (e) {
      this.toast(errText(e), "err");
    }
    await this.refreshInstalled();
  }

  async uninstall(folder: string) {
    this.busy[folder] = true;
    try {
      await api.uninstall(folder);
      this.toast(`removed ${folder}`);
    } catch (e) {
      this.toast(errText(e), "err");
    } finally {
      delete this.busy[folder];
      await this.refreshInstalled();
    }
  }

  async updateAll() {
    for (const i of this.updates) await this.install(i.marker!.id);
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
