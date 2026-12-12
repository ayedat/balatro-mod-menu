export type Source = "bmi" | "thunderstore" | "builtin" | "github" | "url";

export interface ModEntry {
  id: string;
  source: Source;
  title: string;
  author: string;
  summary: string;
  description?: string;
  categories: string[];
  version: string;
  download_url: string;
  repo?: string;
  thumbnail_url?: string;
  folder_name?: string;
  updated_at?: number;
  downloads?: number;
  requires: string[];
  mod_ids?: string[];
  deps?: string[];
  conflicts?: string[];
  checked_at?: number;
}

export interface InstallReport {
  installed: string[];
  missing: string[];
  conflicts?: string[];
  replaced?: string[];
}

export interface PackMod {
  id: string;
  title: string;
  version?: string | null;
}

export interface Modpack {
  format?: string;
  name: string;
  description: string;
  author: string;
  created_at: number;
  mods: PackMod[];
}

export interface PackReport {
  installed: string[];
  missing: string[];
  not_found: string[];
  turned_off: string[];
}

export interface Backup {
  file: string;
  created_at: number;
  label: string;
  size: number;
}

export interface Profile {
  name: string;
  enabled: string[];
  created_at: number;
}

export interface Crash {
  log_file: string;
  time: number;
  excerpt: string;
  suspects: string[];
}

export type Lua =
  | { type: "bool"; value: boolean }
  | { type: "number"; value: number }
  | { type: "string"; value: string }
  | { type: "table"; value: { key: string | number | null; value: Lua }[] };

export interface ModConfig {
  mod_id: string;
  config?: Lua | null;
  is_default: boolean;
  error?: string | null;
}

export interface ModIndex {
  generated_at: number;
  mods: ModEntry[];
}

export interface Marker {
  id: string;
  title: string;
  version: string;
  source: Source;
  installed_at: number;
}

export interface InstalledMod {
  folder: string;
  path: string;
  enabled: boolean;
  marker?: Marker | null;
}

export interface Status {
  paths: {
    platform: "windows" | "macos" | "linux";
    game_dir?: string | null;
    mods_dir?: string | null;
    proton: boolean;
  };
  game_found: boolean;
  lovely?: LovelyStatus | null;
  version: string;
}

export interface LovelyStatus {
  installed: boolean;
  version?: string | null;
  note?: string | null;
  launch_option?: string | null;
}

export interface Settings {
  game_dir?: string | null;
  mods_dir?: string | null;
  index_url: string;
  bmi_repo: string;
  use_thunderstore: boolean;
  auto_update_mods: boolean;
  favorites: string[];
}

export type DiagnosticSeverity = "error" | "warning" | "info";

export type DiagnosticIssueKind =
  | "lovely_missing"
  | "lovely_corrupt"
  | "lovely_duplicate"
  | "lovely_outdated"
  | "steamodded_missing"
  | "steamodded_disabled"
  | "disabled_dependency"
  | "missing_dependency"
  | "conflict"
  | "duplicate_mod_id"
  | "broken_manifest"
  | "nested_mod_folder"
  | "empty_mod_folder"
  | "outdated_mod";

export type DiagnosticFixAction =
  | { kind: "install_lovely" }
  | { kind: "clean_lovely_dll" }
  | { kind: "install_mod"; id: string; title: string }
  | { kind: "enable_mod"; folder: string; title: string }
  | { kind: "disable_mod"; folder: string; title: string }
  | { kind: "open_folder"; folder: string };

export interface DiagnosticIssue {
  id: string;
  severity: DiagnosticSeverity;
  kind: DiagnosticIssueKind;
  title: string;
  detail: string;
  mod_folder?: string | null;
  mod_title?: string | null;
  fix?: DiagnosticFixAction | null;
}

export interface DiagnosticSummary {
  errors: number;
  warnings: number;
  info: number;
  mods_checked: number;
  enabled_count: number;
}

export interface DiagnosticReport {
  checked_at: number;
  summary: DiagnosticSummary;
  issues: DiagnosticIssue[];
}

export interface SnapshotExportResult {
  path: string;
  filename: string;
  created_at: number;
  size_bytes: number;
  mod_count: number;
  config_count: number;
  modpack_count: number;
  profile_count: number;
  includes_saves: boolean;
}

export interface SnapshotPreview {
  created_at: number;
  active_profile?: string | null;
  total_mods: number;
  enabled_mods: number;
  already_installed_mods: number;
  missing_installable_mods: string[];
  unlisted_mods: string[];
  config_count: number;
  modpack_count: number;
  profile_count: number;
  favorites_count: number;
  has_saves: boolean;
  archive_bytes: number;
}

export interface RestoreOptions {
  restore_settings: boolean;
  restore_configs: boolean;
  restore_modpacks: boolean;
  restore_profiles: boolean;
  restore_enabled_states: boolean;
  install_missing_mods: boolean;
  restore_saves: boolean;
}

export interface BulkFailure {
  folder: string;
  error: string;
}

export interface BulkReport {
  succeeded: string[];
  failed: BulkFailure[];
}

export type FolderTarget =
  | { kind: "mods" }
  | { kind: "game" }
  | { kind: "logs" }
  | { kind: "saves" }
  | { kind: "mod"; folder: string };

export type ChangelogSource = "release_notes" | "commits";

export interface ChangeNote {
  title: string;
  body: string;
  published_at: number | null;
  url: string | null;
  version: string | null;
}

export interface ModChangelog {
  repo: string;
  source: ChangelogSource;
  installed_version: string | null;
  latest_version: string | null;
  url: string | null;
  notes: ChangeNote[];
}

export interface PackFromFoldersResult {
  pack: Modpack;
  skipped: string[];
}

export interface RestoreReport {
  mods_installed: string[];
  mods_failed: string[];
  states_applied: number;
  configs_restored: number;
  modpacks_restored: number;
  profiles_restored: number;
  saves_restored: boolean;
  settings_restored: boolean;
  safety_backup_created: boolean;
  warnings: string[];
}

export interface ProfilesInfo {
  profiles: Profile[];
  active?: string | null;
}

export interface BootstrapData {
  status: Status;
  settings: Settings;
  installed: InstalledMod[];
  profiles: ProfilesInfo;
  crash: Crash | null;
  cached_index: ModIndex | null;
  index_fresh: boolean;
}

export interface BrowseFilterOptions {
  query?: string;
  category?: string;
  source?: "all" | "bmi" | "thunderstore" | "github";
  sort?: "updated" | "name" | "downloads";
  view?: "all" | "favorites" | "fresh" | "popular";
  nowSec?: number;
}

export interface TweakState {
  id: string;
  label: string;
  detail: string;
  recommended: boolean;
  /** The setting exists in this game's settings file. */
  available: boolean;
  /** Already set to the fast value. */
  done: boolean;
}

export interface PerfStatus {
  settings_found: boolean;
  error?: string | null;
  tweaks: TweakState[];
  can_undo: boolean;
  /** null when Amulet isn't installed. */
  amulet_skip_anims?: boolean | null;
  game_running: boolean;
}
