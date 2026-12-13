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
  /** Made in the Create tab and shared to github. */
  made_with_app?: boolean;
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

export type CrashCause =
  | { kind: "duplicate_steamodded" }
  | { kind: "needs_talisman" }
  | { kind: "big_numbers" }
  | { kind: "old_steamodded"; needed: string; have: string | null }
  | { kind: "missing_dependency"; names: string[] }
  | { kind: "missing_module"; module: string }
  | { kind: "broken_patch"; file: string }
  | { kind: "missing_file"; file: string }
  | { kind: "out_of_memory" }
  | { kind: "mod_bug" }
  | { kind: "unknown" };

export type CrashEvidence = "error" | "stack" | "patch" | "requirement";

export interface CrashCulprit {
  folder: string;
  title: string;
  version: string | null;
  enabled: boolean;
  evidence: CrashEvidence[];
  /** Create-tab project id when the mod was made in the app. */
  creation: string | null;
}

export type CrashFix =
  | { kind: "update"; folder: string }
  | { kind: "disable"; folder: string }
  | { kind: "reinstall"; folder: string }
  | { kind: "reinstall_creation"; id: string; folder: string }
  | { kind: "edit_creation"; id: string }
  | { kind: "install"; name: string }
  | { kind: "update_steamodded" }
  | { kind: "health_check" };

export interface Crash {
  log_file: string;
  time: number;
  excerpt: string;
  suspects: string[];
  /** Older builds didn't send the fields below. */
  message?: string;
  location?: string | null;
  cause?: CrashCause;
  culprits?: CrashCulprit[];
  fixes?: CrashFix[];
  game_version?: string | null;
  smods_version?: string | null;
  lovely_version?: string | null;
  failed_patches?: { folder: string | null; target: string }[];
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
  decks: Deck[];
  vouchers: Voucher[];
  challenges: Challenge[];
  tags: Tag[];
  blinds: Blind[];
  boosters: Booster[];
  enhancements: Enhancement[];
  seals: Seal[];
  editions: Edition[];
  suits: CustomSuit[];
  ranks: CustomRank[];
  sounds: SoundAsset[];
  textures: TexturePatch[];
  /** Hand-written Lua that runs before every item. Missing when empty. */
  custom_lua?: string;
  created_at: number;
  updated_at: number;
}

export interface CustomRarity {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  badge_colour: string;
  weight: number;
}

export interface CustomConsumableType {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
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
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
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

export type Action =
  | { kind: "enhance"; enhancement: ItemRef }
  | { kind: "set_suit"; suit: "Spades" | "Hearts" | "Clubs" | "Diamonds" }
  | { kind: "rank_up"; amount: number }
  | { kind: "add_seal"; seal: ItemRef }
  | { kind: "add_edition"; edition: ItemRef; target: "selected" | "random_joker" }
  | { kind: "destroy_selected" }
  | { kind: "copy_selected"; copies: number }
  | { kind: "money"; amount: number }
  | { kind: "double_money"; max: number }
  | { kind: "level_up_hand"; hand: PokerHand | "most_played"; levels: number }
  | { kind: "create"; set: "Tarot" | "Planet" | "Spectral" | "Joker" | string; count: number };

export interface CustomConsumable {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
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

export type SuitName = "Spades" | "Hearts" | "Clubs" | "Diamonds";

export interface ItemRef {
  source: "vanilla" | "mod";
  key: string;
}

export interface DeckStart {
  dollars: number;
  hands: number;
  discards: number;
  hand_size: number;
  joker_slots: number;
  consumable_slots: number;
  /** Vanilla suit names, or bare keys of suits in this mod. Null keeps every suit in the pool. */
  suits: string[] | null;
  /** Vanilla ranks are 2..14. Strings are bare keys of ranks in this mod. Null keeps every rank in the pool. */
  ranks: (number | string)[] | null;
  enhancement: ItemRef | null;
  jokers: ItemRef[];
  consumables: ItemRef[];
  vouchers: ItemRef[];
}

export interface Deck {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  start: DeckStart;
}

export type VoucherSlot = "hand_size" | "hands" | "discards" | "joker_slots" | "consumable_slots" | "shop_slots";

export type VoucherEffect =
  | { kind: VoucherSlot; amount: number }
  | { kind: "dollars"; amount: number }
  | { kind: "interest_cap"; amount: number }
  | { kind: "reroll_discount"; amount: number }
  | { kind: "shop_discount"; percent: number };

export interface Voucher {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  cost: number;
  requires: ItemRef | null;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  effects: VoucherEffect[];
}

export interface ChallengeRule {
  id: string;
}

export interface ChallengeModifiers {
  dollars: number | null;
  hands: number | null;
  discards: number | null;
  hand_size: number | null;
  joker_slots: number | null;
  consumable_slots: number | null;
  reroll_cost: number | null;
}

export type ChallengeEdition = "foil" | "holo" | "polychrome" | "negative";

export interface ChallengeJoker {
  item: ItemRef;
  eternal: boolean;
  edition: ChallengeEdition | null;
}

export interface Challenge {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  deck: ItemRef;
  rules: ChallengeRule[];
  modifiers: ChallengeModifiers;
  jokers: ChallengeJoker[];
  consumables: ItemRef[];
  vouchers: ItemRef[];
  banned: {
    jokers: ItemRef[];
    consumables: ItemRef[];
    vouchers: ItemRef[];
    tags: ItemRef[];
    blinds: ItemRef[];
  };
  suits: string[] | null;
  ranks: (number | string)[] | null;
}

export type PoolMode = "always" | "deck_only";

export interface CustomSuit {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  glyph: string;
  lc_colour: string;
  hc_colour: string;
  has_icon: boolean;
  in_pool: PoolMode;
}

export interface CustomRank {
  key: string;
  name: string;
  shorthand: string;
  nominal: number;
  face: boolean;
  /** Vanilla 2..14, or another rank's bare key. Straights walk `next`, so this is the rank that points at this one. */
  after: number | string;
  straight_edge: boolean;
  in_pool: PoolMode;
}

export type SoundKind = "replace" | "music";

export type MusicWhen = "always" | "shop" | "boss" | "booster" | "main_menu";

export interface SoundAsset {
  key: string;
  name: string;
  kind: SoundKind;
  replaces: string | null;
  when: MusicWhen | null;
  volume: number;
  pitch: number;
  has_file: boolean;
}

export interface TexturePatch {
  key: string;
  atlas: string;
  x: number;
  y: number;
  has_art: boolean;
}

export interface AtlasInfo {
  key: string;
  path: string;
  px: number;
  py: number;
  cols: number;
  rows: number;
}

export type TagReward =
  | { kind: "dollars"; amount: number }
  | { kind: "booster"; pack: ItemRef }
  | { kind: "create"; item: ItemRef | null; set: "Joker" | "Tarot" | "Planet" | "Spectral" | string; rarity?: 1 | 2 | 3 | 4 | string }
  | { kind: "free_reroll"; count: number };

export interface Tag {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  min_ante: number;
  reward: TagReward;
}

export interface BlindBoss {
  min_ante: number;
  max_ante: number | null;
  showdown: boolean;
}

export type BlindDebuff =
  | { kind: "suit"; suit: SuitName }
  | { kind: "face" }
  | { kind: "ranks"; ranks: number[] }
  | { kind: "hand_types"; hands: PokerHand[]; mode: "banned" | "only" }
  | { kind: "max_cards"; n: number }
  | { kind: "min_cards"; n: number }
  | { kind: "hand_size"; delta: number }
  | { kind: "lose_dollars_per_card"; amount: number }
  | { kind: "halve_base" };

export interface Blind {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  boss: BlindBoss;
  chips_mult: number;
  dollars: number;
  colour: string;
  debuffs: BlindDebuff[];
}

export interface BoosterContents {
  set: "Joker" | "Tarot" | "Planet" | "Spectral" | "Playing" | string;
  only_mod: boolean;
}

export interface Booster {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  cost: number;
  weight: number;
  size: number;
  choose: number;
  contents: BoosterContents;
  draw_hand: boolean;
  colour: string;
}

export interface Enhancement {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  replace_base: boolean;
  no_rank: boolean;
  no_suit: boolean;
  always_scores: boolean;
  scored: Effect[];
  held: Effect[];
  destroy_chance: number | null;
  weight: number;
}

export interface Seal {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  badge_colour: string;
  scored: Effect[];
  end_of_round_held: Effect[];
  on_discard: { create: "Tarot" | "Planet" | "Spectral" | null };
  weight: number;
}

export type EditionLook = "foil" | "holo" | "polychrome" | "negative" | "none";

export interface Edition {
  key: string;
  /** Hand-written Lua. Missing when there is none. */
  code?: ItemCode;
  name: string;
  description: string[];
  description_auto: boolean;
  look: EditionLook;
  chips: number;
  mult: number;
  xmult: number;
  extra_slot: boolean;
  weight: number;
  in_shop: boolean;
  extra_cost: number;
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

/** Hand-written Lua on one creator item. See crates/mm-core/src/creator/code.rs. */
export interface ItemCode {
  /** Extra fields inside the item's SMODS table. Same-named generated fields are replaced. */
  fields: string;
  /** Lua run right after the item is made; `obj` is the item. */
  after: string;
  /** The whole item, hand-written. Set means the blocks are ignored. */
  lua: string | null;
}

export type CodeSlot = "chunk" | "fields" | "after";

/** Creator lists whose items can carry hand-written code. */
export type CodeList =
  | "rarities"
  | "consumable_types"
  | "jokers"
  | "consumables"
  | "decks"
  | "vouchers"
  | "challenges"
  | "tags"
  | "blinds"
  | "boosters"
  | "enhancements"
  | "seals"
  | "editions"
  | "suits";

export interface LuaProblem {
  line: number;
  col: number;
  message: string;
}

export interface ItemLua {
  /** What the blocks make, without hand-written code. */
  generated: string;
  /** What ships for this item. */
  current: string;
}

export interface CreatorBuild {
  main_lua: string;
  manifest_json: string;
  warnings: string[];
}

export interface CreatorInstall {
  folder: string;
}

/** What a one-click test run starts with. Keys are this mod's bare item keys. */
export interface TestPlan {
  jokers: string[];
  consumables: string[];
  vouchers: string[];
  tags: string[];
  /** The first opens right away, the rest go in the first shop. */
  boosters: string[];
  enhancements: string[];
  seals: string[];
  editions: string[];
  deck: ItemRef | null;
  challenge: string | null;
  blind: string | null;
  /** 1 (white) to 8 (gold). */
  stake: number;
  dollars: number;
  menu_only: boolean;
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
