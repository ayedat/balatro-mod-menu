import type {
  Backup,
  BulkReport,
  Crash,
  ModChangelog,
  FolderTarget,
  DiagnosticReport,
  InstalledMod,
  InstallReport,
  LovelyStatus,
  Lua,
  ModConfig,
  ModIndex,
  Modpack,
  PackFromFoldersResult,
  PackReport,
  Profile,
  RestoreOptions,
  RestoreReport,
  Settings,
  SnapshotExportResult,
  SnapshotPreview,
  Status,
} from "./types";

export const inTauriApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;


async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauriApp) {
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
  bulkSetEnabled: (folders: string[], enabled: boolean) =>
    call<BulkReport>("bulk_set_enabled", { folders, enabled }),
  bulkUninstall: (folders: string[]) => call<BulkReport>("bulk_uninstall", { folders }),
  installLovely: () => call<LovelyStatus>("install_lovely"),
  uninstallLovely: () => call<LovelyStatus>("uninstall_lovely"),
  lovelyLatest: () => call<string | null>("lovely_latest"),
  openModsFolder: () => call<void>("open_mods_folder"),
  openFolder: (target: FolderTarget) => call<void>("open_folder", { target }),
  openUrl: (url: string) => call<void>("open_url", { url }),
  launchGame: (vanilla = false) => call<void>("launch_game", { vanilla }),
  packsList: () => call<Modpack[]>("packs_list"),
  packSave: (pack: Modpack) => call<void>("pack_save", { pack }),
  packDelete: (name: string) => call<void>("pack_delete", { name }),
  packFromInstalled: (name: string, onlyEnabled: boolean) =>
    call<{ pack: Modpack; skipped: string[] }>("pack_from_installed", { name, onlyEnabled }),
  packFromFolders: (name: string, folders: string[]) =>
    call<PackFromFoldersResult>("pack_from_folders", { name, folders }),
  packCode: (pack: Modpack) => call<string>("pack_code", { pack }),
  packParse: (text: string) => call<Modpack>("pack_parse", { text }),
  packInstall: (pack: Modpack, exclusive: boolean) => call<PackReport>("pack_install", { pack, exclusive }),
  packExportFile: (pack: Modpack) => call<string>("pack_export_file", { pack }),
  backupsList: () => call<Backup[]>("backups_list"),
  backupNow: () => call<Backup>("backup_now"),
  backupRestore: (file: string) => call<void>("backup_restore", { file }),
  setupBackupExport: (includeSaves: boolean) =>
    call<SnapshotExportResult>("setup_backup_export", { includeSaves }),
  setupBackupInspect: (dataB64: string) => call<SnapshotPreview>("setup_backup_inspect", { dataB64 }),
  setupBackupRestore: (dataB64: string, options: RestoreOptions) =>
    call<RestoreReport>("setup_backup_restore", { dataB64, options }),
  profilesList: () => call<{ profiles: Profile[]; active?: string | null }>("profiles_list"),
  profileCreate: (name: string) => call<Profile>("profile_create", { name }),
  profileSwitch: (name: string) => call<string[]>("profile_switch", { name }),
  profileDelete: (name: string) => call<void>("profile_delete", { name }),
  modConfigGet: (folder: string) => call<ModConfig>("mod_config_get", { folder }),
  modConfigSet: (modId: string, value: Lua) => call<void>("mod_config_set", { modId, value }),
  lastCrash: () => call<Crash | null>("last_crash"),
  modChangelog: (id: string) => call<ModChangelog>("mod_changelog", { id }),
  runDiagnostics: (lovelyLatest?: string | null) =>
    call<DiagnosticReport>("run_diagnostics", { lovelyLatest: lovelyLatest ?? null }),
  cleanDuplicateLovely: () => call<LovelyStatus>("clean_duplicate_lovely"),
};

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
