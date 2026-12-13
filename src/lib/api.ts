import type {
  Backup,
  BootstrapData,
  BulkReport,
  Crash,
  ModChangelog,
  ModPage,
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
  ProfilesInfo,
  CreatorBuild,
  CodeList,
  CodeSlot,
  ItemLua,
  LuaProblem,
  CreatorExport,
  CreatorInstall,
  TestPlan,
  CreatorMod,
  CreatorStatus,
  AtlasInfo,
  RestoreOptions,
  RestoreReport,
  Settings,
  SnapshotExportResult,
  SnapshotPreview,
  Status,
  PerfStatus,
} from "./types";
import type {
  DeviceCode,
  DevicePoll,
  PublishRequest,
  PublishResult,
  ShareStatus,
  ThunderstoreRequest,
  ThunderstoreResult,
} from "./share";

export const inTauriApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type InvokeFn = typeof import("@tauri-apps/api/core").invoke;
type MockFn = typeof import("./mock").mock;

let invokeFn: InvokeFn | null = null;
let invokePromise: Promise<InvokeFn> | null = null;
let mockFn: MockFn | null = null;
let mockPromise: Promise<MockFn> | null = null;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauriApp) {
    if (invokeFn) return invokeFn<T>(cmd, args);
    if (!invokePromise) {
      invokePromise = import("@tauri-apps/api/core")
        .then((m) => (invokeFn = m.invoke))
        .catch((err) => {
          invokePromise = null;
          throw err;
        });
    }
    const invoke = await invokePromise;
    return invoke<T>(cmd, args);
  }
  // Plain browser (pnpm dev without tauri): use a fake backend so the UI can be worked on.
  if (mockFn) return mockFn<T>(cmd, args);
  if (!mockPromise) {
    mockPromise = import("./mock")
      .then((m) => (mockFn = m.mock))
      .catch((err) => {
        mockPromise = null;
        throw err;
      });
  }
  const mock = await mockPromise;
  return mock<T>(cmd, args);
}

// In-flight deduplication for concurrent read-only IPC calls.
const inflight = new Map<string, Promise<unknown>>();

function dedup<T>(key: string, fn: () => Promise<T>): Promise<T> {
  const existing = inflight.get(key) as Promise<T> | undefined;
  if (existing) return existing;
  const p = fn().finally(() => {
    if (inflight.get(key) === p) inflight.delete(key);
  });
  inflight.set(key, p);
  return p;
}

// Bounded LRU cache for fetched mod descriptions (avoids re-fetching on detail reopen).
const MAX_DESC_CACHE = 64;
const descCache = new Map<string, string>();

function getCachedDesc(id: string): string | undefined {
  const hit = descCache.get(id);
  if (hit === undefined) return undefined;
  descCache.delete(id);
  descCache.set(id, hit);
  return hit;
}

function setCachedDesc(id: string, text: string): void {
  if (descCache.size >= MAX_DESC_CACHE) {
    const oldest = descCache.keys().next().value;
    if (oldest !== undefined) descCache.delete(oldest);
  }
  descCache.set(id, text);
}

// Short-lived settings cache so opening SettingsView doesn't repeat get_settings IPC.
let settingsCache: Settings | null = null;
const cloneSettings = (s: Settings): Settings => ({ ...s, favorites: [...s.favorites] });

export function primeSettingsCache(s: Settings): void {
  settingsCache = cloneSettings(s);
}

export function clearDescriptionCache(): void {
  descCache.clear();
}

export const api = {
  bootstrap: () => dedup("bootstrap", () => call<BootstrapData>("bootstrap")),
  loadCachedIndex: () => dedup("load_cached_index", () => call<ModIndex | null>("load_cached_index")),
  status: () => dedup("status", () => call<Status>("status")),
  getSettings: (): Promise<Settings> => {
    if (settingsCache) return Promise.resolve(cloneSettings(settingsCache));
    return dedup("get_settings", () =>
      call<Settings>("get_settings").then((s) => {
        settingsCache = cloneSettings(s);
        return cloneSettings(s);
      }),
    );
  },
  saveSettings: async (settings: Settings): Promise<void> => {
    await call<void>("save_settings", { settings });
    settingsCache = cloneSettings(settings);
  },
  loadIndex: (force = false) => {
    if (force) descCache.clear();
    return dedup(`load_index:${force ? "1" : "0"}`, () => call<ModIndex>("load_index", { force }));
  },
  getDescription: (id: string): Promise<string> => {
    const cached = getCachedDesc(id);
    if (cached !== undefined) return Promise.resolve(cached);
    return dedup(`get_description:${id}`, () =>
      call<string>("get_description", { id }).then((text) => {
        setCachedDesc(id, text);
        return text;
      }),
    );
  },
  listInstalled: () => dedup("list_installed", () => call<InstalledMod[]>("list_installed")),
  installMod: (id: string) => call<InstallReport>("install_mod", { id }),
  installFromUrl: (url: string) => call<InstallReport>("install_from_url", { url }),
  setEnabled: (folder: string, enabled: boolean) => call<void>("set_enabled", { folder, enabled }),
  uninstall: (folder: string) => call<void>("uninstall", { folder }),
  bulkSetEnabled: (folders: string[], enabled: boolean) =>
    call<BulkReport>("bulk_set_enabled", { folders, enabled }),
  bulkUninstall: (folders: string[]) => call<BulkReport>("bulk_uninstall", { folders }),
  installLovely: () => call<LovelyStatus>("install_lovely"),
  uninstallLovely: () => call<LovelyStatus>("uninstall_lovely"),
  lovelyLatest: () => dedup("lovely_latest", () => call<string | null>("lovely_latest")),
  openModsFolder: () => call<void>("open_mods_folder"),
  openFolder: (target: FolderTarget) => call<void>("open_folder", { target }),
  openUrl: (url: string) => call<void>("open_url", { url }),
  launchGame: (vanilla = false) => call<void>("launch_game", { vanilla }),
  packsList: () => dedup("packs_list", () => call<Modpack[]>("packs_list")),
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
  backupsList: () => dedup("backups_list", () => call<Backup[]>("backups_list")),
  backupNow: () => call<Backup>("backup_now"),
  backupRestore: (file: string) => call<void>("backup_restore", { file }),
  setupBackupExport: (includeSaves: boolean) =>
    call<SnapshotExportResult>("setup_backup_export", { includeSaves }),
  setupBackupInspect: (dataB64: string) => call<SnapshotPreview>("setup_backup_inspect", { dataB64 }),
  setupBackupRestore: async (dataB64: string, options: RestoreOptions) => {
    const report = await call<RestoreReport>("setup_backup_restore", { dataB64, options });
    settingsCache = null;
    return report;
  },
  profilesList: () => dedup("profiles_list", () => call<ProfilesInfo>("profiles_list")),
  profileCreate: (name: string) => call<Profile>("profile_create", { name }),
  profileSwitch: (name: string) => call<string[]>("profile_switch", { name }),
  profileDelete: (name: string) => call<void>("profile_delete", { name }),
  modConfigGet: (folder: string) => call<ModConfig>("mod_config_get", { folder }),
  modConfigSet: (modId: string, value: Lua) => call<void>("mod_config_set", { modId, value }),
  lastCrash: () => dedup("last_crash", () => call<Crash | null>("last_crash")),
  conflictsBeforeInstall: (id: string) => call<string[]>("conflicts_before_install", { id }),
  takePendingDeepLinks: () => call<string[]>("take_pending_deep_links"),
  modChangelog: (id: string) => call<ModChangelog>("mod_changelog", { id }),
  modPage: (id: string) => dedup(`mod_page:${id}`, () => call<ModPage>("mod_page", { id })),
  runDiagnostics: (lovelyLatest?: string | null) =>
    call<DiagnosticReport>("run_diagnostics", { lovelyLatest: lovelyLatest ?? null }),
  cleanDuplicateLovely: () => call<LovelyStatus>("clean_duplicate_lovely"),
  perfStatus: () => dedup("perf_status", () => call<PerfStatus>("perf_status")),
  perfApply: (ids: string[]) => call<PerfStatus>("perf_apply", { ids }),
  perfUndo: () => call<PerfStatus>("perf_undo"),
  perfSetAmuletAnims: (skip: boolean) => call<PerfStatus>("perf_set_amulet_anims", { skip }),
  creatorList: () => call<CreatorMod[]>("creator_list"),
  creatorSave: (mod: CreatorMod) => call<CreatorMod>("creator_save", { mod }),
  creatorDelete: (id: string) => call<void>("creator_delete", { id }),
  // jokerKey is the art key of a joker, consumable, deck, voucher, tag, blind, booster, enhancement, seal, suit icon, or texture patch. The command name stays. Editions have no art.
  creatorSetArt: (id: string, jokerKey: string, png1x: string, png2x: string) =>
    call<void>("creator_set_art", { id, jokerKey, png1x, png2x }),
  creatorGetArt: (id: string, jokerKey: string) => call<string | null>("creator_get_art", { id, jokerKey }),
  creatorSetSound: (id: string, key: string, data: string, ext: "ogg" | "wav") =>
    call<void>("creator_set_sound", { id, key, data, ext }),
  creatorGetSound: (id: string, key: string) => call<string | null>("creator_get_sound", { id, key }),
  creatorListAtlases: () => call<AtlasInfo[]>("creator_list_atlases", {}),
  creatorAtlasImage: (key: string) => call<string>("creator_atlas_image", { key }),
  creatorBuild: (mod: CreatorMod) => call<CreatorBuild>("creator_build", { mod }),
  creatorItemLua: (mod: CreatorMod, list: CodeList, key: string) =>
    call<ItemLua>("creator_item_lua", { mod, list, key }),
  creatorCheckLua: (code: string, slot: CodeSlot) => call<LuaProblem[]>("creator_check_lua", { code, slot }),
  creatorInstall: (id: string) => call<CreatorInstall>("creator_install", { id }),
  creatorTestRun: (id: string, plan: TestPlan) => call<CreatorInstall>("creator_test_run", { id, plan }),
  creatorUninstall: (id: string) => call<void>("creator_uninstall", { id }),
  creatorStatus: (id: string) => call<CreatorStatus>("creator_status", { id }),
  creatorExport: (id: string) => call<CreatorExport>("creator_export", { id }),
  shareStatus: (id?: string | null) => call<ShareStatus>("share_status", { id: id ?? null }),
  shareGithubDeviceStart: () => call<DeviceCode>("share_github_device_start"),
  shareGithubDevicePoll: (deviceCode: string) => call<DevicePoll>("share_github_device_poll", { deviceCode }),
  shareGithubToken: (token: string) => call<ShareStatus>("share_github_token", { token }),
  shareGithubSignOut: () => call<void>("share_github_sign_out"),
  sharePublish: (req: PublishRequest) => call<PublishResult>("share_publish", { req }),
  shareThunderstoreSignIn: (team: string, token: string) =>
    call<ShareStatus>("share_thunderstore_sign_in", { team, token }),
  shareThunderstoreSignOut: () => call<void>("share_thunderstore_sign_out"),
  shareThunderstoreExport: (req: ThunderstoreRequest) => call<CreatorExport>("share_thunderstore_export", { req }),
  shareThunderstorePublish: (req: ThunderstoreRequest) =>
    call<ThunderstoreResult>("share_thunderstore_publish", { req }),
  shareRemix: (repo: string) => call<CreatorMod>("share_remix", { repo }),
};

/** Progress lines from the share commands (Tauri event; no-op in the browser mock). */
export async function onShareProgress(cb: (line: string) => void): Promise<() => void> {
  if (!inTauriApp) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return listen<string>("share-progress", (e) => cb(e.payload));
}

export function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : JSON.stringify(e);
}
