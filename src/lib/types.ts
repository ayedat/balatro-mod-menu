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

export interface CreatorMod {
  id: string;
  name: string;
  author: string;
  description: string;
  version: string;
  prefix: string;
  badge_colour: string;
  jokers: CustomJoker[];
  rarities: CustomRarity[];
  consumable_types: CustomConsumableType[];
  consumables: CustomConsumable[];
  created_at: number;
  updated_at: number;
}

export interface CustomRarity {
  key: string;
  name: string;
  badge_colour: string;
  weight: number;
}

export interface CustomConsumableType {
  key: string;
  name: string;
  primary_colour: string;
  secondary_colour: string;
  shop_rate: number;
}

export type Stat = "chips" | "mult" | "xmult" | "dollars";

export interface StoredCounters {
  chips: number | null;
  mult: number | null;
  xmult: number | null;
  dollars: number | null;
}

export interface CustomJoker {
  key: string;
  name: string;
  rarity: 1 | 2 | 3 | 4 | string;
  cost: number;
  blueprint_compat: boolean;
  eternal_compat: boolean;
  perishable_compat: boolean;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  rules: Rule[];
  stored: StoredCounters;
}

export type Enhancement = "bonus" | "mult" | "wild" | "glass" | "steel" | "stone" | "gold" | "lucky";

export type Action =
  | { kind: "enhance"; enhancement: Enhancement }
  | { kind: "set_suit"; suit: "Spades" | "Hearts" | "Clubs" | "Diamonds" }
  | { kind: "rank_up"; amount: number }
  | { kind: "add_seal"; seal: "Gold" | "Red" | "Blue" | "Purple" }
  | { kind: "add_edition"; edition: "foil" | "holo" | "polychrome"; target: "selected" | "random_joker" }
  | { kind: "destroy_selected" }
  | { kind: "copy_selected"; copies: number }
  | { kind: "money"; amount: number }
  | { kind: "double_money"; max: number }
  | { kind: "level_up_hand"; hand: PokerHand | "most_played"; levels: number }
  | { kind: "create"; set: "Tarot" | "Planet" | "Spectral" | "Joker" | string; count: number };

export interface CustomConsumable {
  key: string;
  name: string;
  set: "Tarot" | "Planet" | "Spectral" | string;
  cost: number;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  select: { min: number; max: number };
  actions: Action[];
}

export interface Rule {
  trigger: Trigger;
  conditions: Condition[];
  effects: Effect[];
}

export type Trigger =
  | "before_scoring"
  | "hand_scored"
  | "card_scored"
  | "card_held"
  | "retrigger_scored"
  | "card_discarded"
  | "blind_selected"
  | "end_of_round";

export type Condition =
  | { kind: "hand_type"; hand: PokerHand; mode: "is" | "contains" }
  | { kind: "card_suit"; suit: "Spades" | "Hearts" | "Clubs" | "Diamonds" }
  | { kind: "card_rank"; ranks: number[] }
  | { kind: "card_face" }
  | { kind: "hand_size"; op: "lte" | "gte"; n: number }
  | { kind: "no_discards_left" }
  | { kind: "chance"; one_in: number };

export type PokerHand =
  | "High Card"
  | "Pair"
  | "Two Pair"
  | "Three of a Kind"
  | "Straight"
  | "Flush"
  | "Full House"
  | "Four of a Kind"
  | "Straight Flush"
  | "Five of a Kind"
  | "Flush House"
  | "Flush Five";

export type Effect =
  | { kind: "chips"; amount: number }
  | { kind: "mult"; amount: number }
  | { kind: "xmult"; amount: number }
  | { kind: "dollars"; amount: number }
  | { kind: "repetitions"; amount: number }
  | { kind: "grow"; stat: Stat; amount: number }
  | { kind: "reset"; stat: Stat }
  | { kind: "give_stored"; stat: Stat };

export interface CreatorBuild {
  main_lua: string;
  manifest_json: string;
  warnings: string[];
}

export interface CreatorInstall {
  folder: string;
}

export interface CreatorStatus {
  installed: boolean;
  folder: string | null;
  outdated: boolean;
}

export interface CreatorExport {
  path: string;
}

export type LinkKind =
  | "source"
  | "issues"
  | "releases"
  | "discussions"
  | "homepage"
  | "thunderstore"
  | "website"
  | "index"
  | "download";

export interface PageLink {
  kind: LinkKind;
  label: string;
  url: string;
}

export interface RepoStats {
  repo: string;
  stars: number;
  forks: number;
  open_issues: number;
  license?: string;
  topics: string[];
  archived: boolean;
  pushed_at?: number;
  created_at?: number;
}

export interface VersionEntry {
  version: string;
  title?: string;
  published_at?: number;
  downloads?: number;
  body: string;
  url?: string;
  prerelease: boolean;
}

/** Where relative paths in a GitHub markdown file point. */
export interface DocBase {
  raw: string;
  web: string;
}

export interface Doc {
  markdown: string;
  url?: string;
  base?: DocBase;
}

export interface ModPage {
  links: PageLink[];
  stats?: RepoStats;
  versions: VersionEntry[];
  versions_source?: "github_releases" | "thunderstore";
  versions_url?: string;
  changelog?: Doc;
  readme?: Doc;
  description_base?: DocBase;
  notices: string[];
}
