// Fake backend for working on the UI in a normal browser. Not used in the app.
import type { InstalledMod, ModIndex, Settings, Status } from "./types";

let installed: InstalledMod[] = [];
let settings: Settings = {
  index_url: "",
  bmi_repo: "skyline69/balatro-mod-index",
  use_thunderstore: true,
};
let index: ModIndex | null = null;
let lovely: { installed: boolean; version?: string; launch_option?: string } = { installed: false };

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function mock<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  await wait(150);
  const r = (v: unknown) => v as T;
  switch (cmd) {
    case "status":
      return r({
        paths: { platform: "windows", game_dir: "C:/Steam/steamapps/common/Balatro", mods_dir: "C:/Users/you/AppData/Roaming/Balatro/Mods", proton: false },
        game_found: true,
        lovely,
        version: "0.1.0-dev",
      } satisfies Status);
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
      lovely = { installed: true, version: "v0.9.0", ...(location.hash === "#linux" ? { launch_option: 'WINEDLLOVERRIDES="version=n,b" %command%' } : {}) };
      return r(lovely);
    case "uninstall_lovely":
      lovely = { installed: false };
      return r(lovely);
    case "lovely_latest":
      return r("v0.9.0");
    default:
      return r(undefined);
  }
}
