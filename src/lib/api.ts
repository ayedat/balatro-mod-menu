import type { InstalledMod, InstallReport, LovelyStatus, ModIndex, Settings, Status } from "./types";

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) {
    const { invoke } = await import("@tauri-apps/api/core");
    return invoke<T>(cmd, args);
  }
  // Plain browser (pnpm dev without tauri): use a fake backend so the UI can be worked on.
  const { mock } = await import("./mock");
  return mock<T>(cmd, args);
}

export const api = {
  status: () => call<Status>("status"),
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) => call<void>("save_settings", { settings }),
  loadIndex: (force = false) => call<ModIndex>("load_index", { force }),
  getDescription: (id: string) => call<string>("get_description", { id }),
  listInstalled: () => call<InstalledMod[]>("list_installed"),
  installMod: (id: string) => call<InstallReport>("install_mod", { id }),
  installFromUrl: (url: string) => call<InstallReport>("install_from_url", { url }),
  setEnabled: (folder: string, enabled: boolean) => call<void>("set_enabled", { folder, enabled }),
  uninstall: (folder: string) => call<void>("uninstall", { folder }),
  installLovely: () => call<LovelyStatus>("install_lovely"),
  uninstallLovely: () => call<LovelyStatus>("uninstall_lovely"),
  lovelyLatest: () => call<string | null>("lovely_latest"),
  openModsFolder: () => call<void>("open_mods_folder"),
  openUrl: (url: string) => call<void>("open_url", { url }),
  launchGame: () => call<void>("launch_game"),
};

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
