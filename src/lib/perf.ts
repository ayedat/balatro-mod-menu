// Which mods tend to make Balatro lag, and the mods that help.
import type { InstalledMod, ModEntry } from "./types";

export const HANDY_ID = "bmi:SleepyG11@HandyBalatro";
export const STOPGAP_ID = "builtin:stopgap";
export const CRYPTID_ID = "builtin:cryptid";

/** Steamodded ids of the big content mods that slow late runs down. */
const HEAVY_MOD_IDS = new Set(["cryptid", "entr", "jen", "jensalmanac", "jenlib"]);
const HEAVY_REQUIRES = new Set([CRYPTID_ID, "builtin:entropy"]);
/** For hand-installed mods we only have a folder name. */
const HEAVY_FOLDER = /^(cryptid|entropy|jen'?s ?almanac)$/i;

export function isHeavy(m: ModEntry): boolean {
  if (m.mod_ids?.some((id) => HEAVY_MOD_IDS.has(id.toLowerCase()))) return true;
  if (m.requires.some((r) => HEAVY_REQUIRES.has(r))) return true;
  return !!m.deps?.some((d) => /^\s*cryptid\b/i.test(d));
}

/** Why a mod is tagged heavy, for tooltips. */
export function heavyReason(m: ModEntry): string {
  if (m.mod_ids?.some((id) => HEAVY_MOD_IDS.has(id.toLowerCase())))
    return "Big content mod. Late runs can lag and save files get huge.";
  return "Needs a big content mod (like Cryptid), so late runs can lag.";
}

/** Titles of enabled mods that are heavy. */
export function heavyEnabled(installed: InstalledMod[], byId: Map<string, ModEntry>): string[] {
  const out: string[] = [];
  for (const i of installed) {
    if (!i.enabled) continue;
    const entry = i.marker ? byId.get(i.marker.id) : undefined;
    if (entry ? isHeavy(entry) : HEAVY_FOLDER.test(i.folder)) out.push(entry?.title ?? i.marker?.title ?? i.folder);
  }
  return out;
}
