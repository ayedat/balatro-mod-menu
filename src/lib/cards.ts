// Round 3 cards and assets (suits, ranks, sounds, music, texture patches).
//
// Checked against Steamodded `main` on 2026-12-12:
// - `src/game_object.lua` `SMODS.Suit`: required `key`, `card_key`, `pos`,
//   `ui_pos`. `lc_colour` / `hc_colour` strings are passed through `HEX` in
//   `process_loc_text`. `loc_txt` fills `suits_singular` / `suits_plural`.
//   `lc_atlas`, `hc_atlas`, `lc_ui_atlas`, `hc_ui_atlas` are prefixed unless
//   `prefix_config.atlas` is false (`SMODS.add_prefixes`). No class prefix,
//   so a mod suit key becomes `<prefix>_<key>`. `in_pool` is a function;
//   `SMODS.add_to_pool` (`src/utils.lua`) calls it and otherwise returns true.
// - `SMODS.Rank`: required `key`, `pos`, `nominal`. `shorthand`, `face`,
//   `face_nominal`, `straight_edge`, `next` (a list of rank keys, not
//   auto-prefixed). `card_key` is prefixed by default. `sort_nominal` is
//   `nominal + (face_nominal or 0)`. Vanilla faces share nominal 10 and
//   step `face_nominal` by 0.1 (Jack 0.1 … Ace 0.4). `next` on 10 is
//   `Jack`, Jack is `Queen`.
// - `src/overrides.lua` `get_straight` walks `rank.next`, and stops on
//   `straight_edge` unless the straight wraps. A rank can sit between Jack
//   and Queen by pointing Jack's `next` at it and its `next` at Queen.
//   That is why the Knight template comes after Jack, not after 10.
//   `SMODS.Rank:take_ownership(key, obj, silent)` copies fields onto the
//   existing rank (`GameObject:take_ownership`).
// - `SMODS.Sound`: required `key`, `path` (`assets/sounds/<path>`). `replace`
//   is a vanilla sound code (or `{ key, times, args }`). `pitch` and
//   `volume` are sent with the source. `select_music_track` must exist only
//   when the registered key contains `music` (the assert in `register`).
//   The track with the highest returned number plays (`get_current_music`).
// - `SMODS.Atlas`: required `key`, `path`, `px`, `py`. `prefix_config = { key = false }`
//   keeps a vanilla atlas key (`SMODS.add_prefixes`). `inject` reads
//   `assets/<scale>x/<path>`.
// - `lovely/playing_card.toml`: `initial_deck.suits` / `ranks` are compared
//   to `v.suit` / `v.value` (the registered keys). `in_pool` for the
//   starting deck is called with `{ initial_deck = true, suit, rank }`.
//   `src/utils.lua` reads `G.STATES.SHOP`, `G.STATES.TAROT_PACK`,
//   `G.STATES.SPECTRAL_PACK`, `G.STATES.SMODS_BOOSTER_OPENED`, and
//   `G.STATES.HAND_PLAYED`. Boss music also checks the vanilla
//   `G.GAME.blind.boss`. Menu and the other pack states are the vanilla
//   `G.STATES` names (`MENU`, `PLANET_PACK`, `STANDARD_PACK`, `BUFFOON_PACK`,
//   `SELECTING_HAND`, `DRAW_TO_HAND`).
//
// Sound codes `card1`, `tarot1`, `tarot2` appear in `playing_card.toml` /
// the Strength takeover. `foil1`, `holo1`, `polychrome1`, `negative` are the
// edition sounds in `game_object.lua`. The rest of the replace list is the
// hard-coded vanilla set the spec asks for (`chips1`, `multhit1`, `coin1`,
// `button`, …), typed by hand, not read out of the game.
//
// Preview atlases below are a numbered grid for the browser mock and a
// cell-size guess for the lua preview. They are not Balatro's textures.
// The installed mod measures the player's own atlas.

import type {
  AtlasInfo,
  CreatorMod,
  CustomRank,
  CustomSuit,
  MusicWhen,
  SoundAsset,
  TexturePatch,
} from "./types";
import { rankObjectKey } from "./vanillaItems";

const ID_RE = /^[a-z0-9_]{1,32}$/;
const ATLAS_RE = /^[A-Za-z0-9_]{1,64}$/;

const VANILLA_SUITS = ["Spades", "Hearts", "Clubs", "Diamonds"] as const;

/** Hard-coded vanilla sound codes for the replace picker. */
export const VANILLA_SOUNDS: { id: string; label: string }[] = [
  { id: "chips1", label: "Chips 1" },
  { id: "chips2", label: "Chips 2" },
  { id: "multhit1", label: "Mult hit 1" },
  { id: "multhit2", label: "Mult hit 2" },
  { id: "card1", label: "Card" },
  { id: "cardSlide1", label: "Card slide" },
  { id: "coin1", label: "Coin 1" },
  { id: "coin2", label: "Coin 2" },
  { id: "button", label: "Button" },
  { id: "cancel", label: "Cancel" },
  { id: "generic1", label: "Generic" },
  { id: "highlight1", label: "Highlight" },
  { id: "tarot1", label: "Tarot 1" },
  { id: "tarot2", label: "Tarot 2" },
  { id: "foil1", label: "Foil" },
  { id: "holo1", label: "Holographic" },
  { id: "polychrome1", label: "Polychrome" },
  { id: "negative", label: "Negative" },
  { id: "gold_seal", label: "Gold seal" },
  { id: "glass1", label: "Glass" },
  { id: "whoosh1", label: "Whoosh" },
  { id: "other1", label: "Other" },
  { id: "win", label: "Win" },
];

const SOUND_KEYS = new Set(VANILLA_SOUNDS.map((sound) => sound.id));

export const MUSIC_WHENS: { id: MusicWhen; label: string }[] = [
  { id: "always", label: "Always" },
  { id: "shop", label: "Shop" },
  { id: "boss", label: "Boss blind" },
  { id: "booster", label: "Booster pack" },
  { id: "main_menu", label: "Main menu" },
];

const WHEN_KEYS = new Set(MUSIC_WHENS.map((item) => item.id));

/**
 * Cell layout for the browser mock and the lua preview. `px`/`py` are the
 * usual 1x cell size for that atlas key. The core measures the real game.
 */
export const PREVIEW_ATLASES: readonly AtlasInfo[] = [
  { key: "Joker", path: "Joker.png", px: 71, py: 95, cols: 5, rows: 3 },
  { key: "Tarot", path: "Tarot.png", px: 71, py: 95, cols: 4, rows: 3 },
  { key: "cards_1", path: "cards_1.png", px: 71, py: 95, cols: 13, rows: 4 },
  { key: "cards_2", path: "cards_2.png", px: 71, py: 95, cols: 13, rows: 4 },
  { key: "centers", path: "centers.png", px: 71, py: 95, cols: 6, rows: 4 },
  { key: "Enhancers", path: "Enhancers.png", px: 71, py: 95, cols: 6, rows: 2 },
  { key: "Booster", path: "Booster.png", px: 71, py: 95, cols: 4, rows: 2 },
  { key: "Voucher", path: "Voucher.png", px: 71, py: 95, cols: 4, rows: 3 },
  { key: "tags", path: "tags.png", px: 34, py: 34, cols: 6, rows: 3 },
  { key: "blind_chips", path: "blind_chips.png", px: 34, py: 34, cols: 4, rows: 2 },
  { key: "ui_1", path: "ui_1.png", px: 18, py: 18, cols: 6, rows: 4 },
];

const VANILLA_NEXT: Record<string, string> = {
  "2": "3",
  "3": "4",
  "4": "5",
  "5": "6",
  "6": "7",
  "7": "8",
  "8": "9",
  "9": "10",
  "10": "Jack",
  Jack: "Queen",
  Queen: "King",
  King: "Ace",
  Ace: "2",
};

const VANILLA_SORT: Record<string, number> = {
  "2": 2,
  "3": 3,
  "4": 4,
  "5": 5,
  "6": 6,
  "7": 7,
  "8": 8,
  "9": 9,
  "10": 10,
  Jack: 10.1,
  Queen: 10.2,
  King: 10.3,
  Ace: 11.4,
};

export interface TemplateChoice {
  id: string;
  name: string;
  blurb: string;
}

function fail(field: string, message: string): never {
  throw `${field}: ${message}`;
}

function softHex(value: unknown, fallback: string): string {
  const raw = String(value ?? "")
    .trim()
    .replace(/^#/, "");
  return /^[0-9A-Fa-f]{6}$/.test(raw) ? raw.toUpperCase() : fallback;
}

function luaString(value: string): string {
  let out = '"';
  for (const ch of value) {
    const code = ch.codePointAt(0) ?? 0;
    if (ch === "\\") out += "\\\\";
    else if (ch === '"') out += '\\"';
    else if (ch === "\n") out += "\\n";
    else if (ch === "\r") out += "\\r";
    else if (ch === "\t") out += "\\t";
    else if (code < 32) out += `\\${code.toString().padStart(3, "0")}`;
    else out += ch;
  }
  return `${out}"`;
}

function luaNumber(n: number): string {
  if (!Number.isFinite(n)) return "0";
  if (Number.isInteger(n)) return String(n);
  const rounded = Math.round(n * 1000) / 1000;
  return String(rounded);
}

function pad(level: number, line: string): string {
  return `${"    ".repeat(level)}${line}`;
}

function registered(prefix: string, key: string): string {
  return `${prefix}_${key}`;
}

export function makeSuit(key: string, name: string, extra: Partial<CustomSuit> = {}): CustomSuit {
  return {
    key,
    name,
    glyph: extra.glyph ?? "★",
    lc_colour: extra.lc_colour ?? "3D4C8A",
    hc_colour: extra.hc_colour ?? "8FB4FF",
    has_icon: extra.has_icon ?? false,
    in_pool: extra.in_pool ?? "deck_only",
  };
}

export function suitTemplateChoices(): TemplateChoice[] {
  return [{ id: "stars", name: "Stars ⭐", blurb: "A gold suit with a star on the face" }];
}

export function suitFromTemplate(id: string, key: string): CustomSuit | null {
  if (id !== "stars") return null;
  return makeSuit(key, "Stars", {
    glyph: "⭐",
    lc_colour: "C4A035",
    hc_colour: "FFE08A",
    in_pool: "always",
  });
}

export function makeRank(key: string, name: string, extra: Partial<CustomRank> = {}): CustomRank {
  return {
    key,
    name,
    shorthand: extra.shorthand ?? "Nr",
    nominal: extra.nominal ?? 10,
    face: extra.face ?? false,
    after: extra.after ?? 10,
    straight_edge: extra.straight_edge ?? false,
    in_pool: extra.in_pool ?? "deck_only",
  };
}

export function rankTemplateChoices(): TemplateChoice[] {
  return [{ id: "knight", name: "Knight", blurb: "A face rank between Jack and Queen, worth 10 chips" }];
}

export function rankFromTemplate(id: string, key: string): CustomRank | null {
  if (id !== "knight") return null;
  // get_straight follows rank.next, so Jack can point at Knight and Knight at Queen.
  return makeRank(key, "Knight", {
    shorthand: "Kn",
    nominal: 10,
    face: true,
    after: 11,
    straight_edge: false,
    in_pool: "always",
  });
}

export function makeSound(key: string, name: string, extra: Partial<SoundAsset> = {}): SoundAsset {
  const kind = extra.kind === "music" ? "music" : "replace";
  return {
    key,
    name,
    kind,
    replaces: kind === "replace" ? (extra.replaces ?? "chips1") : null,
    when: kind === "music" ? (extra.when ?? "shop") : null,
    volume: extra.volume ?? 1,
    pitch: extra.pitch ?? 1,
    has_file: extra.has_file ?? false,
  };
}

export function makeTexture(key: string, extra: Partial<TexturePatch> = {}): TexturePatch {
  return {
    key,
    atlas: extra.atlas ?? "Joker",
    x: extra.x ?? 0,
    y: extra.y ?? 0,
    has_art: extra.has_art ?? false,
  };
}

function fillSuit(suit: CustomSuit): void {
  if (typeof suit.key === "string") suit.key = suit.key.trim().toLowerCase();
  if (typeof suit.name !== "string") suit.name = "Suit";
  const glyph = typeof suit.glyph === "string" ? suit.glyph.trim() : "";
  suit.glyph = glyph || "★";
  suit.lc_colour = softHex(suit.lc_colour, "3D4C8A");
  suit.hc_colour = softHex(suit.hc_colour, "8FB4FF");
  suit.has_icon = Boolean(suit.has_icon);
  suit.in_pool = suit.in_pool === "deck_only" ? "deck_only" : "always";
}

function fillAfter(value: unknown): number | string {
  if (typeof value === "number" && Number.isInteger(value) && value >= 2 && value <= 14) return value;
  if (typeof value === "string") {
    const key = value.trim().toLowerCase();
    if (ID_RE.test(key)) return key;
    const n = Number(key);
    if (String(n) === key && Number.isInteger(n) && n >= 2 && n <= 14) return n;
  }
  return 10;
}

function fillRank(rank: CustomRank): void {
  if (typeof rank.key === "string") rank.key = rank.key.trim().toLowerCase();
  if (typeof rank.name !== "string") rank.name = "Rank";
  const shorthand = typeof rank.shorthand === "string" ? rank.shorthand.trim() : "";
  rank.shorthand = shorthand || "Nr";
  rank.nominal = typeof rank.nominal === "number" && Number.isFinite(rank.nominal) ? rank.nominal : 10;
  rank.face = Boolean(rank.face);
  rank.after = fillAfter(rank.after);
  rank.straight_edge = Boolean(rank.straight_edge);
  rank.in_pool = rank.in_pool === "deck_only" ? "deck_only" : "always";
}

function fillSound(sound: SoundAsset): void {
  if (typeof sound.key === "string") sound.key = sound.key.trim().toLowerCase();
  if (typeof sound.name !== "string") sound.name = "Sound";
  sound.kind = sound.kind === "music" ? "music" : "replace";
  if (sound.kind === "replace") {
    sound.replaces = typeof sound.replaces === "string" && SOUND_KEYS.has(sound.replaces) ? sound.replaces : "chips1";
    sound.when = null;
  } else {
    sound.replaces = null;
    sound.when = sound.when && WHEN_KEYS.has(sound.when) ? sound.when : "shop";
  }
  sound.volume = typeof sound.volume === "number" && Number.isFinite(sound.volume) ? sound.volume : 1;
  sound.pitch = typeof sound.pitch === "number" && Number.isFinite(sound.pitch) ? sound.pitch : 1;
  sound.has_file = Boolean(sound.has_file);
}

function fillTexture(patch: TexturePatch): void {
  if (typeof patch.key === "string") patch.key = patch.key.trim().toLowerCase();
  patch.atlas = typeof patch.atlas === "string" ? patch.atlas.trim() : "Joker";
  patch.x = typeof patch.x === "number" && Number.isFinite(patch.x) ? Math.round(patch.x) : 0;
  patch.y = typeof patch.y === "number" && Number.isFinite(patch.y) ? Math.round(patch.y) : 0;
  patch.has_art = Boolean(patch.has_art);
}

/** Fills the new arrays so a project from before this round still opens. */
export function fillCards(mod: CreatorMod): void {
  if (!mod || typeof mod !== "object") return;
  mod.suits = (Array.isArray(mod.suits) ? mod.suits : []).filter((item) => item && typeof item === "object");
  mod.ranks = (Array.isArray(mod.ranks) ? mod.ranks : []).filter((item) => item && typeof item === "object");
  mod.sounds = (Array.isArray(mod.sounds) ? mod.sounds : []).filter((item) => item && typeof item === "object");
  mod.textures = (Array.isArray(mod.textures) ? mod.textures : []).filter((item) => item && typeof item === "object");
  for (const suit of mod.suits) fillSuit(suit);
  for (const rank of mod.ranks) fillRank(rank);
  for (const sound of mod.sounds) fillSound(sound);
  for (const patch of mod.textures) fillTexture(patch);
}

function checkKey(field: string, key: unknown, taken: Set<string>): string {
  const next = String(key ?? "")
    .trim()
    .toLowerCase();
  if (!ID_RE.test(next)) fail(field, "must match [a-z0-9_]{1,32}");
  if (taken.has(next)) fail(field, "key is already used in this mod");
  taken.add(next);
  return next;
}

function checkName(field: string, name: unknown, max = 64): string {
  const next = String(name ?? "").trim();
  if (!next) fail(field, "name is required");
  if (next.length > max) fail(field, "name is too long");
  return next;
}

function whole(field: string, value: number, min: number, max: number, label: string): void {
  if (!Number.isInteger(value) || value < min || value > max) {
    fail(field, `${label} must be a whole number from ${min} to ${max}`);
  }
}

function ranged(field: string, value: number, min: number, max: number, label: string): number {
  if (typeof value !== "number" || !Number.isFinite(value) || value < min || value > max) {
    fail(field, `${label} must be from ${min} to ${max}`);
  }
  return Math.round(value * 1000) / 1000;
}

function checkAfter(field: string, rank: CustomRank, ranks: readonly CustomRank[]): void {
  if (typeof rank.after === "number") {
    if (!Number.isInteger(rank.after) || rank.after < 2 || rank.after > 14) {
      fail(field, "after must be a rank from 2 to Ace, or another rank in this mod");
    }
    return;
  }
  if (rank.after === rank.key) fail(field, "a rank can't come after itself");
  if (!ranks.some((item) => item.key === rank.after)) fail(field, "after isn't a rank in this mod");
  const seen = new Set<string>([rank.key]);
  let cursor: number | string = rank.after;
  let guard = 0;
  while (typeof cursor === "string" && guard <= ranks.length) {
    if (seen.has(cursor)) fail(field, "these ranks come after each other in a loop");
    seen.add(cursor);
    const next = ranks.find((item) => item.key === cursor);
    if (!next) break;
    cursor = next.after;
    guard += 1;
  }
}

export function checkCards(mod: CreatorMod, normHex: (field: string, value: unknown) => string): void {
  const taken = new Set<string>();
  for (const item of [
    ...(mod.jokers ?? []),
    ...(mod.consumables ?? []),
    ...(mod.decks ?? []),
    ...(mod.vouchers ?? []),
    ...(mod.tags ?? []),
    ...(mod.blinds ?? []),
    ...(mod.boosters ?? []),
    ...(mod.enhancements ?? []),
    ...(mod.seals ?? []),
    ...(mod.editions ?? []),
  ]) {
    if (item?.key) taken.add(item.key);
  }

  mod.suits.forEach((suit, index) => {
    const base = `suits[${index}]`;
    if (!suit || typeof suit !== "object") fail(base, "expected a suit");
    suit.name = checkName(`${base}.name`, suit.name, 32);
    suit.key = checkKey(`${base}.key`, suit.key, taken);
    const glyph = [...String(suit.glyph ?? "").trim()];
    if (glyph.length === 0) fail(`${base}.glyph`, "glyph is required");
    if (glyph.length > 8) fail(`${base}.glyph`, "glyph is too long");
    suit.glyph = glyph.join("");
    suit.lc_colour = normHex(`${base}.lc_colour`, suit.lc_colour);
    suit.hc_colour = normHex(`${base}.hc_colour`, suit.hc_colour);
    suit.has_icon = Boolean(suit.has_icon);
    if (suit.in_pool !== "always" && suit.in_pool !== "deck_only") fail(`${base}.in_pool`, "pool must be always or deck only");
  });

  mod.ranks.forEach((rank, index) => {
    const base = `ranks[${index}]`;
    if (!rank || typeof rank !== "object") fail(base, "expected a rank");
    rank.name = checkName(`${base}.name`, rank.name, 32);
    rank.key = checkKey(`${base}.key`, rank.key, taken);
    const shorthand = String(rank.shorthand ?? "").trim();
    if ([...shorthand].length < 1 || [...shorthand].length > 4) fail(`${base}.shorthand`, "shorthand must be 1 to 4 characters");
    rank.shorthand = shorthand;
    whole(`${base}.nominal`, rank.nominal, 0, 50, "chips");
    rank.face = Boolean(rank.face);
    rank.straight_edge = Boolean(rank.straight_edge);
    if (rank.in_pool !== "always" && rank.in_pool !== "deck_only") fail(`${base}.in_pool`, "pool must be always or deck only");
    checkAfter(`${base}.after`, rank, mod.ranks);
  });

  mod.sounds.forEach((sound, index) => {
    const base = `sounds[${index}]`;
    if (!sound || typeof sound !== "object") fail(base, "expected a sound");
    sound.name = checkName(`${base}.name`, sound.name, 64);
    sound.key = checkKey(`${base}.key`, sound.key, taken);
    if (sound.kind !== "replace" && sound.kind !== "music") fail(`${base}.kind`, "kind must be replace or music");
    if (sound.kind === "replace") {
      if (!sound.replaces || !SOUND_KEYS.has(sound.replaces)) fail(`${base}.replaces`, "pick a vanilla sound to replace");
      sound.when = null;
    } else {
      sound.replaces = null;
      if (!sound.when || !WHEN_KEYS.has(sound.when)) fail(`${base}.when`, "pick when this music plays");
    }
    sound.volume = ranged(`${base}.volume`, sound.volume, 0, 1, "volume");
    sound.pitch = ranged(`${base}.pitch`, sound.pitch, 0.5, 2, "pitch");
    sound.has_file = Boolean(sound.has_file);
  });

  mod.textures.forEach((patch, index) => {
    const base = `textures[${index}]`;
    if (!patch || typeof patch !== "object") fail(base, "expected a texture patch");
    patch.key = checkKey(`${base}.key`, patch.key, taken);
    patch.atlas = String(patch.atlas ?? "").trim();
    if (!ATLAS_RE.test(patch.atlas)) fail(`${base}.atlas`, "pick an atlas");
    whole(`${base}.x`, patch.x, 0, 128, "column");
    whole(`${base}.y`, patch.y, 0, 128, "row");
    patch.has_art = Boolean(patch.has_art);
  });
}

export function assetWarnings(mod: CreatorMod): string[] {
  const warnings: string[] = [];
  for (const sound of mod.sounds ?? []) {
    const label = sound?.name || sound?.key || "A sound";
    if (!sound?.has_file) warnings.push(`${label} has no sound file.`);
  }
  for (const patch of mod.textures ?? []) {
    const label = patch?.key || "A texture";
    if (!patch?.has_art) warnings.push(`Texture ${label} has no replacement sprite.`);
  }
  return warnings;
}

function rankRuntimeKey(prefix: string, after: number | string): string {
  if (typeof after === "number") return rankObjectKey(after);
  return registered(prefix, after);
}

interface StraightPlan {
  next: Map<string, string[]>;
  nudge: Map<string, number>;
}

/** Insert each custom rank directly after `after`, and nudge face_nominal so it sorts between its neighbours. */
function planStraights(mod: CreatorMod): StraightPlan {
  const prefix = mod.prefix || "mod";
  const next = new Map<string, string[]>();
  const sort = new Map<string, number>();
  for (const [key, nxt] of Object.entries(VANILLA_NEXT)) {
    next.set(key, [nxt]);
    sort.set(key, VANILLA_SORT[key] ?? 0);
  }
  const nudge = new Map<string, number>();
  const pending = [...(mod.ranks ?? [])];
  const done = new Set<string>();
  const ordered: CustomRank[] = [];
  let guard = 0;
  while (pending.length && guard <= pending.length + 1) {
    guard += 1;
    const ready = pending.filter((rank) => typeof rank.after === "number" || done.has(String(rank.after)));
    if (ready.length === 0) break;
    for (const rank of ready) {
      ordered.push(rank);
      done.add(rank.key);
    }
    for (const rank of ready) {
      const at = pending.indexOf(rank);
      if (at >= 0) pending.splice(at, 1);
    }
  }
  for (const rank of [...ordered, ...pending]) {
    const self = registered(prefix, rank.key);
    const pred = rankRuntimeKey(prefix, rank.after);
    const old = next.get(pred) ?? [];
    const succ = old[0];
    const predSort = sort.get(pred) ?? rank.nominal;
    const succSort = succ ? (sort.get(succ) ?? predSort + 1) : predSort + 1;
    const target = (predSort + succSort) / 2;
    const faceNominal = Math.round((target - rank.nominal) * 1000) / 1000;
    sort.set(self, rank.nominal + faceNominal);
    nudge.set(rank.key, faceNominal);
    next.set(pred, [self]);
    next.set(self, [...old]);
  }
  return { next, nudge };
}

function atlasBlock(key: string, path: string, px: number, py: number, lockKey = false): string[] {
  const lines = [
    "SMODS.Atlas {",
    pad(1, `key = ${luaString(key)},`),
    pad(1, `path = ${luaString(path)},`),
    pad(1, `px = ${luaNumber(px)},`),
    pad(1, `py = ${luaNumber(py)},`),
  ];
  if (lockKey) lines.push(pad(1, "prefix_config = { key = false },"));
  lines.push("}");
  return lines;
}

function suitSingular(name: string): string {
  if (name.length > 2 && name.endsWith("s") && !name.endsWith("ss")) return name.slice(0, -1);
  return name;
}

function inPoolSuit(deckOnly: boolean): string[] {
  if (!deckOnly) return [];
  return [
    pad(1, "in_pool = function(self)"),
    pad(2, "local game = G.GAME"),
    pad(2, "if type(game) ~= 'table' then return false end"),
    pad(2, "local initial = game.selected_back_key and game.selected_back_key.initial_deck"),
    pad(2, "if type(initial) == 'table' and type(initial.suits) == 'table' then"),
    pad(3, "for _, s in ipairs(initial.suits) do"),
    pad(4, "if s == self.key then return true end"),
    pad(3, "end"),
    pad(2, "end"),
    pad(2, "local ch = type(game.challenge) == 'string' and SMODS.Challenges and SMODS.Challenges[game.challenge]"),
    pad(2, "local yes = ch and ch.deck and ch.deck.yes_suits"),
    pad(2, "if type(yes) == 'table' and yes[self.card_key] then return true end"),
    pad(2, "return false"),
    pad(1, "end,"),
  ];
}

function inPoolRank(deckOnly: boolean): string[] {
  if (!deckOnly) return [];
  return [
    pad(1, "in_pool = function(self)"),
    pad(2, "local game = G.GAME"),
    pad(2, "if type(game) ~= 'table' then return false end"),
    pad(2, "local initial = game.selected_back_key and game.selected_back_key.initial_deck"),
    pad(2, "if type(initial) == 'table' and type(initial.ranks) == 'table' then"),
    pad(3, "for _, r in ipairs(initial.ranks) do"),
    pad(4, "if r == self.key then return true end"),
    pad(3, "end"),
    pad(2, "end"),
    pad(2, "local ch = type(game.challenge) == 'string' and SMODS.Challenges and SMODS.Challenges[game.challenge]"),
    pad(2, "local yes = ch and ch.deck and ch.deck.yes_ranks"),
    pad(2, "if type(yes) == 'table' and yes[self.card_key] then return true end"),
    pad(2, "return false"),
    pad(1, "end,"),
  ];
}

function luaSuit(suit: CustomSuit): string[] {
  const lc = `suit_${suit.key}_lc`;
  const hc = `suit_${suit.key}_hc`;
  const uiLc = `suit_${suit.key}_ui_lc`;
  const uiHc = `suit_${suit.key}_ui_hc`;
  return [
    ...atlasBlock(lc, `${lc}.png`, 71, 95),
    "",
    ...atlasBlock(hc, `${hc}.png`, 71, 95),
    "",
    ...atlasBlock(uiLc, `${uiLc}.png`, 18, 18),
    "",
    ...atlasBlock(uiHc, `${uiHc}.png`, 18, 18),
    "",
    "SMODS.Suit {",
    pad(1, `key = ${luaString(suit.key)},`),
    pad(1, `card_key = ${luaString(suit.key)},`),
    pad(1, "pos = { y = 0 },"),
    pad(1, "ui_pos = { x = 0, y = 0 },"),
    pad(1, `lc_colour = ${luaString(suit.lc_colour)},`),
    pad(1, `hc_colour = ${luaString(suit.hc_colour)},`),
    pad(1, `lc_atlas = ${luaString(lc)},`),
    pad(1, `hc_atlas = ${luaString(hc)},`),
    pad(1, `lc_ui_atlas = ${luaString(uiLc)},`),
    pad(1, `hc_ui_atlas = ${luaString(uiHc)},`),
    pad(1, "loc_txt = {"),
    pad(2, `singular = ${luaString(suitSingular(suit.name))},`),
    pad(2, `plural = ${luaString(suit.name)},`),
    pad(1, "},"),
    ...inPoolSuit(suit.in_pool === "deck_only"),
    "}",
  ];
}

function luaRank(mod: CreatorMod, rank: CustomRank, index: number, plan: StraightPlan): string[] {
  const self = registered(mod.prefix || "mod", rank.key);
  const lc = `rank_${rank.key}_lc`;
  const hc = `rank_${rank.key}_hc`;
  const following = plan.next.get(self) ?? [];
  const nudge = plan.nudge.get(rank.key) ?? 0;
  const lines = [
    ...atlasBlock(lc, `${lc}.png`, 71, 95),
    "",
    ...atlasBlock(hc, `${hc}.png`, 71, 95),
    "",
    "SMODS.Rank {",
    pad(1, `key = ${luaString(rank.key)},`),
    pad(1, `card_key = ${luaString(rank.key)},`),
    pad(1, `pos = { x = ${luaNumber(13 + index)} },`),
    pad(1, `nominal = ${luaNumber(rank.nominal)},`),
    pad(1, `shorthand = ${luaString(rank.shorthand)},`),
    pad(1, `face = ${rank.face ? "true" : "false"},`),
  ];
  if (nudge !== 0) lines.push(pad(1, `face_nominal = ${luaNumber(nudge)},`));
  lines.push(pad(1, `straight_edge = ${rank.straight_edge ? "true" : "false"},`));
  lines.push(pad(1, `next = { ${following.map((key) => luaString(key)).join(", ")} },`));
  lines.push(pad(1, `lc_atlas = ${luaString(lc)},`));
  lines.push(pad(1, `hc_atlas = ${luaString(hc)},`));
  lines.push(pad(1, "suit_map = { Hearts = 0, Clubs = 1, Diamonds = 2, Spades = 3 },"));
  lines.push(pad(1, "loc_txt = {"));
  lines.push(pad(2, `name = ${luaString(rank.name)},`));
  lines.push(pad(1, "},"));
  lines.push(...inPoolRank(rank.in_pool === "deck_only"));
  lines.push("}");
  return lines;
}

function rewireLines(plan: StraightPlan): string[] {
  const lines: string[] = [];
  for (const [key, nxt] of plan.next) {
    if (!(key in VANILLA_NEXT)) continue;
    const original = VANILLA_NEXT[key];
    if (nxt.length === 1 && nxt[0] === original) continue;
    lines.push(`SMODS.Rank:take_ownership(${luaString(key)}, { next = { ${nxt.map((item) => luaString(item)).join(", ")} } }, true)`);
  }
  return lines;
}

/** Registered sound key. Music must contain `music` or Sound.register rejects select_music_track. */
function soundObjectKey(sound: SoundAsset): string {
  if (sound.kind === "music" && !sound.key.includes("music")) return `music_${sound.key}`;
  return sound.key;
}

function musicCheck(when: MusicWhen): string[] {
  switch (when) {
    case "always":
      return [pad(2, "return 1")];
    case "shop":
      return [pad(2, "if G.STATE == G.STATES.SHOP then return 5 end")];
    case "boss":
      return [
        pad(2, "if G.GAME and G.GAME.blind and G.GAME.blind.boss and G.STATE ~= G.STATES.SHOP and G.STATE ~= G.STATES.MENU then return 5 end"),
      ];
    case "booster":
      return [
        pad(
          2,
          "if G.STATE == G.STATES.SMODS_BOOSTER_OPENED or G.STATE == G.STATES.TAROT_PACK or G.STATE == G.STATES.SPECTRAL_PACK or G.STATE == G.STATES.PLANET_PACK or G.STATE == G.STATES.STANDARD_PACK or G.STATE == G.STATES.BUFFOON_PACK then return 5 end",
        ),
      ];
    case "main_menu":
      return [pad(2, "if G.STATE == G.STATES.MENU then return 5 end")];
  }
}

function luaSound(sound: SoundAsset): string[] {
  const objectKey = soundObjectKey(sound);
  // The core writes assets/sounds/<key>.<ext>. The preview names .ogg; install uses the uploaded extension.
  const lines = [
    "SMODS.Sound {",
    pad(1, `key = ${luaString(objectKey)},`),
    pad(1, `path = ${luaString(`${sound.key}.ogg`)},`),
    pad(1, `volume = ${luaNumber(sound.volume)},`),
    pad(1, `pitch = ${luaNumber(sound.pitch)},`),
  ];
  if (sound.kind === "replace" && sound.replaces) {
    lines.push(pad(1, `replace = ${luaString(sound.replaces)},`));
  } else if (sound.kind === "music" && sound.when) {
    lines.push(pad(1, "select_music_track = function(self)"));
    lines.push(...musicCheck(sound.when));
    if (sound.when !== "always") lines.push(pad(2, "return nil"));
    lines.push(pad(1, "end,"));
  }
  lines.push("}");
  return lines;
}

function atlasSize(key: string): { path: string; px: number; py: number } {
  const found = PREVIEW_ATLASES.find((atlas) => atlas.key === key);
  if (found) return found;
  return { path: `${key}.png`, px: 71, py: 95 };
}

function luaTextures(mod: CreatorMod): string[] {
  const lines: string[] = [];
  const seen = new Set<string>();
  for (const patch of mod.textures ?? []) {
    if (!patch?.atlas || seen.has(patch.atlas)) continue;
    seen.add(patch.atlas);
    const size = atlasSize(patch.atlas);
    const patches = (mod.textures ?? []).filter((item) => item.atlas === patch.atlas);
    lines.push(`-- ${patch.atlas}: ${patches.map((item) => `${item.key} @ ${item.x},${item.y}`).join("; ")}`);
    lines.push(...atlasBlock(patch.atlas, size.path, size.px, size.py, true));
    lines.push("");
  }
  return lines;
}

export function emitCards(mod: CreatorMod): string[] {
  const lines: string[] = [];
  for (const suit of mod.suits ?? []) {
    lines.push(...luaSuit(suit));
    lines.push("");
  }
  const plan = planStraights(mod);
  (mod.ranks ?? []).forEach((rank, index) => {
    lines.push(...luaRank(mod, rank, index, plan));
    lines.push("");
  });
  const rewire = rewireLines(plan);
  if (rewire.length) {
    lines.push(...rewire);
    lines.push("");
  }
  for (const sound of mod.sounds ?? []) {
    lines.push(...luaSound(sound));
    lines.push("");
  }
  lines.push(...luaTextures(mod));
  return lines;
}

const CELL_COLOURS = ["#2a3344", "#3d2a33", "#24382e", "#3a3424", "#2c2a40", "#24343c"];

/** Numbered grid for the mock atlas picker. Not a copy of the game's art. */
export function renderAtlasPreview(atlas: AtlasInfo): string {
  const canvas = document.createElement("canvas");
  canvas.width = Math.max(1, atlas.px * atlas.cols);
  canvas.height = Math.max(1, atlas.py * atlas.rows);
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("atlas: couldn't draw");
  ctx.fillStyle = "#14181f";
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  for (let y = 0; y < atlas.rows; y += 1) {
    for (let x = 0; x < atlas.cols; x += 1) {
      const left = x * atlas.px;
      const top = y * atlas.py;
      ctx.fillStyle = CELL_COLOURS[(x + y) % CELL_COLOURS.length];
      ctx.fillRect(left, top, atlas.px, atlas.py);
      ctx.strokeStyle = "rgba(255,255,255,0.35)";
      ctx.strokeRect(left + 0.5, top + 0.5, atlas.px - 1, atlas.py - 1);
      const label = atlas.px >= 40 ? `${x},${y}` : String(x + y * atlas.cols);
      ctx.fillStyle = "#f4f1ea";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.font = `700 ${Math.max(8, Math.floor(Math.min(atlas.px, atlas.py) * 0.28))}px "Segoe UI", sans-serif`;
      ctx.fillText(label, left + atlas.px / 2, top + atlas.py / 2);
    }
  }
  return canvas.toDataURL("image/png");
}

export function isVanillaSuitName(value: string): boolean {
  return (VANILLA_SUITS as readonly string[]).includes(value);
}
