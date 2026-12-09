import { api, errText } from "./api";
import type { InstalledMod, ModEntry, ModIndex, Status } from "./types";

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
    await Promise.all([this.refreshStatus(), this.refreshInstalled(), this.loadIndex()]);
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
      const done = await api.installMod(id);
      const main = done[done.length - 1];
      const extra = done.slice(0, -1);
      this.toast(extra.length ? `installed ${main} (+ ${extra.join(", ")})` : `installed ${main}`);
    } catch (e) {
      this.toast(errText(e), "err");
    } finally {
      delete this.busy[id];
      await this.refreshInstalled();
    }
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
