import type { InstalledMod, ModEntry } from "./types";

export type InstallFilter = "all" | "installed" | "not_installed" | "needs_update";
export type BrowseViewMode = "all" | "favorites" | "fresh" | "recent" | "popular" | "community";
export type SourceFilter = "all" | "bmi" | "thunderstore" | "github";
export type SortMode = "updated" | "name" | "downloads";

export const WEEK_SECS = 7 * 86400;
export const MONTH_SECS = 30 * 86400;

export const normName = (s: string): string => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");

/** "Cryptid | Talisman (>=2)" -> ["Cryptid", "Talisman"] */
export const depAlternatives = (dep: string): string[] =>
  dep
    .split("|")
    .map((d) => d.split(/[(<>=]/)[0].trim())
    .filter(Boolean);

function conflictNames(conflicts?: string[]): Set<string> {
  const out = new Set<string>();
  if (!conflicts?.length) return out;
  for (const c of conflicts) {
    for (const alt of depAlternatives(c)) {
      const n = normName(alt);
      if (n) out.add(n);
    }
  }
  return out;
}

function entryNames(entry: ModEntry): Set<string> {
  const out = new Set<string>();
  const add = (s?: string) => {
    if (!s) return;
    const n = normName(s);
    if (n) out.add(n);
  };
  add(entry.title);
  add(entry.folder_name);
  for (const id of entry.mod_ids ?? []) add(id);
  const f = (entry.folder_name ?? entry.title).toLowerCase();
  if (
    entry.id === "bmi:Steamodded@smods" ||
    f.startsWith("smods") ||
    f.startsWith("steamodded")
  ) {
    out.add("steamodded");
  }
  return out;
}

function installedNames(mod: InstalledMod, indexById: ReadonlyMap<string, ModEntry>): Set<string> {
  const out = new Set<string>();
  const add = (s?: string) => {
    if (!s) return;
    const n = normName(s);
    if (n) out.add(n);
  };
  add(mod.folder);
  if (mod.marker) {
    add(mod.marker.title);
    const entry = indexById.get(mod.marker.id);
    if (entry) {
      for (const n of entryNames(entry)) out.add(n);
    }
  }
  const f = mod.folder.toLowerCase();
  if (f.startsWith("smods") || f.startsWith("steamodded")) {
    out.add("steamodded");
  }
  return out;
}

function intersects(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  if (a.size === 0 || b.size === 0) return false;
  for (const item of a) {
    if (b.has(item)) return true;
  }
  return false;
}

/**
 * Returns true if `entry` has no declared conflict with any currently-enabled
 * installed mod (checked in both directions using normalized names/alternatives).
 */
export function isCompatibleWithEnabled(
  entry: ModEntry,
  enabledMods: InstalledMod[],
  indexById: Map<string, ModEntry>,
): boolean {
  if (enabledMods.length === 0) return true;
  const myConflicts = conflictNames(entry.conflicts);
  const myNames = entryNames(entry);

  for (const mod of enabledMods) {
    if (!mod.enabled) continue;
    if (mod.marker?.id === entry.id) continue;

    if (myConflicts.size > 0 && intersects(myConflicts, installedNames(mod, indexById))) {
      return false;
    }

    const otherEntry = mod.marker ? indexById.get(mod.marker.id) : undefined;
    if (otherEntry?.conflicts?.length) {
      const theirConflicts = conflictNames(otherEntry.conflicts);
      if (intersects(theirConflicts, myNames)) {
        return false;
      }
    }
  }

  return true;
}

export interface FilterModsOptions {
  view: BrowseViewMode;
  source: SourceFilter;
  sort: SortMode;
  query: string;
  installFilter: InstallFilter;
  compatibleOnly: boolean;
  selectedTags: string[];
  favorites: ReadonlySet<string>;
  installed: InstalledMod[];
  installedById: ReadonlyMap<string, InstalledMod>;
  indexById: Map<string, ModEntry>;
  nowUnix?: number;
}

export function filterMods(mods: ModEntry[], opts: FilterModsOptions): ModEntry[] {
  const q = opts.query.trim().toLowerCase();
  const now = opts.nowUnix ?? Date.now() / 1000;
  const enabledMods = opts.compatibleOnly ? opts.installed.filter((m) => m.enabled) : [];
  const tagsLower = opts.selectedTags.map((t) => t.toLowerCase());

  const list = mods.filter((m) => {
    if (opts.view === "favorites" && !opts.favorites.has(m.id)) return false;
    if (opts.view === "fresh" && (m.updated_at ?? 0) <= now - WEEK_SECS) return false;
    if (opts.view === "recent" && (m.updated_at ?? 0) <= now - MONTH_SECS) return false;
    if (opts.view === "popular" && (m.downloads ?? 0) <= 0) return false;
    if (opts.view === "community" && !m.made_with_app) return false;

    if (opts.source !== "all" && m.source !== opts.source) return false;

    if (opts.installFilter !== "all") {
      const inst = opts.installedById.get(m.id);
      if (opts.installFilter === "installed" && !inst) return false;
      if (opts.installFilter === "not_installed" && inst) return false;
      if (opts.installFilter === "needs_update") {
        if (!inst?.marker || inst.marker.version === m.version) return false;
      }
    }

    if (opts.compatibleOnly && !isCompatibleWithEnabled(m, enabledMods, opts.indexById)) {
      return false;
    }

    if (tagsLower.length > 0) {
      const modCats = m.categories.map((c) => c.toLowerCase());
      if (!tagsLower.every((tag) => modCats.includes(tag))) return false;
    }

    if (q) {
      const matchesText =
        m.title.toLowerCase().includes(q) ||
        m.author.toLowerCase().includes(q) ||
        m.summary.toLowerCase().includes(q) ||
        m.categories.some((c) => c.toLowerCase().includes(q));
      if (!matchesText) return false;
    }

    return true;
  });

  const effectiveSort: SortMode =
    opts.view === "popular" ? "downloads" : opts.view === "recent" ? "updated" : opts.sort;

  const comparator = {
    updated: (a: ModEntry, b: ModEntry) => (b.updated_at ?? 0) - (a.updated_at ?? 0),
    name: (a: ModEntry, b: ModEntry) => a.title.localeCompare(b.title),
    downloads: (a: ModEntry, b: ModEntry) => (b.downloads ?? 0) - (a.downloads ?? 0),
  }[effectiveSort];

  return list.sort(comparator);
}

/** All categories sorted by frequency descending (alphabetical tie-breaker). */
export function sortedCategories(mods: ModEntry[]): string[] {
  const counts = new Map<string, number>();
  for (const m of mods) {
    for (const c of m.categories) {
      counts.set(c, (counts.get(c) ?? 0) + 1);
    }
  }
  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .map(([c]) => c);
}

export function hasActiveFilters(opts: {
  query: string;
  source: SourceFilter;
  view: BrowseViewMode;
  installFilter: InstallFilter;
  compatibleOnly: boolean;
  selectedTags: string[];
}): boolean {
  return (
    opts.query.trim().length > 0 ||
    opts.source !== "all" ||
    opts.view !== "all" ||
    opts.installFilter !== "all" ||
    opts.compatibleOnly ||
    opts.selectedTags.length > 0
  );
}
