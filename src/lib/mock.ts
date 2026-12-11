// Fake backend for working on the UI in a normal browser. Not used in the app.
import type { Backup, BootstrapData, InstalledMod, ModIndex, Modpack, Profile, Settings, Status } from "./types";

let installed: InstalledMod[] = [];
let settings: Settings = {
  index_url: "",
  bmi_repo: "skyline69/balatro-mod-index",
  use_thunderstore: true,
  auto_update_mods: false,
  favorites: [],
};
let packs: Modpack[] = [];
let profiles: Profile[] = [{ name: "main", enabled: [], created_at: 1 }];
let active: string | null = "main";
let backups: Backup[] = [
  { file: "1.zip", created_at: Math.floor(Date.now() / 1000) - 3600, label: "before installing Cryptid", size: 40960 },
  { file: "2.zip", created_at: Math.floor(Date.now() / 1000) - 86400, label: "made by hand", size: 39000 },
];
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
        settings: structuredClone(settings),
        installed: structuredClone(installed),
        profiles: { profiles: structuredClone(profiles), active },
        crash: makeCrash(),
        cached_index: index ? structuredClone(index) : null,
        index_fresh: !!index,
      } satisfies BootstrapData);
    case "load_cached_index":
      return r(index ? structuredClone(index) : null);
    case "status":
      return r(makeStatus());
    case "get_settings":
      return r(structuredClone(settings));
    case "save_settings":
      settings = structuredClone(args.settings as Settings);
      return r(undefined);
    case "load_index": {
      if (!index || args.force) {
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
      return r(structuredClone(installed));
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
      return r({ installed: titles, missing: m.deps?.some((d) => d.startsWith("Nope")) ? ["Nope"] : [], conflicts: [], replaced: [] });
    }
    case "install_from_url": {
      const url = String(args.url).trim();
      if (!/^https:\/\//i.test(url)) throw "paste a full https:// link to a github repo or a .zip file";
      const name = url.replace(/\/+$/, "").split("/").pop()!.replace(/\.zip$/i, "");
      installed.push({ folder: name, path: "", enabled: true, marker: { id: `url:${url}`, title: name, version: "latest", source: "url", installed_at: 0 } });
      await wait(600);
      return r({ installed: [name], missing: [], conflicts: [], replaced: [] });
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
      return r({ ...lovely });
    case "uninstall_lovely":
      lovely = { installed: false };
      return r({ ...lovely });
    case "lovely_latest":
      return r("v0.9.0");
    case "packs_list":
      return r(structuredClone(packs));
    case "pack_save": {
      const pack = structuredClone(args.pack as Modpack);
      packs = [...packs.filter((p) => p.name !== pack.name), pack];
      return r(undefined);
    }
    case "pack_delete":
      packs = packs.filter((p) => p.name !== args.name);
      return r(undefined);
    case "pack_from_installed": {
      const onlyEnabled = Boolean(args.onlyEnabled);
      const list = installed.filter((i) => !onlyEnabled || i.enabled);
      return r({
        pack: {
          format: "balatro-mod-menu/modpack@1",
          name: String(args.name ?? ""),
          description: "",
          author: "",
          created_at: Math.floor(Date.now() / 1000),
          mods: list.filter((i) => i.marker).map((i) => ({ id: i.marker!.id, title: i.marker!.title, version: i.marker!.version })),
        },
        skipped: list.filter((i) => !i.marker).map((i) => i.folder),
      });
    }
    case "pack_code":
      return r("BMM1-" + btoa(JSON.stringify(args.pack)).slice(0, 60));
    case "pack_parse":
      return r({ name: "Friend's pack", description: "jokers galore", author: "pal", created_at: 0, mods: (index?.mods ?? []).slice(0, 5).map((m) => ({ id: m.id, title: m.title })) });
    case "pack_install":
      await wait(500);
      return r({ installed: ["a", "b"], missing: [], not_found: [], turned_off: ["Old"] });
    case "pack_export_file": {
      const pack = args.pack as Modpack;
      return r(`${pack.name || "modpack"}.bmmpack`);
    }
    case "backups_list":
      return r(structuredClone(backups));
    case "backup_now": {
      const b: Backup = {
        file: `${Math.floor(Date.now() / 1000)}_made-by-hand.zip`,
        created_at: Math.floor(Date.now() / 1000),
        label: "made by hand",
        size: 40960,
      };
      backups = [b, ...backups];
      return r(structuredClone(b));
    }
    case "profiles_list":
      return r({ profiles: structuredClone(profiles), active });
    case "profile_create": {
      const name = String(args.name ?? "").trim();
      if (!name) throw "give the profile a name";
      if (profiles.some((p) => p.name === name)) throw "there's already a profile with that name";
      const created: Profile = {
        name,
        enabled: installed.filter((i) => i.enabled).map((i) => i.folder),
        created_at: Math.floor(Date.now() / 1000),
      };
      profiles.push(created);
      active = name;
      return r(structuredClone(created));
    }
    case "profile_switch":
      active = String(args.name);
      return r(["Old"]);
    case "profile_delete":
      profiles = profiles.filter((p) => p.name !== args.name);
      if (active === args.name) active = null;
      return r(undefined);
    case "last_crash":
      return r(makeCrash());
    case "take_pending_deep_links":
      return r([]);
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
