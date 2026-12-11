// Fake backend for working on the UI in a normal browser. Not used in the app.
import type {
  DiagnosticIssue,
  DiagnosticReport,
  FolderTarget,
  InstalledMod,
  ModIndex,
  RestoreOptions,
  RestoreReport,
  Settings,
  SnapshotExportResult,
  SnapshotPreview,
  Status,
} from "./types";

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
    case "bulk_set_enabled": {
      const folders = [...new Set((args.folders as string[]) ?? [])];
      const enabled = args.enabled as boolean;
      const succeeded: string[] = [];
      const failed: { folder: string; error: string }[] = [];
      for (const folder of folders) {
        if (installed.some((i) => i.folder === folder)) {
          installed = installed.map((i) => (i.folder === folder ? { ...i, enabled } : i));
          succeeded.push(folder);
        } else {
          failed.push({ folder, error: `${folder} isn't a mod folder` });
        }
      }
      return r({ succeeded, failed });
    }
    case "bulk_uninstall": {
      const folders = [...new Set((args.folders as string[]) ?? [])];
      const succeeded: string[] = [];
      const failed: { folder: string; error: string }[] = [];
      for (const folder of folders) {
        if (installed.some((i) => i.folder === folder)) {
          installed = installed.filter((i) => i.folder !== folder);
          succeeded.push(folder);
        } else {
          failed.push({ folder, error: `${folder} isn't a mod folder` });
        }
      }
      return r({ succeeded, failed });
    }
    case "open_folder": {
      const target = args.target as FolderTarget | undefined;
      if (target?.kind === "mod" && !installed.some((i) => i.folder === target.folder)) {
        throw `${target.folder} isn't an installed mod folder`;
      }
      return r(undefined);
    }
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
    case "pack_from_folders": {
      const wanted = new Set((args.folders as string[]) ?? []);
      const picked = installed.filter((i) => wanted.has(i.folder));
      return r({
        pack: {
          name: String(args.name ?? ""),
          description: "",
          author: "",
          created_at: Math.floor(Date.now() / 1000),
          mods: picked
            .filter((i) => i.marker)
            .map((i) => ({ id: i.marker!.id, title: i.marker!.title, version: i.marker!.version })),
        },
        skipped: picked.filter((i) => !i.marker).map((i) => i.folder),
      });
    }
    case "pack_code":
      return r("BMM1-" + btoa(JSON.stringify(args.pack)).slice(0, 60));
    case "pack_parse":
      return r({ name: "Friend's pack", description: "jokers galore", author: "pal", created_at: 0, mods: (index?.mods ?? []).slice(0, 5).map((m) => ({ id: m.id, title: m.title })) });
    case "pack_install":
      await wait(500);
      return r({ installed: ["a", "b"], missing: [], not_found: [], turned_off: ["Old"] });
    case "backups_list":
      return r([{ file: "1.zip", created_at: Date.now() / 1000 - 3600, label: "before installing Cryptid", size: 40960 }, { file: "2.zip", created_at: Date.now() / 1000 - 86400, label: "made by hand", size: 39000 }]);
    case "setup_backup_export": {
      const includeSaves = Boolean(args.includeSaves);
      const now = Math.floor(Date.now() / 1000);
      const filename = "balatro-setup-dev.bmmbackup";
      return r({
        path: `C:/Users/you/Downloads/${filename}`,
        filename,
        created_at: now,
        size_bytes: includeSaves ? 184320 : 12288,
        mod_count: installed.length,
        config_count: 2,
        modpack_count: packs.length,
        profile_count: profiles.length,
        includes_saves: includeSaves,
      } satisfies SnapshotExportResult);
    }
    case "setup_backup_inspect": {
      const dataB64 = String(args.dataB64 ?? "");
      if (!dataB64) throw "backup file is empty";
      const approxBytes = Math.floor((dataB64.length * 3) / 4);
      return r({
        created_at: Math.floor(Date.now() / 1000) - 7200,
        active_profile: active,
        total_mods: Math.max(3, installed.length + 2),
        enabled_mods: Math.max(2, installed.filter((m) => m.enabled).length + 1),
        already_installed_mods: installed.length,
        missing_installable_mods: ["Cryptid", "Handy"],
        unlisted_mods: ["CustomLocalMod"],
        config_count: 2,
        modpack_count: Math.max(1, packs.length),
        profile_count: profiles.length,
        favorites_count: Math.max(2, settings.favorites.length),
        has_saves: true,
        archive_bytes: approxBytes,
      } satisfies SnapshotPreview);
    }
    case "setup_backup_restore": {
      await wait(400);
      const opts = (args.options ?? {}) as RestoreOptions;
      return r({
        mods_installed: opts.install_missing_mods ? ["Cryptid", "Handy"] : [],
        mods_failed: [],
        states_applied: opts.restore_enabled_states ? Math.max(2, installed.length) : 0,
        configs_restored: opts.restore_configs ? 2 : 0,
        modpacks_restored: opts.restore_modpacks ? 1 : 0,
        profiles_restored: opts.restore_profiles ? profiles.length : 0,
        saves_restored: Boolean(opts.restore_saves),
        settings_restored: Boolean(opts.restore_settings),
        safety_backup_created: Boolean(opts.restore_saves),
        warnings: opts.install_missing_mods
          ? ["skipped unlisted mod 'CustomLocalMod' (not in mod index; install manually)"]
          : [],
      } satisfies RestoreReport);
    }
    case "profiles_list":
      return r({ profiles, active });
    case "profile_create":
      profiles.push({ name: args.name, enabled: installed.map((i) => i.folder), created_at: 2 });
      active = String(args.name);
      return r(undefined);
    case "profile_switch":
      active = String(args.name);
      return r(["Old"]);
    case "last_crash":
      return r(location.hash === "#crash" ? { log_file: "x", time: 5, excerpt: 'ERROR - Oops! The game crashed\n[SMODS Cryptid "items/joker.lua"]:12: attempt to index nil', suspects: installed.slice(0, 1).map((i) => i.folder) } : null);
    case "mod_changelog":
      return r({
        repo: "MathIsFun0/Cryptid",
        source: "release_notes",
        installed_version: "0.5.0",
        latest_version: "0.5.2",
        url: "https://github.com/MathIsFun0/Cryptid/releases",
        notes: [
          {
            title: "Cryptid 0.5.2",
            body: "- new **jokers**\n- fixed a crash when selling a negative joker",
            published_at: Math.floor(Date.now() / 1000) - 86400,
            url: "https://github.com/MathIsFun0/Cryptid/releases/tag/v0.5.2",
            version: "v0.5.2",
          },
          {
            title: "Cryptid 0.5.1",
            body: "balance tweaks for the earlier jokers",
            published_at: Math.floor(Date.now() / 1000) - 86400 * 9,
            url: "https://github.com/MathIsFun0/Cryptid/releases/tag/v0.5.1",
            version: "v0.5.1",
          },
        ],
      });
    case "mod_config_get":
      return r({ mod_id: "x", is_default: false, config: { type: "table", value: [
        { key: "enabled_jokers", value: { type: "bool", value: true } },
        { key: "speed", value: { type: "number", value: 2 } },
        { key: "nickname", value: { type: "string", value: "jimbo" } },
        { key: "extras", value: { type: "table", value: [{ key: "show_badges", value: { type: "bool", value: false } }] } },
      ] } });
    case "clean_duplicate_lovely":
      return r(lovely);
    case "run_diagnostics": {
      const issues: DiagnosticIssue[] = [];
      const latest = typeof args.lovelyLatest === "string" ? args.lovelyLatest : null;
      if (!lovely.installed) {
        issues.push({
          id: "lovely:missing",
          severity: "error",
          kind: "lovely_missing",
          title: "lovely injector is not installed",
          detail: "mods won't load without lovely. install it into your Balatro folder to enable modding.",
          fix: { kind: "install_lovely" },
        });
      } else if (lovely.version && latest && lovely.version !== latest) {
        issues.push({
          id: "lovely:outdated",
          severity: "warning",
          kind: "lovely_outdated",
          title: `lovely is outdated (${lovely.version} → ${latest})`,
          detail: `lovely ${latest} is available (you have ${lovely.version}).`,
          fix: { kind: "install_lovely" },
        });
      }

      const normStr = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, "");
      const enabledMods = installed.filter((m) => m.enabled);
      const smodsId = "bmi:Steamodded@smods";
      const isSmods = (m: InstalledMod) =>
        m.marker?.id === smodsId ||
        m.folder.toLowerCase().startsWith("smods") ||
        m.folder.toLowerCase().startsWith("steamodded");

      const smodsEnabled = enabledMods.some(isSmods);
      const smodsDisabled = installed.find((m) => !m.enabled && isSmods(m));
      const needsSmods = enabledMods.filter((m) => {
        if (isSmods(m)) return false;
        const entry = m.marker && index?.mods.find((x) => x.id === m.marker!.id);
        return !entry || entry.requires.includes(smodsId);
      });

      if (needsSmods.length > 0 && !smodsEnabled) {
        if (smodsDisabled) {
          issues.push({
            id: "steamodded:disabled",
            severity: "error",
            kind: "steamodded_disabled",
            title: "steamodded is disabled",
            detail: `${needsSmods.length} enabled mod${needsSmods.length === 1 ? "" : "s"} need steamodded, but ${smodsDisabled.folder} is turned off.`,
            mod_folder: smodsDisabled.folder,
            mod_title: smodsDisabled.marker?.title ?? smodsDisabled.folder,
            fix: { kind: "enable_mod", folder: smodsDisabled.folder, title: smodsDisabled.marker?.title ?? smodsDisabled.folder },
          });
        } else {
          issues.push({
            id: "steamodded:missing",
            severity: "error",
            kind: "steamodded_missing",
            title: "steamodded is not installed",
            detail: `${needsSmods.length} enabled mod${needsSmods.length === 1 ? "" : "s"} need steamodded, which isn't installed yet.`,
            fix: { kind: "install_mod", id: smodsId, title: "Steamodded" },
          });
        }
      }

      for (const m of enabledMods) {
        const entry = m.marker && index?.mods.find((x) => x.id === m.marker!.id);
        if (!entry) continue;
        for (const reqId of entry.requires) {
          if (reqId === smodsId) continue;
          const reqEntry = index?.mods.find((x) => x.id === reqId);
          if (!reqEntry) continue;
          const depInstalled = installed.find((i) => i.marker?.id === reqId);
          if (depInstalled && !depInstalled.enabled) {
            issues.push({
              id: `dep:disabled:${m.folder}:${depInstalled.folder}`,
              severity: "error",
              kind: "disabled_dependency",
              title: `${entry.title} needs ${reqEntry.title}, which is disabled`,
              detail: `${entry.title} depends on ${reqEntry.title}, but ${depInstalled.folder} is turned off.`,
              mod_folder: m.folder,
              mod_title: entry.title,
              fix: { kind: "enable_mod", folder: depInstalled.folder, title: reqEntry.title },
            });
          } else if (!depInstalled) {
            issues.push({
              id: `dep:missing:${m.folder}:${reqId}`,
              severity: "error",
              kind: "missing_dependency",
              title: `${entry.title} is missing dependency ${reqEntry.title}`,
              detail: `${entry.title} requires ${reqEntry.title}, which isn't installed yet.`,
              mod_folder: m.folder,
              mod_title: entry.title,
              fix: { kind: "install_mod", id: reqEntry.id, title: reqEntry.title },
            });
          }
        }
        if (m.marker && entry.version && entry.version !== m.marker.version) {
          issues.push({
            id: `outdated:${m.folder}`,
            severity: entry.id === smodsId ? "warning" : "info",
            kind: "outdated_mod",
            title: `${entry.title} update available`,
            detail: `installed ${m.marker.version} → ${entry.version} is available.`,
            mod_folder: m.folder,
            mod_title: entry.title,
            fix: { kind: "install_mod", id: entry.id, title: entry.title },
          });
        }
      }

      for (let i = 0; i < enabledMods.length; i++) {
        for (let j = i + 1; j < enabledMods.length; j++) {
          const a = enabledMods[i];
          const b = enabledMods[j];
          const ea = a.marker && index?.mods.find((x) => x.id === a.marker!.id);
          const eb = b.marker && index?.mods.find((x) => x.id === b.marker!.id);
          const aNames = new Set([normStr(a.folder), normStr(a.marker?.title ?? "")]);
          const bNames = new Set([normStr(b.folder), normStr(b.marker?.title ?? "")]);
          const clash =
            (ea?.conflicts ?? []).some((c) => bNames.has(normStr(c))) ||
            (eb?.conflicts ?? []).some((c) => aNames.has(normStr(c)));
          if (clash) {
            const aTitle = a.marker?.title ?? a.folder;
            const bTitle = b.marker?.title ?? b.folder;
            issues.push({
              id: `conflict:${a.folder}:${b.folder}`,
              severity: "error",
              kind: "conflict",
              title: `${aTitle} conflicts with ${bTitle}`,
              detail: `${aTitle} and ${bTitle} are both enabled, but they're marked as incompatible.`,
              mod_folder: a.folder,
              mod_title: aTitle,
              fix: { kind: "disable_mod", folder: b.folder, title: bTitle },
            });
          }
        }
      }

      const rank = { error: 0, warning: 1, info: 2 };
      issues.sort((a, b) => rank[a.severity] - rank[b.severity]);
      return r({
        checked_at: Math.floor(Date.now() / 1000),
        summary: {
          errors: issues.filter((i) => i.severity === "error").length,
          warnings: issues.filter((i) => i.severity === "warning").length,
          info: issues.filter((i) => i.severity === "info").length,
          mods_checked: installed.length,
          enabled_count: enabledMods.length,
        },
        issues,
      } satisfies DiagnosticReport);
    }
    default:
      return r(undefined);
  }
}
