// Fake backend for working on the UI in a normal browser. Not used in the app.
import type { BootstrapData, InstalledMod, ModIndex, Profile, Settings, Status } from "./types";

let installed: InstalledMod[] = [];
let settings: Settings = {
  index_url: "",
  bmi_repo: "skyline69/balatro-mod-index",
  use_thunderstore: true,
  auto_update_mods: false,
  favorites: [],
};
let packs: any[] = [];
let profiles: any[] = [{ name: "main", enabled: [], created_at: 1 }];
let active = "main";
let index: ModIndex | null = null;
let lovely: { installed: boolean; version?: string; launch_option?: string } = { installed: false };

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function mock<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  await wait(150);
  const r = (v: unknown) => v as T;
  const makeStatus = (): Status => ({
    paths: { platform: "windows", game_dir: "C:/Steam/steamapps/common/Balatro", mods_dir: "C:/Users/you/AppData/Roaming/Balatro/Mods", proton: false },
    game_found: true,
    lovely,
    version: "0.1.0-dev",
  });
  const makeCrash = () =>
    location.hash === "#crash"
      ? { log_file: "x", time: 5, excerpt: 'ERROR - Oops! The game crashed\n[SMODS Cryptid "items/joker.lua"]:12: attempt to index nil', suspects: installed.slice(0, 1).map((i) => i.folder) }
      : null;

  switch (cmd) {
    case "bootstrap":
      return r({
        status: makeStatus(),
        settings: { ...settings, favorites: [...settings.favorites] },
        installed: [...installed],
        profiles: { profiles: [...profiles], active },
        crash: makeCrash(),
        cached_index: index,
        index_fresh: !!index,
      } satisfies BootstrapData);
    case "load_cached_index":
      return r(index);
    case "status":
      return r(makeStatus());
    case "get_settings":
      return r(settings);
    case "save_settings":
      settings = args.settings as Settings;
      return r(undefined);
    case "load_index": {
      if (!index) {
        const res = await fetch("/dev-index.json");
        index = res.ok ? await res.json() : { generated_at: 0, mods: [] };
      }
      return r(index);
    }
    case "get_description": {
      const m = index?.mods.find((m) => m.id === args.id);
      return r(m?.description ?? m?.summary ?? "");
    }
    case "list_installed":
      return r(installed);
    case "install_mod": {
      const m = index?.mods.find((m) => m.id === args.id);
      if (!m) throw "unknown mod";
      const titles: string[] = [];
      for (const dep of m.requires) {
        const d = index?.mods.find((x) => x.id === dep);
        if (d && !installed.some((i) => i.marker?.id === d.id)) {
          installed.push({ folder: d.folder_name ?? d.title, path: "", enabled: true, marker: { id: d.id, title: d.title, version: d.version, source: d.source, installed_at: 0 } });
          titles.push(d.title);
        }
      }
      installed = installed.filter((i) => i.marker?.id !== m.id);
      installed.push({ folder: m.folder_name ?? m.title, path: "", enabled: true, marker: { id: m.id, title: m.title, version: m.version, source: m.source, installed_at: 0 } });
      titles.unshift(m.title);
      await wait(600);
      return r({ installed: titles, missing: m.deps?.some((d) => d.startsWith("Nope")) ? ["Nope"] : [] });
    }
    case "install_from_url": {
      const url = String(args.url);
      const name = url.replace(/\/+$/, "").split("/").pop()!.replace(/\.zip$/i, "");
      installed.push({ folder: name, path: "", enabled: true, marker: { id: `url:${url}`, title: name, version: "latest", source: "url", installed_at: 0 } });
      await wait(600);
      return r({ installed: [name], missing: [] });
    }
    case "set_enabled":
      installed = installed.map((i) => (i.folder === args.folder ? { ...i, enabled: args.enabled as boolean } : i));
      return r(undefined);
    case "uninstall":
      installed = installed.filter((i) => i.folder !== args.folder);
      return r(undefined);
    case "install_lovely":
      await wait(700);
      lovely = { installed: true, version: "v0.9.0", ...(location.hash === "#linux" ? { launch_option: 'WINEDLLOVERRIDES="winmm=n,b" %command%' } : {}) };
      return r(lovely);
    case "uninstall_lovely":
      lovely = { installed: false };
      return r(lovely);
    case "lovely_latest":
      return r("v0.9.0");
    case "packs_list":
      return r(packs);
    case "pack_save":
      packs = [...packs.filter((p) => p.name !== (args.pack as any).name), args.pack];
      return r(undefined);
    case "pack_delete":
      packs = packs.filter((p) => p.name !== args.name);
      return r(undefined);
    case "pack_from_installed":
      return r({
        pack: { name: args.name, description: "", author: "", created_at: Date.now() / 1000, mods: installed.filter((i) => i.marker).map((i) => ({ id: i.marker!.id, title: i.marker!.title, version: i.marker!.version })) },
        skipped: ["SomeHandMod"],
      });
    case "pack_code":
      return r("BMM1-" + btoa(JSON.stringify(args.pack)).slice(0, 60));
    case "pack_parse":
      return r({ name: "Friend's pack", description: "jokers galore", author: "pal", created_at: 0, mods: (index?.mods ?? []).slice(0, 5).map((m) => ({ id: m.id, title: m.title })) });
    case "pack_install":
      await wait(500);
      return r({ installed: ["a", "b"], missing: [], not_found: [], turned_off: ["Old"] });
    case "backups_list":
      return r([{ file: "1.zip", created_at: Date.now() / 1000 - 3600, label: "before installing Cryptid", size: 40960 }, { file: "2.zip", created_at: Date.now() / 1000 - 86400, label: "made by hand", size: 39000 }]);
    case "profiles_list":
      return r({ profiles, active });
    case "profile_create": {
      const p: Profile = { name: String(args.name), enabled: installed.map((i) => i.folder), created_at: Math.floor(Date.now() / 1000) };
      profiles.push(p);
      active = p.name;
      return r(p);
    }
    case "profile_switch":
      active = String(args.name);
      return r(["Old"]);
    case "last_crash":
      return r(makeCrash());
    case "mod_config_get":
      return r({ mod_id: "x", is_default: false, config: { type: "table", value: [
        { key: "enabled_jokers", value: { type: "bool", value: true } },
        { key: "speed", value: { type: "number", value: 2 } },
        { key: "nickname", value: { type: "string", value: "jimbo" } },
        { key: "extras", value: { type: "table", value: [{ key: "show_badges", value: { type: "bool", value: false } }] } },
      ] } });
    default:
      return r(undefined);
  }
}
