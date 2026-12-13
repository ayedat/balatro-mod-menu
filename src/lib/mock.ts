// Fake backend for working on the UI in a normal browser. Not used in the app.
import { PREVIEW_ATLASES, renderAtlasPreview } from "./cards";
import { artKind, artSize, consumableFromTemplate, jokerFromTemplate, normaliseCreatorMod, previewBuild, previewItemLines, renderJokerArt } from "./creator";
import { applyCodePreview, roughLuaCheck } from "./code-preview";
import type {
  CodeSlot,
  ItemCode,
  Backup,
  Crash,
  BootstrapData,
  CreatorMod,
  DiagnosticIssue,
  DiagnosticReport,
  FolderTarget,
  InstalledMod,
  ModEntry,
  ModIndex,
  Modpack,
  Profile,
  RestoreOptions,
  RestoreReport,
  Settings,
  SnapshotExportResult,
  SnapshotPreview,
  PerfStatus,
  Status,
  TestPlan,
} from "./types";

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
const perfTweaks = [
  { id: "game_speed", label: "Game speed 4x", detail: "The fastest speed in the normal options menu.", recommended: true },
  { id: "crt", label: "CRT effect off", detail: "The screen-curve shader is the heaviest effect, and turning it to 0% also turns off bloom.", recommended: true },
  { id: "shadows", label: "Shadows off", detail: "Skips drawing a shadow under every card.", recommended: true },
  { id: "screenshake", label: "Screen shake off", detail: "No shaking on big scores.", recommended: true },
  { id: "reduced_motion", label: "Reduced motion on", detail: "Calms down the wobbly background and card motion.", recommended: false },
  { id: "pixel_smoothing", label: "Pixel art smoothing off", detail: "Loads the smaller card textures, which saves video memory on weak GPUs. Cards look more pixelated.", recommended: false },
];
let perfDone = new Set<string>();
let amuletAnims = false;
const makePerf = (): PerfStatus => ({
  settings_found: true,
  error: null,
  tweaks: perfTweaks.map((t) => ({ ...t, available: true, done: perfDone.has(t.id) })),
  can_undo: perfDone.size > 0,
  amulet_skip_anims: installed.some((i) => /talisman|amulet/i.test(i.folder)) ? amuletAnims : null,
  game_running: location.hash === "#running",
});
let lovely: { installed: boolean; version?: string; launch_option?: string } = { installed: false };

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

let creatorMods: CreatorMod[] = [];
let creatorReady = false;
const creatorArt = new Map<string, string>();
const creatorSounds = new Map<string, string>();
const atlasCache = new Map<string, string>();
let lastTestPlan: TestPlan | null = null;
// e2e tests read what the Test in game dialog sent.
if (typeof window !== "undefined") {
  (window as unknown as { __bmmLastTestPlan: () => TestPlan | null }).__bmmLastTestPlan = () => lastTestPlan;
}
const creatorInstalls = new Map<string, { folder: string; hash: string }>();

function creatorArtKey(id: string, key: string): string {
  return `${id}/${key}`;
}

function pngSize(b64: string): { width: number; height: number } | null {
  let bytes: Uint8Array;
  try {
    const bin = atob(b64);
    bytes = Uint8Array.from(bin, (ch) => ch.charCodeAt(0));
  } catch {
    return null;
  }
  if (bytes.length < 24) return null;
  const width = ((bytes[16] << 24) | (bytes[17] << 16) | (bytes[18] << 8) | bytes[19]) >>> 0;
  const height = ((bytes[20] << 24) | (bytes[21] << 16) | (bytes[22] << 8) | bytes[23]) >>> 0;
  return { width, height };
}

function expectPng(label: string, b64: string, width: number, height: number) {
  const size = pngSize(b64);
  if (!size || size.width !== width || size.height !== height) throw `${label}: expected ${width}x${height}`;
}

function seedCreator() {
  if (creatorReady) return;
  creatorReady = true;
  const taken = new Set<string>();
  const flush = jokerFromTemplate("flush_fan", taken);
  if (flush) taken.add(flush.key);
  const snow = jokerFromTemplate("snowball", taken);
  if (snow) {
    snow.rarity = "mythic";
    taken.add(snow.key);
  }
  const gild = consumableFromTemplate("gild", taken);
  if (gild) taken.add(gild.key);
  const spark = consumableFromTemplate("windfall", taken);
  if (spark) {
    spark.name = "Spark";
    spark.key = "spark";
    spark.set = "rune";
    taken.add(spark.key);
  }
  const jokers = [flush, snow].flatMap((joker) => (joker ? [joker] : []));
  const consumables = [gild, spark].flatMap((card) => (card ? [card] : []));
  const now = Math.floor(Date.now() / 1000);
  for (const item of [...jokers, ...consumables]) {
    try {
      const url = renderJokerArt(142, 190, null, 0, 0, item.placeholder);
      creatorArt.set(creatorArtKey("sample_jokers", item.key), url);
      item.has_art = true;
    } catch {
      item.has_art = false;
    }
  }
  creatorMods = [
    {
      id: "sample_jokers",
      name: "Sample Jokers",
      author: "you",
      description: "A scaling joker, a custom rarity, a card type, and a couple of cards.",
      version: "1.0.0",
      prefix: "samplejk",
      badge_colour: "E5484D",
      rarities: [{ key: "mythic", name: "Mythic", badge_colour: "8A2BE2", weight: 0.02 }],
      consumable_types: [{ key: "rune", name: "Rune", primary_colour: "2F6FED", secondary_colour: "C9D8FF", shop_rate: 2 }],
      jokers,
      consumables,
      decks: [],
      vouchers: [],
      challenges: [],
      tags: [],
      blinds: [],
      boosters: [],
      enhancements: [],
      seals: [],
      editions: [],
      suits: [],
      ranks: [],
      sounds: [],
      textures: [],
      created_at: now - 86400,
      updated_at: now - 3600,
    },
  ];
}

function artBearing(mod: CreatorMod) {
  return [
    ...mod.jokers,
    ...(mod.consumables ?? []),
    ...(mod.decks ?? []),
    ...(mod.vouchers ?? []),
    ...(mod.tags ?? []),
    ...(mod.blinds ?? []),
    ...(mod.boosters ?? []),
    ...(mod.enhancements ?? []),
    ...(mod.seals ?? []),
    ...(mod.textures ?? []),
  ];
}

function creatorStamp(mod: CreatorMod): string {
  const { created_at: _created, updated_at: _updated, ...rest } = mod;
  void _created;
  void _updated;
  const artStamp = [...artBearing(mod), ...(mod.suits ?? [])]
    .map((item) => {
      const img = creatorArt.get(creatorArtKey(mod.id, item.key)) ?? "";
      return `${item.key}:${img.length}:${img.slice(-32)}`;
    })
    .join("|");
  const soundStamp = (mod.sounds ?? [])
    .map((sound) => {
      const clip = creatorSounds.get(creatorArtKey(mod.id, sound.key)) ?? "";
      return `${sound.key}:${clip.length}`;
    })
    .join("|");
  return `${JSON.stringify(rest)}@${artStamp}@${soundStamp}`;
}

function creatorById(id: string): CreatorMod {
  seedCreator();
  const mod = creatorMods.find((item) => item.id === id);
  if (!mod) throw "id: no joker mod with that id";
  return mod;
}

function creatorItemKeys(mod: CreatorMod | undefined): string[] {
  if (!mod) return [];
  return [...artBearing(mod), ...(mod.suits ?? [])].map((item) => item.key);
}

function soundKeys(mod: CreatorMod | undefined): string[] {
  if (!mod) return [];
  return (mod.sounds ?? []).map((sound) => sound.key);
}

function syncNamed(store: Map<string, string>, id: string, prevKeys: string[], nextKeys: string[]) {
  const removed = prevKeys.filter((key) => !nextKeys.includes(key));
  const added = nextKeys.filter((key) => !prevKeys.includes(key));
  if (removed.length === 1 && added.length === 1) {
    const from = creatorArtKey(id, removed[0]);
    const to = creatorArtKey(id, added[0]);
    const img = store.get(from);
    if (img && !store.has(to)) store.set(to, img);
    store.delete(from);
    return;
  }
  for (const key of removed) store.delete(creatorArtKey(id, key));
}

function syncCreatorArt(id: string, prevKeys: string[], nextKeys: string[]) {
  syncNamed(creatorArt, id, prevKeys, nextKeys);
}

function creatorFolder(mod: CreatorMod): string {
  const clean = mod.name.replace(/[<>:"/\\|?*\u0000-\u001f]/g, "").trim().replace(/[. ]+$/g, "");
  const base = clean || mod.id;
  const markerId = `bmm_${mod.id}`;
  const clash = installed.some((item) => item.folder === base && item.marker?.id !== markerId);
  return clash ? `${base}_${mod.id}` : base;
}

function rememberCreatorInstall(mod: CreatorMod, folder: string) {
  creatorInstalls.set(mod.id, { folder, hash: creatorStamp(mod) });
  const markerId = `bmm_${mod.id}`;
  installed = installed.filter((item) => item.marker?.id !== markerId && item.folder !== folder);
  installed.push({
    folder,
    path: `C:/Users/you/AppData/Roaming/Balatro/Mods/${folder}`,
    enabled: true,
    marker: {
      id: markerId,
      title: mod.name,
      version: mod.version,
      source: "builtin",
      installed_at: Math.floor(Date.now() / 1000),
    },
  });
}

function forgetCreatorInstall(id: string) {
  const rec = creatorInstalls.get(id);
  creatorInstalls.delete(id);
  const markerId = `bmm_${id}`;
  installed = installed.filter((item) => item.marker?.id !== markerId && item.folder !== rec?.folder);
}

function creatorStatusOf(mod: CreatorMod) {
  const rec = creatorInstalls.get(mod.id);
  if (!rec) return { installed: false, folder: null, outdated: false };
  return { installed: true, folder: rec.folder, outdated: rec.hash !== creatorStamp(mod) };
}

function saveCreatorMod(input: CreatorMod): CreatorMod {
  seedCreator();
  const prev = creatorMods.find((item) => item.id === input?.id);
  const saved = normaliseCreatorMod(input, creatorMods);
  syncCreatorArt(saved.id, creatorItemKeys(prev), creatorItemKeys(saved));
  syncNamed(creatorSounds, saved.id, soundKeys(prev), soundKeys(saved));
  for (const item of artBearing(saved)) {
    item.has_art = creatorArt.has(creatorArtKey(saved.id, item.key));
  }
  for (const suit of saved.suits ?? []) {
    suit.has_icon = creatorArt.has(creatorArtKey(saved.id, suit.key));
  }
  for (const sound of saved.sounds ?? []) {
    sound.has_file = creatorSounds.has(creatorArtKey(saved.id, sound.key));
  }
  creatorMods = [saved, ...creatorMods.filter((item) => item.id !== saved.id)];
  return saved;
}

export async function mock<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  await wait(150);
  const r = (v: unknown) => v as T;
  // #nogame: Balatro isn't found until a game folder is set (first-run guide testing).
  const gameFound = location.hash !== "#nogame" || !!settings.game_dir;
  const makeStatus = (): Status => ({
    paths: {
      platform: "windows",
      game_dir: gameFound ? (settings.game_dir ?? "C:/Steam/steamapps/common/Balatro") : null,
      mods_dir: "C:/Users/you/AppData/Roaming/Balatro/Mods",
      proton: false,
    },
    game_found: gameFound,
    lovely,
    version: "0.1.0-dev",
  });
  const makeCrash = (): Crash | null => {
    if (location.hash !== "#crash") return null;
    const m = installed.find((i) => !/^(smods|steamodded)/i.test(i.folder) && !/steamodded/i.test(i.marker?.title ?? ""));
    const folder = m?.folder ?? "Cryptid";
    return {
      log_file: "x",
      time: 5,
      excerpt:
        'ERROR - [G] Oops! The game crashed\n[SMODS Cryptid "items/joker.lua"]:12: attempt to index field \'ability\' (a nil value)\nStack Traceback\n===============\n(3) Lua method \'calculate\' at file \'items/joker.lua:12\' (from mod with id Cryptid)',
      suspects: [folder],
      message: "attempt to index field 'ability' (a nil value)",
      location: '[SMODS Cryptid "items/joker.lua"]:12',
      cause: { kind: "mod_bug" },
      culprits: [
        { folder, title: m?.marker?.title ?? folder, version: m?.marker?.version ?? "0.5.3", enabled: true, evidence: ["error", "stack"], creation: null },
      ],
      fixes: [
        { kind: "update", folder },
        { kind: "disable", folder },
      ],
      game_version: "1.0.1o-FULL",
      smods_version: "1.0.0~BETA-0711a",
      lovely_version: "0.7.1",
      failed_patches: [],
    };
  };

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
        // e2e tests turn these off so their fixed mod list stays exact
        if (localStorage.getItem("bmm.mock.noCreations") !== "1") index!.mods.push(...mockCreations());
      }
      return r(index);
    }
    case "get_description": {
      const m = index?.mods.find((m) => m.id === args.id);
      const text = m?.description ?? m?.summary ?? "";
      // Sample screenshots and a badge, so the gallery has something to show.
      return r(
        `[![build](https://img.shields.io/badge/build-passing-green)](https://example.com)\n\n${text}\n\n` +
          "## Screenshots\n\n![Run with the new jokers](https://mock.shots/1.png)\n\n![Collection page](https://mock.shots/2.png)\n",
      );
    }
    case "mod_page": {
      const m = index?.mods.find((m) => m.id === args.id);
      await wait(400);
      const now = Math.floor(Date.now() / 1000);
      const gh = /github\.com\/([^/]+)\/([^/#?]+)/i.exec(m?.repo ?? "");
      const repoUrl = gh ? `https://github.com/${gh[1]}/${gh[2]}` : null;
      const latest = (m?.version ?? "1.0.0").replace(/^v/i, "");
      const versions = [latest, "1.3.0", "1.2.1", "1.2.0", "1.1.0", "1.0.0"].map((v, i) => ({
        version: /^\d/.test(v) ? `v${v}` : v,
        title: i === 0 ? "The big joker update" : undefined,
        published_at: now - 86400 * (i * 17 + 2),
        downloads: 4200 - i * 600,
        body:
          i % 2 === 0
            ? "### Added\n- 12 new jokers\n- a **Spectral** card that copies a seal\n\n### Fixed\n- crash when selling a negative joker"
            : "",
        url: repoUrl ? `${repoUrl}/releases/tag/v${v}` : undefined,
        prerelease: i === 1,
      }));
      return r({
        links: [
          ...(repoUrl ? [{ kind: "source", label: "Source code", url: repoUrl }] : []),
          ...(repoUrl ? [{ kind: "issues", label: "Report a bug", url: `${repoUrl}/issues` }] : []),
          ...(repoUrl ? [{ kind: "releases", label: "Releases", url: `${repoUrl}/releases` }] : []),
          ...(m?.source === "bmi"
            ? [{ kind: "index", label: "Mod index entry", url: `https://github.com/skyline69/balatro-mod-index/tree/main/mods/${m.id.slice(4)}` }]
            : []),
          { kind: "download", label: "Direct download", url: m?.download_url ?? "https://example.com" },
        ],
        stats: repoUrl
          ? { repo: `${gh![1]}/${gh![2]}`, stars: 1234, forks: 56, open_issues: 7, license: "GPL-3.0", topics: ["balatro"], archived: false, pushed_at: now - 3600 * 5 }
          : undefined,
        versions,
        versions_source: "github_releases",
        versions_url: repoUrl ? `${repoUrl}/releases` : undefined,
        changelog: {
          markdown:
            "# Changelog\n\n## 1.3.0\n- new deck: **Gambler's Deck**\n- rebalanced Blueprint copies\n\n## 1.2.1\n- fixed the shop softlock\n\n## 1.2.0\n- first Thunderstore release",
          url: repoUrl ? `${repoUrl}/blob/HEAD/CHANGELOG.md` : undefined,
        },
        readme: repoUrl
          ? {
              markdown:
                "# " + (m?.title ?? "Mod") + "\n\nThe full README from GitHub.\n\n![Settings menu](docs/settings.png)\n\n## Install\n1. Get Steamodded\n2. Drop the folder in Mods",
              url: `${repoUrl}/blob/HEAD/README.md`,
              base: { raw: `https://mock.shots/raw/`, web: `${repoUrl}/blob/HEAD/` },
            }
          : undefined,
        notices: [],
      });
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
    case "conflicts_before_install":
    {
      const other = installed.find((i) => !/^(smods|steamodded)/i.test(i.folder) && i.marker?.id !== args.id);
      return r(location.hash === "#clash" && other ? [other.marker?.title ?? other.folder] : []);
    }
    case "perf_status":
      return r(makePerf());
    case "perf_apply":
      for (const id of args.ids as string[]) perfDone.add(id);
      return r(makePerf());
    case "perf_undo":
      perfDone = new Set();
      return r(makePerf());
    case "perf_set_amulet_anims":
      amuletAnims = !!args.skip;
      return r(makePerf());
    case "take_pending_deep_links":
      return r([]);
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
    case "clean_duplicate_lovely":
      return r({ ...lovely });
    case "run_diagnostics": {
      const issues: DiagnosticIssue[] = [];
      const latest = typeof args.lovelyLatest === "string" ? args.lovelyLatest : null;
      if (!lovely.installed) {
        issues.push({
          id: "lovely:missing",
          severity: "error",
          kind: "lovely_missing",
          title: "Lovely injector is not installed",
          detail: "Mods won't load without Lovely. Install it into your Balatro folder to enable modding.",
          fix: { kind: "install_lovely" },
        });
      } else if (lovely.version && latest && lovely.version !== latest) {
        issues.push({
          id: "lovely:outdated",
          severity: "warning",
          kind: "lovely_outdated",
          title: `Lovely is outdated (${lovely.version} → ${latest})`,
          detail: `Lovely ${latest} is available (you have ${lovely.version}).`,
          fix: { kind: "install_lovely" },
        });
      }
      const rank = { error: 0, warning: 1, info: 2 } as const;
      issues.sort((a, b) => rank[a.severity] - rank[b.severity]);
      const enabledMods = installed.filter((m) => m.enabled);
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
    case "creator_list": {
      seedCreator();
      const list = [...creatorMods].sort((a, b) => b.updated_at - a.updated_at);
      return r(structuredClone(list));
    }
    case "creator_save":
      return r(structuredClone(saveCreatorMod(args.mod as CreatorMod)));
    case "creator_delete": {
      const id = String(args.id ?? "");
      creatorById(id);
      forgetCreatorInstall(id);
      for (const key of [...creatorArt.keys()]) {
        if (key.startsWith(`${id}/`)) creatorArt.delete(key);
      }
      for (const key of [...creatorSounds.keys()]) {
        if (key.startsWith(`${id}/`)) creatorSounds.delete(key);
      }
      creatorMods = creatorMods.filter((item) => item.id !== id);
      return r(undefined);
    }
    case "creator_set_art": {
      const id = String(args.id ?? "");
      const jokerKey = String(args.jokerKey ?? "");
      const png1x = String(args.png1x ?? "")
        .replace(/^data:image\/[a-z0-9.+-]+;base64,/i, "")
        .replace(/\s/g, "");
      const png2x = String(args.png2x ?? "")
        .replace(/^data:image\/[a-z0-9.+-]+;base64,/i, "")
        .replace(/\s/g, "");
      const mod = creatorById(id);
      const kind = artKind(mod, jokerKey);
      if (!kind) throw "jokerKey: no item with that key";
      if (!png1x) throw "png1x: image data is empty";
      if (!png2x) throw "png2x: image data is empty";
      if (!/^[A-Za-z0-9+/=]+$/.test(png1x)) throw "png1x: expected base64 image data";
      if (!/^[A-Za-z0-9+/=]+$/.test(png2x)) throw "png2x: expected base64 image data";
      let size = artSize(kind);
      if (kind === "texture") {
        const patch = mod.textures?.find((entry) => entry.key === jokerKey);
        const atlas = PREVIEW_ATLASES.find((entry) => entry.key === patch?.atlas);
        if (!patch) throw "jokerKey: no item with that key";
        if (!atlas) throw "atlas: unknown atlas";
        size = { px: atlas.px, py: atlas.py };
      }
      expectPng("png1x", png1x, size.px, size.py);
      expectPng("png2x", png2x, size.px * 2, size.py * 2);
      creatorArt.set(creatorArtKey(id, jokerKey), `data:image/png;base64,${png2x}`);
      if (kind === "suit") {
        const suit = mod.suits?.find((entry) => entry.key === jokerKey);
        if (!suit) throw "jokerKey: no item with that key";
        suit.has_icon = true;
      } else {
        const item = artBearing(mod).find((entry) => entry.key === jokerKey);
        if (!item) throw "jokerKey: no item with that key";
        item.has_art = true;
      }
      mod.updated_at = Math.floor(Date.now() / 1000);
      return r(undefined);
    }
    case "creator_get_art": {
      seedCreator();
      return r(creatorArt.get(creatorArtKey(String(args.id ?? ""), String(args.jokerKey ?? ""))) ?? null);
    }
    case "creator_set_sound": {
      const id = String(args.id ?? "");
      const key = String(args.key ?? "");
      const ext = args.ext;
      if (ext !== "ogg" && ext !== "wav") throw "ext: expected ogg or wav";
      const mod = creatorById(id);
      const sound = mod.sounds?.find((entry) => entry.key === key);
      if (!sound) throw "key: no sound with that key";
      const data = String(args.data ?? "");
      const raw = data.replace(/^data:[^,]*,/i, "").replace(/\s/g, "");
      if (!raw) throw "data: sound data is empty";
      if (!/^[A-Za-z0-9+/=]+$/.test(raw)) throw "data: expected base64 audio";
      const pad = raw.endsWith("==") ? 2 : raw.endsWith("=") ? 1 : 0;
      const bytes = Math.floor((raw.length * 3) / 4) - pad;
      if (bytes > 20 * 1024 * 1024) throw "data: sound is larger than 20 MB";
      const mime = ext === "ogg" ? "audio/ogg" : "audio/wav";
      creatorSounds.set(creatorArtKey(id, key), data.startsWith("data:") ? data : `data:${mime};base64,${raw}`);
      sound.has_file = true;
      mod.updated_at = Math.floor(Date.now() / 1000);
      return r(undefined);
    }
    case "creator_get_sound": {
      seedCreator();
      return r(creatorSounds.get(creatorArtKey(String(args.id ?? ""), String(args.key ?? ""))) ?? null);
    }
    case "creator_list_atlases":
      return r(PREVIEW_ATLASES.map((atlas) => ({ ...atlas })));
    case "creator_atlas_image": {
      const key = String(args.key ?? "");
      const atlas = PREVIEW_ATLASES.find((entry) => entry.key === key);
      if (!atlas) throw "key: unknown atlas";
      let url = atlasCache.get(key);
      if (!url) {
        url = renderAtlasPreview(atlas);
        atlasCache.set(key, url);
      }
      return r(url);
    }
    case "creator_build":
      return r(previewBuild(args.mod as CreatorMod));
    case "creator_item_lua": {
      const mod = args.mod as CreatorMod;
      const list = String(args.list ?? "");
      const key = String(args.key ?? "");
      const lines = previewItemLines(mod, list, key);
      if (!lines) throw `no ${list} item with key ${key}`;
      const generated = lines.join("\n") + "\n";
      const item = ((mod as unknown as Record<string, { key: string; code?: ItemCode }[]>)[list] ?? []).find((x) => x.key === key);
      const current = applyCodePreview(lines, item?.code).join("\n") + "\n";
      return r({ generated, current });
    }
    case "creator_check_lua":
      return r(roughLuaCheck(String(args.code ?? ""), (args.slot as CodeSlot) ?? "chunk"));
    case "creator_install": {
      const mod = creatorById(String(args.id ?? ""));
      const folder = creatorFolder(mod);
      rememberCreatorInstall(mod, folder);
      return r({ folder });
    }
    case "creator_test_run": {
      const mod = creatorById(String(args.id ?? ""));
      const folder = creatorFolder(mod);
      rememberCreatorInstall(mod, folder);
      lastTestPlan = args.plan as TestPlan;
      return r({ folder });
    }
    case "creator_uninstall": {
      const id = String(args.id ?? "");
      creatorById(id);
      forgetCreatorInstall(id);
      return r(undefined);
    }
    case "creator_status":
      return r(creatorStatusOf(creatorById(String(args.id ?? ""))));
    case "creator_export": {
      const mod = creatorById(String(args.id ?? ""));
      const safe = mod.name.replace(/[^\w.-]+/g, "_") || mod.id;
      return r({ path: `C:/Users/you/Downloads/${safe}.zip` });
    }
    case "mod_config_get":
      return r({ mod_id: "x", is_default: false, config: { type: "table", value: [
        { key: "enabled_jokers", value: { type: "bool", value: true } },
        { key: "speed", value: { type: "number", value: 2 } },
        { key: "nickname", value: { type: "string", value: "jimbo" } },
        { key: "extras", value: { type: "table", value: [{ key: "show_badges", value: { type: "bool", value: false } }] } },
      ] } });
    case "share_status": {
      const id = args.id ? String(args.id) : null;
      return r({
        github_login: mockShare.github,
        device_flow: true,
        thunderstore_team: mockShare.team,
        shared: id ? (mockShare.shared[id] ?? null) : null,
      });
    }
    case "share_github_device_start":
      mockShare.polls = 0;
      return r({ device_code: "dev", user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device", expires_in: 900, interval: 5 });
    case "share_github_device_poll":
      if (++mockShare.polls < 2) return r({ status: "pending" });
      mockShare.github = "you";
      return r({ status: "done", login: "you" });
    case "share_github_token":
      mockShare.github = "you";
      return r({ github_login: "you", device_flow: true, thunderstore_team: mockShare.team, shared: null });
    case "share_github_sign_out":
      mockShare.github = null;
      return r(undefined);
    case "share_publish": {
      const req = args.req as { id: string; repo: string };
      await new Promise((ok) => setTimeout(ok, 900));
      const mod = creatorById(req.id);
      const created = !mockShare.shared[req.id]?.github_repo;
      const repo_url = `https://github.com/${mockShare.github}/${req.repo}`;
      mockShare.shared[req.id] = { ...mockShare.shared[req.id], github_repo: repo_url, github_version: mod.version };
      return r({ repo_url, release_url: `${repo_url}/releases/tag/v${mod.version}`, version: mod.version, created, unchanged: false });
    }
    case "share_thunderstore_sign_in":
      mockShare.team = String(args.team ?? "");
      return r({ github_login: mockShare.github, device_flow: true, thunderstore_team: mockShare.team, shared: null });
    case "share_thunderstore_sign_out":
      mockShare.team = null;
      return r(undefined);
    case "share_thunderstore_export": {
      const req = args.req as { name: string };
      return r({ path: `C:/Users/you/Downloads/${req.name}-1.0.0-thunderstore.zip` });
    }
    case "share_thunderstore_publish": {
      const req = args.req as { name: string };
      await new Promise((ok) => setTimeout(ok, 900));
      return r({ package_url: `https://thunderstore.io/c/balatro/p/${mockShare.team}/${req.name}/`, version: "1.0.0" });
    }
    case "share_remix": {
      seedCreator();
      const base = creatorMods[0];
      const copy = saveCreatorMod({ ...structuredClone(base), id: `${base.id}_remix`, name: `${base.name} (remix)` });
      return r(structuredClone(copy));
    }
    default:
      return r(undefined);
  }
}

const mockShare: {
  github: string | null;
  team: string | null;
  polls: number;
  shared: Record<string, { github_repo?: string; github_version?: string }>;
} = { github: null, team: null, polls: 0, shared: {} };

function mockCreations(): ModEntry[] {
  const now = Math.floor(Date.now() / 1000);
  const mk = (owner: string, repo: string, title: string, summary: string, ago: number): ModEntry => ({
    id: `gh:${owner}/${repo}`,
    source: "github",
    title,
    author: owner,
    summary,
    categories: ["Joker"],
    version: "v1.0.0",
    download_url: `https://github.com/${owner}/${repo}/releases/latest/download/${repo}.zip`,
    repo: `https://github.com/${owner}/${repo}`,
    folder_name: repo,
    updated_at: now - ago,
    requires: [],
    deps: ["Steamodded (>=1.0.0~BETA)"],
    made_with_app: true,
  });
  return [
    mk("jimbofan", "snowball-jokers", "Snowball Jokers", "Jokers that grow every round you don't reroll.", 3600 * 5),
    mk("pixelqueen", "royal-flush-pack", "Royal Flush Pack", "Three face-card jokers and a spectral card that gilds a hand.", 86400 * 2),
    mk("mult_enjoyer", "chip-stacker", "Chip Stacker", "One joker, one idea: every played 2 stacks +15 chips.", 86400 * 6),
  ];
}
