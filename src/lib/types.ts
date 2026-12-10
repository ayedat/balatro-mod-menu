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
  checked_at?: number;
}

export interface InstallReport {
  installed: string[];
  missing: string[];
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
}
