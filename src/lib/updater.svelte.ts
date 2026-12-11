// Self-update from github releases (tauri updater plugin).
import { errText, inTauriApp } from "./api";
import { app } from "./state.svelte";

type Update = Awaited<ReturnType<typeof import("@tauri-apps/plugin-updater").check>>;

class Updater {
  // Update is a class instance with native methods; keep it raw (unproxied).
  update = $state.raw<NonNullable<Update> | null>(null);
  checking = $state(false);
  installing = $state(false);
  progress = $state(0);
  lastError = $state<string | null>(null);

  #scheduled = false;

  /** Defer background update check until after first paint / idle. */
  scheduleCheck(delayMs = 1500) {
    if (!inTauriApp || this.#scheduled) return;
    this.#scheduled = true;
    if (typeof window === "undefined") return;
    const run = () => void this.check(false);
    const ric = (
      window as Window & { requestIdleCallback?: (cb: () => void, opts?: { timeout: number }) => number }
    ).requestIdleCallback;
    setTimeout(() => {
      if (ric) ric(run, { timeout: 2000 });
      else run();
    }, delayMs);
  }

  async check(manual = false) {
    if (!inTauriApp) {
      if (manual) app.toast("updates only work in the installed app");
      return;
    }
    if (this.checking || this.installing) return;
    this.checking = true;
    this.lastError = null;
    try {
      const { check } = await import("@tauri-apps/plugin-updater");
      this.update = await check();
      if (manual && !this.update) app.toast("you're on the newest version");
    } catch (e) {
      // no published release yet (or github is unreachable): nothing to update to
      const msg = errText(e);
      const none = /valid release JSON|404/i.test(msg);
      this.lastError = none ? null : msg;
      if (manual) {
        if (none) app.toast("no newer version is out yet");
        else app.toast(`couldn't check for updates: ${msg}`, "err");
      }
    } finally {
      this.checking = false;
    }
  }

  async install() {
    if (!this.update || this.installing) return;
    this.installing = true;
    this.progress = 0;
    let total = 0;
    let got = 0;
    try {
      await this.update.downloadAndInstall((ev) => {
        if (ev.event === "Started") total = ev.data.contentLength ?? 0;
        if (ev.event === "Progress") {
          got += ev.data.chunkLength;
          this.progress = total ? Math.min(1, got / total) : 0;
        }
      });
      const { relaunch } = await import("@tauri-apps/plugin-process");
      await relaunch();
    } catch (e) {
      app.toast(`update failed: ${errText(e)}`, "err");
      this.installing = false;
    }
  }
}

export const updater = new Updater();
