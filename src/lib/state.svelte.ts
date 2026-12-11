import { api, errText } from "./api";
import type { Crash, InstallReport, InstalledMod, ModEntry, ModIndex, PackReport, Profile, Settings, Status } from "./types";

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

const DEFAULT_DURATIONS: Record<ToastTone, number> = {
  ok: 3800,
  info: 4200,
  warn: 6000,
  err: 7500,
};

const MAX_TOASTS = 5;

/**
 * Clean up raw Rust/Tauri error strings into a concise human-readable message
 * and an optional technical detail string.
 */
export function formatError(e: unknown): { message: string; detail?: string } {
  const raw = errText(e).trim();
  if (!raw) return { message: "Something went wrong." };

  // Strip noisy wrapper prefixes emitted by Tauri/Rust/JS error serialization
  const stripPrefixes = (s: string) =>
    s
      .replace(/^["']|["']$/g, "")
      .replace(/^(?:Error|TauriError|InvokeError|anyhow::Error|io error|IO error):\s*/i, "")
      .replace(/^failed to invoke\s+`?[\w-]+`?:\s*/i, "")
      .replace(/^error sending request for url\s*\([^)]*\):\s*/i, "Network request failed: ")
      .trim();

  // Split "Caused by:" or multi-line error chains into headline + detail
  const parts = raw
    .split(/\r?\n+\s*(?:Caused by:\s*)?|\s+Caused by:\s*/i)
    .map((p) => stripPrefixes(p))
    .filter(Boolean);

  let message = parts[0] ?? stripPrefixes(raw);
  let detail = parts.length > 1 ? parts.slice(1).join(" — ") : undefined;

  // Translate common OS error codes to clearer language when present
  if (/\(os error 2\)/i.test(message)) {
    detail = detail ?? message;
    message = message.replace(/\s*\(os error 2\)/i, "") + " (file or folder not found)";
  } else if (/\(os error 5\)/i.test(message)) {
    detail = detail ?? message;
    message = message.replace(/\s*\(os error 5\)/i, "") + " (access denied — try closing Balatro first)";
  } else if (/\(os error 32\)/i.test(message)) {
    detail = detail ?? message;
    message = message.replace(/\s*\(os error 32\)/i, "") + " (file is in use — close Balatro and try again)";
  }

  // Avoid overly long toast headlines; move overflow into detail
  if (message.length > 160) {
    detail = detail ? `${message}\n${detail}` : message;
    message = message.slice(0, 157).trimEnd() + "…";
  }

  if (detail && detail.length > 260) {
    detail = detail.slice(0, 257).trimEnd() + "…";
  }

  return detail && detail !== message ? { message, detail } : { message };
}

class App {
  index = $state<ModIndex | null>(null);
  indexError = $state<string | null>(null);
  loadingIndex = $state(false);
  installed = $state<InstalledMod[]>([]);
  status = $state<Status | null>(null);
  /** mod ids / folders with something running */
  busy = $state<Record<string, boolean>>({});
  /** optional human-readable stage label for each busy key */
  busyLabel = $state<Record<string, string>>({});
  /** multi-step batch progress (e.g. Update All) */
  batch = $state<BatchProgress | null>(null);
  toasts = $state<Toast[]>([]);
  lovelyLatest = $state<string | null>(null);
  settings = $state<Settings | null>(null);
  profiles = $state<Profile[]>([]);
  activeProfile = $state<string | null>(null);
  crash = $state<Crash | null>(null);
  favorites = $derived(new Set(this.settings?.favorites ?? []));
  lovelyBusy = $state(false);

  #toastTimers = new Map<number, ReturnType<typeof setTimeout>>();
  #toastSeq = 0;
  #indexSeq = 0;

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

  updatingAll = $derived(this.batch !== null);

  /** Single concise description of the highest-priority active task, if any. */
  activeTask = $derived.by((): string | null => {
    if (this.batch) {
      const { label, current, total, currentItem } = this.batch;
      const count = total > 0 ? ` (${Math.min(current, total)}/${total})` : "";
      return currentItem ? `${label}${count}: ${currentItem}` : `${label}${count}`;
    }
    if (this.lovelyBusy) return this.lovely === "update" ? "Updating Lovely..." : "Installing Lovely...";
    const labels = Object.values(this.busyLabel);
    if (labels.length) return labels[0];
    if (this.loadingIndex) return "Refreshing mod list...";
    return null;
  });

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

    // Keep toast stack bounded so rapid actions never flood the viewport
    while (this.toasts.length >= MAX_TOASTS) {
      const dropIdx = this.toasts.findIndex((t) => t.tone !== "err");
      const victim = this.toasts[dropIdx === -1 ? 0 : dropIdx];
      if (victim) this.dismissToast(victim.id);
      else break;
    }

    this.toasts.push(entry);
    if (duration > 0) this.#scheduleToastDismiss(id, duration);
    return id;
  }

  toastError(e: unknown, prefix?: string): number {
    const { message, detail } = formatError(e);
    return this.toast(prefix ? `${prefix}: ${message}` : message, { tone: "err", detail });
  }

  dismissToast(id: number) {
    const timer = this.#toastTimers.get(id);
    if (timer) {
      clearTimeout(timer);
      this.#toastTimers.delete(id);
    }
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  clearToasts() {
    for (const timer of this.#toastTimers.values()) clearTimeout(timer);
    this.#toastTimers.clear();
    this.toasts = [];
  }

  pauseToast(id: number) {
    const timer = this.#toastTimers.get(id);
    if (timer) {
      clearTimeout(timer);
      this.#toastTimers.delete(id);
    }
  }

  resumeToast(id: number) {
    const t = this.toasts.find((item) => item.id === id);
    if (!t || t.duration <= 0 || this.#toastTimers.has(id)) return;
    this.#scheduleToastDismiss(id, Math.min(t.duration, 2500));
  }

  #scheduleToastDismiss(id: number, ms: number) {
    const existing = this.#toastTimers.get(id);
    if (existing) clearTimeout(existing);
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

  async refreshStatus() {
    try {
      this.status = await api.status();
    } catch (e) {
      this.toastError(e);
    }
  }

  async refreshInstalled() {
    try {
      this.installed = await api.listInstalled();
    } catch (e) {
      this.toastError(e);
    }
  }

  async loadIndex(force = false, opts?: { toast?: boolean }) {
    const seq = ++this.#indexSeq;
    const hadIndex = this.index !== null;
    this.loadingIndex = true;
    this.indexError = null;
    try {
      const next = await api.loadIndex(force);
      if (seq !== this.#indexSeq) return;
      this.index = next;
      this.indexError = null;
    } catch (e) {
      if (seq !== this.#indexSeq) return;
      const { message, detail } = formatError(e);
      this.indexError = message;
      // Browse shows this failure itself. Other tabs only have the toast.
      const toast = opts?.toast ?? (hadIndex || force);
      if (toast) {
        this.toast(message, {
          tone: "err",
          detail: hadIndex ? (detail ?? "Showing the last loaded mod list.") : detail,
        });
      }
    } finally {
      if (seq === this.#indexSeq) this.loadingIndex = false;
    }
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
      this.toast(
        `Updating ${this.updates.length} mod${this.updates.length === 1 ? "" : "s"}...`,
        "info",
      );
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
      this.toastError(e);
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
    this.#setBusy("profile", `Switching to ${name}...`);
    try {
      const off = await api.profileSwitch(name);
      this.toast(
        `Switched to ${name}${off.length ? ` (turned off ${off.length} mod${off.length === 1 ? "" : "s"})` : ""}.`,
        { tone: "ok", detail: "Your saves were backed up automatically first." },
      );
    } catch (e) {
      this.toastError(e);
    } finally {
      this.#clearBusy("profile");
      await Promise.all([this.refreshProfiles(), this.refreshInstalled()]);
    }
  }

  async createProfile(name: string) {
    try {
      await api.profileCreate(name);
      this.toast(`Created profile "${name}" from your current mods and saves.`, "ok");
    } catch (e) {
      this.toastError(e);
    }
    await this.refreshProfiles();
  }

  packReport(name: string, r: PackReport) {
    const parts = [`Installed ${name}`];
    if (r.installed.length) parts.push(`${r.installed.length} new`);
    if (r.turned_off.length) parts.push(`turned off ${r.turned_off.length} other mod${r.turned_off.length === 1 ? "" : "s"}`);
    this.toast(parts.join(", "), "ok");
    const lost = [...r.not_found, ...r.missing];
    if (lost.length) {
      this.toast(
        `Couldn't find ${lost.join(", ")}.`,
        {
          tone: "warn",
          detail: `You may need to install ${lost.length === 1 ? "it" : "them"} manually.`,
        },
      );
    }
  }

  async installLovely() {
    if (this.lovelyBusy) return;
    const wasUpdate = this.lovely === "update";
    this.lovelyBusy = true;
    try {
      const s = await api.installLovely();
      if (this.status) this.status.lovely = s;
      this.toast(
        `Lovely ${wasUpdate ? "updated" : "installed"}${s.version ? ` (${s.version})` : ""}.`,
        { tone: "ok", detail: "Mods will load next time you start Balatro." },
      );
      if (s.launch_option) localStorage.removeItem("lovelyLaunchDone");
    } catch (e) {
      this.toastError(e);
    } finally {
      this.lovelyBusy = false;
    }
  }

  async uninstallLovely() {
    this.lovelyBusy = true;
    try {
      const s = await api.uninstallLovely();
      if (this.status) this.status.lovely = s;
      this.toast("Lovely removed.", {
        tone: "info",
        detail: "Balatro will start without mods until you reinstall it.",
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

  async install(id: string, opts?: { quiet?: boolean }): Promise<boolean> {
    if (this.busy[id]) return false;
    const isUpdate = this.installedById.has(id);
    const label = isUpdate ? "Updating..." : "Installing...";
    this.#setBusy(id, label);
    try {
      this.report(await api.installMod(id), { quiet: opts?.quiet, updated: isUpdate });
      return true;
    } catch (e) {
      this.toastError(e);
      return false;
    } finally {
      this.#clearBusy(id);
      await this.refreshInstalled();
    }
  }

  report(r: InstallReport, opts?: { quiet?: boolean; updated?: boolean }) {
    const [main, ...extra] = r.installed;
    if (main && !opts?.quiet) {
      const verb = opts?.updated ? "Updated" : "Installed";
      if (extra.length) {
        this.toast(`${verb} ${main} + ${extra.length} dependenc${extra.length === 1 ? "y" : "ies"}`, {
          tone: "ok",
          detail: extra.join(", "),
        });
      } else {
        this.toast(`${verb} ${main}`, "ok");
      }
    }
    if (r.replaced?.length) {
      this.toast(
        `Turned off ${r.replaced.join(", ")}`,
        {
          tone: "info",
          detail: `Prevents clashes with the newer copy.`,
        },
      );
    }
    for (const c of r.conflicts ?? []) {
      this.toast(`Heads up: ${c}`, {
        tone: "warn",
        detail: "You may want to disable one of the conflicting mods.",
      });
    }
    if (r.missing.length) {
      this.toast(`Missing dependenc${r.missing.length === 1 ? "y" : "ies"}: ${r.missing.join(", ")}`, {
        tone: "warn",
        detail: `Not found in the index — you may need to install ${r.missing.length === 1 ? "it" : "them"} manually.`,
      });
    }
  }

  async installFromUrl(url: string): Promise<boolean> {
    this.#setBusy(url, "Installing from link...");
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
      this.toastError(e);
    }
    await this.refreshInstalled();
  }

  async uninstall(folder: string) {
    this.#setBusy(folder, "Removing...");
    try {
      await api.uninstall(folder);
      this.toast(`Removed ${folder}`, "info");
    } catch (e) {
      this.toastError(e);
    } finally {
      this.#clearBusy(folder);
      await this.refreshInstalled();
    }
  }

  async updateAll() {
    if (this.batch) return;
    const queue = this.updates.filter((item) => item.marker && !this.busy[item.marker.id]);
    if (!queue.length) return;
    const total = queue.length;
    let updated = 0;
    let failed = 0;
    const first = queue[0];
    this.batch = {
      label: "Updating mods",
      current: 1,
      total,
      currentItem: first.marker?.title ?? first.folder,
    };
    try {
      for (let idx = 0; idx < queue.length; idx++) {
        const item = queue[idx];
        const modId = item.marker!.id;
        const title = item.marker?.title ?? item.folder;
        this.batch = {
          label: "Updating mods",
          current: idx + 1,
          total,
          currentItem: title,
        };
        const ok = await this.install(modId, { quiet: true });
        if (ok) updated += 1;
        else failed += 1;
      }
    } finally {
      this.batch = null;
    }
    if (updated > 0 && failed === 0) {
      this.toast(`Updated ${updated} mod${updated === 1 ? "" : "s"}`, "ok");
    } else if (updated > 0) {
      this.toast(`Updated ${updated} of ${total} mods`, {
        tone: "warn",
        detail: `${failed} could not be updated.`,
      });
    } else if (failed > 0) {
      this.toast(`Couldn't update ${failed} mod${failed === 1 ? "" : "s"}`, "err");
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
