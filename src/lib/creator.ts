// Helpers for the joker creator. The Rust core owns real builds; this file
// covers ids, the effects table, auto descriptions, safe tag parsing, and the
// in-browser mock's preview of main.lua.
//
// v3 round 1 (decks, vouchers, challenges, tags) emits SMODS names from
// `src/lib/runSetup.ts`. That file notes what was checked in Steamodded
// `main` on 2026-12-12 (`src/game_object.lua`, `src/utils.lua`,
// `src/game_objects/blind.lua`, `lovely/back.toml`, `lovely/playing_card.toml`,
// `lovely/center.toml`).
// v3 round 2 (blinds, boosters, enhancements, seals, editions) emits from
// `src/lib/inRun.ts`, which notes the same date against `game_object.lua`,
// `game_objects/blind.lua`, and `lovely/blind.toml`.
// v3 round 3 (suits, ranks, sounds, music, texture patches) emits from
// `src/lib/cards.ts`, which notes the same date against `game_object.lua`
// (`SMODS.Suit`, `SMODS.Rank`, `SMODS.Sound`, `SMODS.Atlas`),
// `src/overrides.lua` `get_straight`, and `lovely/playing_card.toml`.
import { applyCodePreview } from "./code-preview";
import type {
  Action,
  Blind,
  Booster,
  Challenge,
  Condition,
  CreatorBuild,
  CreatorMod,
  CustomConsumable,
  CustomConsumableType,
  CustomJoker,
  CustomRarity,
  Deck,
  Edition,
  Effect,
  Enhancement,
  InstalledMod,
  ItemRef,
  PokerHand,
  Rule,
  Seal,
  SoundAsset,
  Stat,
  StoredCounters,
  Tag,
  TexturePatch,
  Trigger,
  Voucher,
  CustomRank,
  CustomSuit,
} from "./types";
import {
  blindFromTemplate,
  boosterFromTemplate,
  checkInRun,
  describeBlind,
  describeBooster,
  describeEdition,
  describeEnhancement,
  describeSeal,
  editionFromTemplate,
  emitInRun,
  enhancementFromTemplate,
  fillInRun,
  finishBlind,
  finishBooster,
  finishEdition,
  finishEnhancement,
  finishSeal,
  inRunWarnings,
  makeBlind,
  makeBooster,
  makeEdition,
  makeEnhancement,
  makeSeal,
  sealFromTemplate,
} from "./inRun";
import {
  challengeFromTemplate,
  checkItemRef,
  checkRunSetup,
  deckFromTemplate,
  emitRunSetup,
  fillRunSetup,
  finishDeck,
  finishTag,
  finishVoucher,
  itemLabel,
  makeChallenge,
  makeDeck,
  makeTag,
  makeVoucher,
  runWarnings,
  runtimeKey,
  tagFromTemplate,
  voucherFromTemplate,
} from "./runSetup";
import {
  assetWarnings,
  checkCards,
  emitCards,
  fillCards,
  makeRank,
  makeSound,
  makeSuit,
  makeTexture,
  rankFromTemplate,
  suitFromTemplate,
} from "./cards";

export {
  CHALLENGE_RULES,
  CREATE_SETS,
  TAG_REWARD_KINDS,
  VOUCHER_EFFECT_KINDS,
  artKind,
  challengeTemplateChoices,
  deckTemplateChoices,
  defaultTagReward,
  defaultVoucherEffect,
  describeDeck,
  describeTag,
  describeVoucher,
  itemLabel,
  runtimeKey,
  tagTemplateChoices,
  voucherTemplateChoices,
} from "./runSetup";
export {
  BLIND_DEBUFF_KINDS,
  BOOSTER_SET_CHOICES,
  EDITION_LOOKS,
  blindTemplateChoices,
  boosterPreviewLines,
  boosterTemplateChoices,
  defaultDebuff,
  describeBlind,
  describeBooster,
  describeEdition,
  describeEnhancement,
  describeSeal,
  editionTemplateChoices,
  enhancementPreviewLines,
  enhancementPhrase,
  enhancementTemplateChoices,
  sealTemplateChoices,
} from "./inRun";
export {
  MUSIC_WHENS,
  VANILLA_SOUNDS,
  rankTemplateChoices,
  suitTemplateChoices,
} from "./cards";
export { CLASS_PREFIX, artSize, pickerRows, vanillaName, type ItemKind, type PickerRow } from "./vanillaItems";

export const ID_RE = /^[a-z0-9_]{1,32}$/;
export const PREFIX_RE = /^[a-z][a-z0-9]{1,9}$/;
export const STEAMODDED_MOD_ID = "bmi:Steamodded@smods";

export const POKER_HANDS: PokerHand[] = [
  "High Card",
  "Pair",
  "Two Pair",
  "Three of a Kind",
  "Straight",
  "Flush",
  "Full House",
  "Four of a Kind",
  "Straight Flush",
  "Five of a Kind",
  "Flush House",
  "Flush Five",
];

export const SUITS = ["Spades", "Hearts", "Clubs", "Diamonds"] as const;
export type Suit = (typeof SUITS)[number];

export const RANKS = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] as const;

const RANK_NAME: Record<number, string> = {
  2: "2",
  3: "3",
  4: "4",
  5: "5",
  6: "6",
  7: "7",
  8: "8",
  9: "9",
  10: "10",
  11: "Jack",
  12: "Queen",
  13: "King",
  14: "Ace",
};

export function rankShort(rank: number): string {
  if (rank === 11) return "J";
  if (rank === 12) return "Q";
  if (rank === 13) return "K";
  if (rank === 14) return "A";
  return String(rank);
}

export type ConditionKind = Condition["kind"];
export type EffectKind = Effect["kind"];

export interface TriggerSpec {
  id: Trigger;
  when: string;
  conditions: ConditionKind[];
  effects: EffectKind[];
  /** Stats `give_stored` may hand out on this trigger. Empty when that effect is not offered. */
  giveStored: readonly Stat[];
}

const SCORING_STATS: readonly Stat[] = ["chips", "mult", "xmult", "dollars"];
const HELD_STATS: readonly Stat[] = ["chips", "mult", "xmult"];
const DOLLAR_STATS: readonly Stat[] = ["dollars"];

export const TRIGGERS: TriggerSpec[] = [
  {
    id: "before_scoring",
    when: "before the hand scores",
    conditions: ["hand_type", "hand_size", "no_discards_left", "chance"],
    effects: ["grow", "reset"],
    giveStored: [],
  },
  {
    id: "hand_scored",
    when: "a hand is scored",
    conditions: ["hand_type", "hand_size", "no_discards_left", "chance"],
    effects: ["chips", "mult", "xmult", "dollars", "grow", "reset", "give_stored"],
    giveStored: SCORING_STATS,
  },
  {
    id: "card_scored",
    when: "a card is scored",
    conditions: ["card_suit", "card_rank", "card_face", "hand_type", "chance"],
    effects: ["chips", "mult", "xmult", "dollars", "grow", "reset", "give_stored"],
    giveStored: SCORING_STATS,
  },
  {
    id: "card_held",
    when: "a card is held in hand",
    conditions: ["card_suit", "card_rank", "card_face", "chance"],
    effects: ["chips", "mult", "xmult", "grow", "reset", "give_stored"],
    giveStored: HELD_STATS,
  },
  {
    id: "retrigger_scored",
    when: "scoring cards can retrigger",
    conditions: ["card_suit", "card_rank", "card_face", "hand_type"],
    effects: ["repetitions"],
    giveStored: [],
  },
  {
    id: "card_discarded",
    when: "a card is discarded",
    conditions: ["card_suit", "card_rank", "card_face", "chance"],
    effects: ["dollars", "grow", "reset", "give_stored"],
    giveStored: DOLLAR_STATS,
  },
  {
    id: "blind_selected",
    when: "a blind is selected",
    conditions: ["chance"],
    effects: ["dollars", "grow", "reset", "give_stored"],
    giveStored: DOLLAR_STATS,
  },
  {
    id: "end_of_round",
    when: "the round ends",
    conditions: ["no_discards_left"],
    effects: ["dollars", "grow", "reset", "give_stored"],
    giveStored: DOLLAR_STATS,
  },
];

export const CONDITION_LABEL: Record<ConditionKind, string> = {
  hand_type: "hand type",
  card_suit: "suit",
  card_rank: "rank",
  card_face: "face card",
  hand_size: "cards played",
  no_discards_left: "no discards left",
  chance: "chance",
};

export const EFFECT_LABEL: Record<EffectKind, string> = {
  chips: "+ chips",
  mult: "+ mult",
  xmult: "X mult",
  dollars: "+ $",
  repetitions: "retrigger",
  grow: "grow … by",
  reset: "reset …",
  give_stored: "give its …",
};

export const STATS: readonly Stat[] = ["chips", "mult", "xmult", "dollars"];

export const STAT_LABEL: Record<Stat, string> = {
  chips: "chips",
  mult: "mult",
  xmult: "xmult",
  dollars: "dollars",
};

const GOLD_ENHANCEMENT: ItemRef = { source: "vanilla", key: "m_gold" };
const GOLD_SEAL: ItemRef = { source: "vanilla", key: "Gold" };
const FOIL_EDITION: ItemRef = { source: "vanilla", key: "e_foil" };

export const VANILLA_SETS = [
  { id: "Tarot" as const, label: "Tarot", colour: "7A4E9A" },
  { id: "Planet" as const, label: "Planet", colour: "3C7BE0" },
  { id: "Spectral" as const, label: "Spectral", colour: "2BB8A8" },
];

export type VanillaSet = (typeof VANILLA_SETS)[number]["id"];
export type ActionKind = Action["kind"];

export const ACTION_LABEL: Record<ActionKind, string> = {
  enhance: "enhance",
  set_suit: "change suit",
  rank_up: "rank up",
  add_seal: "add a seal",
  add_edition: "add an edition",
  destroy_selected: "destroy",
  copy_selected: "copy",
  money: "give money",
  double_money: "double money",
  level_up_hand: "level a hand",
  create: "create cards",
};

const SELECTION_ACTIONS: readonly ActionKind[] = [
  "enhance",
  "set_suit",
  "rank_up",
  "add_seal",
  "destroy_selected",
  "copy_selected",
];

export const RARITIES: { id: 1 | 2 | 3 | 4; label: string }[] = [
  { id: 1, label: "Common" },
  { id: 2, label: "Uncommon" },
  { id: 3, label: "Rare" },
  { id: 4, label: "Legendary" },
];

export const TAG_HELP: { tag: string; sample: string }[] = [
  { tag: "{C:mult}text{}", sample: "{C:mult}+4{} Mult" },
  { tag: "{C:chips}text{}", sample: "{C:chips}+30{} Chips" },
  { tag: "{C:money}text{}", sample: "{C:money}$3{}" },
  { tag: "{C:attention}text{}", sample: "{C:attention}Flush{}" },
  { tag: "{C:green}text{}", sample: "{C:green}#1# in #2#{}" },
  { tag: "{X:mult,C:white}text{}", sample: "{X:mult,C:white}X2{} Mult" },
  { tag: "{} resets colour", sample: "{C:mult}red{} then plain" },
];

export function triggerSpec(id: Trigger): TriggerSpec {
  return TRIGGERS.find((t) => t.id === id) ?? TRIGGERS[0];
}

export function rarityLabel(rarity: number | string, rarities: readonly CustomRarity[] = []): string {
  if (typeof rarity === "string") return rarities.find((item) => item.key === rarity)?.name ?? rarity;
  return RARITIES.find((r) => r.id === rarity)?.label ?? "Common";
}

const VANILLA_RARITY_COLOUR: Record<1 | 2 | 3 | 4, string> = {
  1: "#4b9cf5",
  2: "#3fbf74",
  3: "#e5484d",
  4: "#c084fc",
};

export function isVanillaRarity(value: unknown): value is 1 | 2 | 3 | 4 {
  return value === 1 || value === 2 || value === 3 || value === 4;
}

export function rarityInfo(
  rarity: CustomJoker["rarity"],
  rarities: readonly CustomRarity[] = [],
): { label: string; colour: string } {
  if (isVanillaRarity(rarity)) return { label: rarityLabel(rarity), colour: VANILLA_RARITY_COLOUR[rarity] };
  const custom = rarities.find((item) => item.key === rarity);
  return { label: custom?.name || String(rarity), colour: cssHex(custom?.badge_colour ?? "C084FC") };
}

export function jokerCountLabel(n: number): string {
  return `${n} joker${n === 1 ? "" : "s"}`;
}

export function contentCountLabel(
  mod: Pick<CreatorMod, "jokers" | "consumables"> &
    Partial<Pick<CreatorMod, "decks" | "vouchers" | "challenges" | "tags" | "blinds" | "boosters" | "enhancements" | "seals" | "editions">>,
): string {
  const parts = [jokerCountLabel(mod.jokers?.length ?? 0)];
  const cards = mod.consumables?.length ?? 0;
  if (cards) parts.push(`${cards} card${cards === 1 ? "" : "s"}`);
  const decks = mod.decks?.length ?? 0;
  if (decks) parts.push(`${decks} deck${decks === 1 ? "" : "s"}`);
  const vouchers = mod.vouchers?.length ?? 0;
  if (vouchers) parts.push(`${vouchers} voucher${vouchers === 1 ? "" : "s"}`);
  const challenges = mod.challenges?.length ?? 0;
  if (challenges) parts.push(`${challenges} challenge${challenges === 1 ? "" : "s"}`);
  const tags = mod.tags?.length ?? 0;
  if (tags) parts.push(`${tags} tag${tags === 1 ? "" : "s"}`);
  const blinds = mod.blinds?.length ?? 0;
  if (blinds) parts.push(`${blinds} blind${blinds === 1 ? "" : "s"}`);
  const boosters = mod.boosters?.length ?? 0;
  if (boosters) parts.push(`${boosters} pack${boosters === 1 ? "" : "s"}`);
  const enhancements = mod.enhancements?.length ?? 0;
  if (enhancements) parts.push(`${enhancements} enhancement${enhancements === 1 ? "" : "s"}`);
  const seals = mod.seals?.length ?? 0;
  if (seals) parts.push(`${seals} seal${seals === 1 ? "" : "s"}`);
  const editions = mod.editions?.length ?? 0;
  if (editions) parts.push(`${editions} edition${editions === 1 ? "" : "s"}`);
  return parts.join(", ");
}

export function emptyStored(): StoredCounters {
  return { chips: null, mult: null, xmult: null, dollars: null };
}

export function defaultCounter(stat: Stat): number {
  return stat === "xmult" ? 1 : 0;
}

export function giveStoredStats(trigger: Trigger): readonly Stat[] {
  return triggerSpec(trigger).giveStored;
}

export function effectStats(trigger: Trigger, kind: EffectKind): readonly Stat[] {
  if (kind === "give_stored") return giveStoredStats(trigger);
  if (kind === "grow" || kind === "reset") return STATS;
  return [];
}

export function isStat(value: unknown): value is Stat {
  return value === "chips" || value === "mult" || value === "xmult" || value === "dollars";
}

export function statsUsedByRules(rules: readonly Rule[]): Stat[] {
  const mentioned = new Set<Stat>();
  for (const rule of rules ?? []) {
    for (const effect of rule.effects ?? []) {
      if ((effect.kind === "grow" || effect.kind === "reset" || effect.kind === "give_stored") && isStat(effect.stat)) {
        mentioned.add(effect.stat);
      }
    }
  }
  return STATS.filter((stat) => mentioned.has(stat));
}

export function syncStored(joker: CustomJoker): void {
  if (!joker.stored) joker.stored = emptyStored();
  const used = new Set(statsUsedByRules(joker.rules ?? []));
  for (const stat of STATS) {
    if (used.has(stat)) {
      const current = joker.stored[stat];
      if (current == null || !Number.isFinite(current)) joker.stored[stat] = defaultCounter(stat);
    } else {
      joker.stored[stat] = null;
    }
  }
}

export function weightLabel(weight: number): string {
  if (!(weight > 0.15)) return weight <= 0.05 ? "Very rare" : "Rare";
  if (weight <= 0.45) return "Uncommon";
  return "Common";
}

export function readableInk(hex: string): string {
  const raw = hex.replace(/^#/, "");
  if (!/^[0-9a-fA-F]{6}$/.test(raw)) return "#fff";
  const r = parseInt(raw.slice(0, 2), 16);
  const g = parseInt(raw.slice(2, 4), 16);
  const b = parseInt(raw.slice(4, 6), 16);
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.64 ? "#1a1208" : "#ffffff";
}

export function setAppearance(
  set: string,
  types: readonly CustomConsumableType[] = [],
): { name: string; colour: string; secondary: string; ink: string } {
  const vanilla = VANILLA_SETS.find((item) => item.id === set);
  if (vanilla) {
    return { name: vanilla.label, colour: vanilla.colour, secondary: vanilla.colour, ink: readableInk(vanilla.colour) };
  }
  const custom = types.find((item) => item.key === set);
  const colour = custom?.primary_colour ?? "888888";
  const secondary = custom?.secondary_colour ?? colour;
  return { name: custom?.name ?? set, colour, secondary, ink: readableInk(colour) };
}

export function takenItemKeys(mod: {
  jokers?: { key: string }[];
  consumables?: { key: string }[];
  decks?: { key: string }[];
  vouchers?: { key: string }[];
  tags?: { key: string }[];
  blinds?: { key: string }[];
  boosters?: { key: string }[];
  enhancements?: { key: string }[];
  seals?: { key: string }[];
  editions?: { key: string }[];
  suits?: { key: string }[];
  ranks?: { key: string }[];
  sounds?: { key: string }[];
  textures?: { key: string }[];
}): Set<string> {
  return new Set([
    ...(mod.jokers ?? []).map((item) => item.key),
    ...(mod.consumables ?? []).map((item) => item.key),
    ...(mod.decks ?? []).map((item) => item.key),
    ...(mod.vouchers ?? []).map((item) => item.key),
    ...(mod.tags ?? []).map((item) => item.key),
    ...(mod.blinds ?? []).map((item) => item.key),
    ...(mod.boosters ?? []).map((item) => item.key),
    ...(mod.enhancements ?? []).map((item) => item.key),
    ...(mod.seals ?? []).map((item) => item.key),
    ...(mod.editions ?? []).map((item) => item.key),
    ...(mod.suits ?? []).map((item) => item.key),
    ...(mod.ranks ?? []).map((item) => item.key),
    ...(mod.sounds ?? []).map((item) => item.key),
    ...(mod.textures ?? []).map((item) => item.key),
  ]);
}

export function takenChallengeKeys(mod: { challenges?: { key: string }[] }): Set<string> {
  return new Set((mod.challenges ?? []).map((item) => item.key));
}

export function actionNeedsSelection(action: Action): boolean {
  if (action.kind === "add_edition") return action.target === "selected";
  return (SELECTION_ACTIONS as readonly string[]).includes(action.kind);
}

export function allowedActionKinds(selectMax: number): ActionKind[] {
  const all = Object.keys(ACTION_LABEL) as ActionKind[];
  if (selectMax >= 1) return all;
  return all.filter((kind) => kind === "add_edition" || !(SELECTION_ACTIONS as readonly string[]).includes(kind));
}

export function jokersUsingRarity(mod: Pick<CreatorMod, "jokers">, key: string): string[] {
  return (mod.jokers ?? []).filter((joker) => joker.rarity === key).map((joker) => joker.name || joker.key);
}

export function cardsUsingType(mod: Pick<CreatorMod, "consumables">, key: string): string[] {
  return (mod.consumables ?? []).filter((card) => card.set === key).map((card) => card.name || card.key);
}

export function isSteamoddedInstalled(installed: readonly InstalledMod[]): boolean {
  return installed.some((mod) => {
    const folder = mod.folder.toLowerCase();
    if (folder.startsWith("smods") || folder.startsWith("steamodded")) return true;
    if (mod.marker?.id === STEAMODDED_MOD_ID) return true;
    const title = mod.marker?.title.toLowerCase() ?? "";
    return title === "steamodded" || title === "smods";
  });
}

export function cssHex(value: string, fallback = "1F232A"): string {
  const hex = /^[0-9a-fA-F]{6}$/.test(value) ? value : fallback;
  // input[type=color] only accepts a lowercase #rrggbb value.
  return `#${hex.toLowerCase()}`;
}

export function stripDataUrl(url: string): string {
  const i = url.indexOf(",");
  return (i >= 0 ? url.slice(i + 1) : url).replace(/\s/g, "");
}

export interface FieldError {
  field: string;
  message: string;
}

export function parseSaveError(raw: string): FieldError {
  const text = raw.trim();
  const match = text.match(/^([a-zA-Z0-9_.[\]]+):\s*([\s\S]+)$/);
  if (match) return { field: match[1], message: match[2] };
  return { field: "", message: text };
}

export function uniqueToken(name: string, taken: ReadonlySet<string>, fallback: string): string {
  let base = name
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
  if (!base || !ID_RE.test(base)) base = fallback;
  base = base.slice(0, 32);
  if (!ID_RE.test(base)) base = fallback;
  let id = base;
  let n = 2;
  while (taken.has(id)) {
    const suffix = `_${n}`;
    id = base.slice(0, Math.max(1, 32 - suffix.length)) + suffix;
    n += 1;
    if (n > 999) break;
  }
  return id;
}

export function uniquePrefix(name: string, taken: ReadonlySet<string>): string {
  let raw = name.toLowerCase().replace(/[^a-z0-9]+/g, "");
  raw = raw.replace(/^[^a-z]+/, "");
  if (raw.length < 2) raw = `${raw}jk`.slice(0, 2);
  if (!/^[a-z]/.test(raw)) raw = "jk";
  raw = raw.slice(0, 10);
  if (raw.length < 2) raw = "jk";
  let prefix = raw;
  let n = 2;
  while (taken.has(prefix) || !PREFIX_RE.test(prefix)) {
    const suffix = String(n);
    prefix = raw.slice(0, Math.max(1, 10 - suffix.length)) + suffix;
    n += 1;
    if (n > 999) {
      prefix = "jk";
      break;
    }
  }
  return prefix;
}

export function createMod(name: string, existing: readonly CreatorMod[]): CreatorMod {
  const trimmed = name.trim() || "My Jokers";
  const ids = new Set(existing.map((m) => m.id));
  const prefixes = new Set(existing.map((m) => m.prefix));
  const now = Math.floor(Date.now() / 1000);
  return {
    id: uniqueToken(trimmed, ids, "mod"),
    name: trimmed,
    // The backend needs an author; reuse the last one, it's editable in the mod's settings.
    author: existing.map((m) => m.author?.trim()).find((a) => !!a) ?? "Anonymous",
    description: "",
    version: "1.0.0",
    prefix: uniquePrefix(trimmed, prefixes),
    badge_colour: "E5484D",
    jokers: [],
    rarities: [],
    consumable_types: [],
    consumables: [],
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
    created_at: now,
    updated_at: now,
  };
}

export function blankDeck(taken: ReadonlySet<string>): Deck {
  const name = "New Deck";
  return finishDeck(makeDeck(uniqueToken(name, taken, "deck"), name));
}

export function newDeckFromTemplate(id: string, taken: ReadonlySet<string>): Deck | null {
  const sample = deckFromTemplate(id, "deck");
  if (!sample) return null;
  return finishDeck(deckFromTemplate(id, uniqueToken(sample.name, taken, "deck")) ?? sample);
}

export function blankVoucher(taken: ReadonlySet<string>): Voucher {
  const name = "New Voucher";
  return finishVoucher(makeVoucher(uniqueToken(name, taken, "voucher"), name, [{ kind: "hand_size", amount: 1 }]));
}

export function newVoucherFromTemplate(id: string, taken: ReadonlySet<string>): Voucher | null {
  const sample = voucherFromTemplate(id, "voucher");
  if (!sample) return null;
  return finishVoucher(voucherFromTemplate(id, uniqueToken(sample.name, taken, "voucher")) ?? sample);
}

export function blankTag(taken: ReadonlySet<string>): Tag {
  const name = "New Tag";
  return finishTag(makeTag(uniqueToken(name, taken, "tag"), name, { kind: "dollars", amount: 5 }));
}

export function newTagFromTemplate(id: string, taken: ReadonlySet<string>): Tag | null {
  const sample = tagFromTemplate(id, "tag");
  if (!sample) return null;
  return finishTag(tagFromTemplate(id, uniqueToken(sample.name, taken, "tag")) ?? sample);
}

export function blankChallenge(taken: ReadonlySet<string>): Challenge {
  const name = "New Challenge";
  return makeChallenge(uniqueToken(name, taken, "challenge"), name, []);
}

export function newChallengeFromTemplate(id: string, taken: ReadonlySet<string>): Challenge | null {
  const sample = challengeFromTemplate(id, "challenge");
  if (!sample) return null;
  return challengeFromTemplate(id, uniqueToken(sample.name, taken, "challenge"));
}

export function blankBlind(taken: ReadonlySet<string>): Blind {
  const name = "New Blind";
  return finishBlind(makeBlind(uniqueToken(name, taken, "blind"), name, [{ kind: "face" }]));
}

export function newBlindFromTemplate(id: string, taken: ReadonlySet<string>): Blind | null {
  const sample = blindFromTemplate(id, "blind");
  if (!sample) return null;
  return finishBlind(blindFromTemplate(id, uniqueToken(sample.name, taken, "blind")) ?? sample);
}

export function blankBooster(taken: ReadonlySet<string>): Booster {
  const name = "New Pack";
  return finishBooster(makeBooster(uniqueToken(name, taken, "pack"), name, { set: "Joker", only_mod: false }));
}

export function newBoosterFromTemplate(id: string, taken: ReadonlySet<string>): Booster | null {
  const sample = boosterFromTemplate(id, "pack");
  if (!sample) return null;
  return finishBooster(boosterFromTemplate(id, uniqueToken(sample.name, taken, "pack")) ?? sample);
}

export function blankEnhancement(taken: ReadonlySet<string>): Enhancement {
  const name = "New Enhancement";
  return finishEnhancement(makeEnhancement(uniqueToken(name, taken, "enhance"), name, [{ kind: "chips", amount: 30 }]));
}

export function newEnhancementFromTemplate(id: string, taken: ReadonlySet<string>): Enhancement | null {
  const sample = enhancementFromTemplate(id, "enhance");
  if (!sample) return null;
  return finishEnhancement(enhancementFromTemplate(id, uniqueToken(sample.name, taken, "enhance")) ?? sample);
}

export function blankSeal(taken: ReadonlySet<string>): Seal {
  const name = "New Seal";
  return finishSeal(makeSeal(uniqueToken(name, taken, "seal"), name, [{ kind: "dollars", amount: 3 }]));
}

export function newSealFromTemplate(id: string, taken: ReadonlySet<string>): Seal | null {
  const sample = sealFromTemplate(id, "seal");
  if (!sample) return null;
  return finishSeal(sealFromTemplate(id, uniqueToken(sample.name, taken, "seal")) ?? sample);
}

export function blankSuit(taken: ReadonlySet<string>): CustomSuit {
  const name = "New Suit";
  return makeSuit(uniqueToken(name, taken, "suit"), name);
}

export function newSuitFromTemplate(id: string, taken: ReadonlySet<string>): CustomSuit | null {
  const sample = suitFromTemplate(id, "suit");
  if (!sample) return null;
  return suitFromTemplate(id, uniqueToken(sample.name, taken, "suit"));
}

export function blankRank(taken: ReadonlySet<string>): CustomRank {
  const name = "New Rank";
  return makeRank(uniqueToken(name, taken, "rank"), name);
}

export function newRankFromTemplate(id: string, taken: ReadonlySet<string>): CustomRank | null {
  const sample = rankFromTemplate(id, "rank");
  if (!sample) return null;
  return rankFromTemplate(id, uniqueToken(sample.name, taken, "rank"));
}

export function blankSound(taken: ReadonlySet<string>): SoundAsset {
  const name = "New Sound";
  return makeSound(uniqueToken(name, taken, "sound"), name);
}

export function blankTexture(taken: ReadonlySet<string>): TexturePatch {
  return makeTexture(uniqueToken("patch", taken, "patch"));
}

export function blankEdition(taken: ReadonlySet<string>): Edition {
  const name = "New Edition";
  return finishEdition(makeEdition(uniqueToken(name, taken, "edition"), name, "foil"));
}

export function newEditionFromTemplate(id: string, taken: ReadonlySet<string>): Edition | null {
  const sample = editionFromTemplate(id, "edition");
  if (!sample) return null;
  return finishEdition(editionFromTemplate(id, uniqueToken(sample.name, taken, "edition")) ?? sample);
}

export function defaultCondition(kind: ConditionKind): Condition {
  switch (kind) {
    case "hand_type":
      return { kind, hand: "Flush", mode: "contains" };
    case "card_suit":
      return { kind, suit: "Hearts" };
    case "card_rank":
      return { kind, ranks: [14] };
    case "card_face":
      return { kind: "card_face" };
    case "hand_size":
      return { kind, op: "lte", n: 3 };
    case "no_discards_left":
      return { kind: "no_discards_left" };
    case "chance":
      return { kind, one_in: 4 };
  }
}

export function defaultEffect(kind: EffectKind, trigger?: Trigger): Effect {
  switch (kind) {
    case "chips":
      return { kind, amount: 30 };
    case "mult":
      return { kind, amount: 4 };
    case "xmult":
      return { kind, amount: 2 };
    case "dollars":
      return { kind, amount: 3 };
    case "repetitions":
      return { kind, amount: 1 };
    case "grow":
      return { kind, stat: "mult", amount: 1 };
    case "reset":
      return { kind, stat: "mult" };
    case "give_stored": {
      const allowed = trigger ? giveStoredStats(trigger) : STATS;
      return { kind, stat: allowed[0] ?? "dollars" };
    }
  }
}

export function emptyRule(trigger: Trigger = "hand_scored"): Rule {
  const spec = triggerSpec(trigger);
  return { trigger, conditions: [], effects: [defaultEffect(spec.effects[0], trigger)] };
}

export function coerceRule(rule: Rule, trigger: Trigger): Rule {
  const spec = triggerSpec(trigger);
  const allowed = giveStoredStats(trigger);
  const conditions = rule.conditions.filter((c) => spec.conditions.includes(c.kind));
  const effects: Effect[] = [];
  for (const effect of rule.effects) {
    if (!spec.effects.includes(effect.kind)) continue;
    if (effect.kind !== "give_stored") {
      effects.push(effect);
      continue;
    }
    if (allowed.includes(effect.stat)) effects.push(effect);
    else if (allowed[0]) effects.push({ kind: "give_stored", stat: allowed[0] });
  }
  if (effects.length === 0) effects.push(defaultEffect(spec.effects[0], trigger));
  return { trigger, conditions, effects };
}

interface TemplateDef {
  id: string;
  name: string;
  blurb: string;
  rarity: 1 | 2 | 3 | 4;
  cost: number;
  placeholder: { bg: string; fg: string; glyph: string };
  rules: Rule[];
  stored?: StoredCounters;
}

const TEMPLATE_DEFS: TemplateDef[] = [
  {
    id: "plus_mult",
    name: "+4 Mult",
    blurb: "Add mult whenever a hand scores",
    rarity: 1,
    cost: 4,
    placeholder: { bg: "4A1C24", fg: "FF8B8B", glyph: "4" },
    rules: [{ trigger: "hand_scored", conditions: [], effects: [{ kind: "mult", amount: 4 }] }],
  },
  {
    id: "flush_fan",
    name: "Flush Fan",
    blurb: "Add mult if the played hand contains a flush",
    rarity: 1,
    cost: 5,
    placeholder: { bg: "1E3A2F", fg: "95EBBA", glyph: "F" },
    rules: [
      {
        trigger: "hand_scored",
        conditions: [{ kind: "hand_type", hand: "Flush", mode: "contains" }],
        effects: [{ kind: "mult", amount: 4 }],
      },
    ],
  },
  {
    id: "face_value",
    name: "Face Value",
    blurb: "Add chips for each scored face card",
    rarity: 1,
    cost: 4,
    placeholder: { bg: "1A2C4A", fg: "A9D0FF", glyph: "J" },
    rules: [
      {
        trigger: "card_scored",
        conditions: [{ kind: "card_face" }],
        effects: [{ kind: "chips", amount: 30 }],
      },
    ],
  },
  {
    id: "lucky_charm",
    name: "Lucky Charm",
    blurb: "1 in 4 chance for X2 mult",
    rarity: 2,
    cost: 6,
    placeholder: { bg: "3D2A12", fg: "FFE097", glyph: "★" },
    rules: [
      {
        trigger: "hand_scored",
        conditions: [{ kind: "chance", one_in: 4 }],
        effects: [{ kind: "xmult", amount: 2 }],
      },
    ],
  },
  {
    id: "echo",
    name: "Echo",
    blurb: "Retrigger scored aces",
    rarity: 2,
    cost: 5,
    placeholder: { bg: "2A2140", fg: "E0D4FF", glyph: "A" },
    rules: [
      {
        trigger: "retrigger_scored",
        conditions: [{ kind: "card_rank", ranks: [14] }],
        effects: [{ kind: "repetitions", amount: 1 }],
      },
    ],
  },
  {
    id: "piggy_bank",
    name: "Piggy Bank",
    blurb: "Earn $3 at the end of the round",
    rarity: 1,
    cost: 5,
    placeholder: { bg: "3A3018", fg: "F2B93B", glyph: "$" },
    rules: [{ trigger: "end_of_round", conditions: [], effects: [{ kind: "dollars", amount: 3 }] }],
  },
  {
    id: "snowball",
    name: "Snowball",
    blurb: "Gains +1 Mult each hand, then gives that Mult",
    rarity: 1,
    cost: 5,
    placeholder: { bg: "3A2418", fg: "FFB089", glyph: "S" },
    stored: { chips: null, mult: 0, xmult: null, dollars: null },
    rules: [
      {
        trigger: "hand_scored",
        conditions: [],
        effects: [
          { kind: "grow", stat: "mult", amount: 1 },
          { kind: "give_stored", stat: "mult" },
        ],
      },
    ],
  },
  {
    id: "ice_cube",
    name: "Ice Cube",
    blurb: "Starts at X3 Mult, gives it, and loses X0.25 at the end of the round",
    rarity: 2,
    cost: 6,
    placeholder: { bg: "163246", fg: "B9E6FF", glyph: "I" },
    stored: { chips: null, mult: null, xmult: 3, dollars: null },
    rules: [
      { trigger: "hand_scored", conditions: [], effects: [{ kind: "give_stored", stat: "xmult" }] },
      { trigger: "end_of_round", conditions: [], effects: [{ kind: "grow", stat: "xmult", amount: -0.25 }] },
    ],
  },
  {
    id: "collector",
    name: "Collector",
    blurb: "Gains $1 for each discarded face card and pays out at the end of the round",
    rarity: 2,
    cost: 6,
    placeholder: { bg: "3A3018", fg: "F2D48A", glyph: "C" },
    stored: { chips: null, mult: null, xmult: null, dollars: 0 },
    rules: [
      {
        trigger: "card_discarded",
        conditions: [{ kind: "card_face" }],
        effects: [{ kind: "grow", stat: "dollars", amount: 1 }],
      },
      { trigger: "end_of_round", conditions: [], effects: [{ kind: "give_stored", stat: "dollars" }] },
    ],
  },
];

export function templateChoices(): { id: string; name: string; blurb: string }[] {
  return TEMPLATE_DEFS.map(({ id, name, blurb }) => ({ id, name, blurb }));
}

function finishJoker(joker: CustomJoker): CustomJoker {
  joker.stored = joker.stored ?? emptyStored();
  syncStored(joker);
  if (joker.description_auto) joker.description = describeJoker(joker);
  return joker;
}

export function blankJoker(taken: ReadonlySet<string>): CustomJoker {
  const name = "New Joker";
  return finishJoker({
    key: uniqueToken(name, taken, "joker"),
    name,
    rarity: 1,
    cost: 4,
    blueprint_compat: true,
    eternal_compat: true,
    perishable_compat: true,
    description: [],
    description_auto: true,
    placeholder: { bg: "252A33", fg: "F1F2F4", glyph: "★" },
    has_art: false,
    rules: [],
    stored: emptyStored(),
  });
}

export function jokerFromTemplate(id: string, taken: ReadonlySet<string>): CustomJoker | null {
  const def = TEMPLATE_DEFS.find((t) => t.id === id);
  if (!def) return null;
  return finishJoker({
    key: uniqueToken(def.name, taken, "joker"),
    name: def.name,
    rarity: def.rarity,
    cost: def.cost,
    blueprint_compat: true,
    eternal_compat: true,
    perishable_compat: true,
    description: [],
    description_auto: true,
    placeholder: { ...def.placeholder },
    has_art: false,
    rules: structuredClone(def.rules),
    stored: structuredClone(def.stored ?? emptyStored()),
  });
}

interface CardTemplateDef {
  id: string;
  name: string;
  blurb: string;
  set: VanillaSet;
  cost: number;
  placeholder: { bg: string; fg: string; glyph: string };
  select: { min: number; max: number };
  actions: Action[];
}

const CARD_TEMPLATES: CardTemplateDef[] = [
  {
    id: "gild",
    name: "Gild",
    blurb: "One selected card becomes a Gold card with a Gold seal",
    set: "Tarot",
    cost: 3,
    placeholder: { bg: "4A3A12", fg: "F2D48A", glyph: "G" },
    select: { min: 1, max: 1 },
    actions: [
      { kind: "enhance", enhancement: { source: "vanilla", key: "m_gold" } },
      { kind: "add_seal", seal: { source: "vanilla", key: "Gold" } },
    ],
  },
  {
    id: "repaint",
    name: "Repaint",
    blurb: "Up to 3 selected cards become Hearts",
    set: "Tarot",
    cost: 3,
    placeholder: { bg: "4A1C2A", fg: "FFB3C7", glyph: "H" },
    select: { min: 1, max: 3 },
    actions: [{ kind: "set_suit", suit: "Hearts" }],
  },
  {
    id: "windfall",
    name: "Windfall",
    blurb: "Gain $10",
    set: "Tarot",
    cost: 4,
    placeholder: { bg: "3A3018", fg: "F2B93B", glyph: "$" },
    select: { min: 0, max: 0 },
    actions: [{ kind: "money", amount: 10 }],
  },
  {
    id: "stargaze",
    name: "Stargaze",
    blurb: "Level up your most played hand",
    set: "Planet",
    cost: 3,
    placeholder: { bg: "14283F", fg: "9ECAFF", glyph: "★" },
    select: { min: 0, max: 0 },
    actions: [{ kind: "level_up_hand", hand: "most_played", levels: 1 }],
  },
  {
    id: "summon",
    name: "Summon",
    blurb: "Create a random Joker",
    set: "Spectral",
    cost: 4,
    placeholder: { bg: "241838", fg: "D7C4FF", glyph: "+" },
    select: { min: 0, max: 0 },
    actions: [{ kind: "create", set: "Joker", count: 1 }],
  },
];

export function cardTemplateChoices(): { id: string; name: string; blurb: string }[] {
  return CARD_TEMPLATES.map(({ id, name, blurb }) => ({ id, name, blurb }));
}

function finishConsumable(card: CustomConsumable): CustomConsumable {
  if (card.description_auto) card.description = describeConsumable(card);
  return card;
}

export function blankConsumable(taken: ReadonlySet<string>): CustomConsumable {
  const name = "New Card";
  return finishConsumable({
    key: uniqueToken(name, taken, "card"),
    name,
    set: "Tarot",
    cost: 3,
    description: [],
    description_auto: true,
    placeholder: { bg: "2A2438", fg: "F1F2F4", glyph: "C" },
    has_art: false,
    select: { min: 0, max: 0 },
    actions: [{ kind: "money", amount: 5 }],
  });
}

export function consumableFromTemplate(id: string, taken: ReadonlySet<string>): CustomConsumable | null {
  const def = CARD_TEMPLATES.find((item) => item.id === id);
  if (!def) return null;
  return finishConsumable({
    key: uniqueToken(def.name, taken, "card"),
    name: def.name,
    set: def.set,
    cost: def.cost,
    description: [],
    description_auto: true,
    placeholder: { ...def.placeholder },
    has_art: false,
    select: { ...def.select },
    actions: structuredClone(def.actions),
  });
}

export function blankRarity(taken: ReadonlySet<string>): CustomRarity {
  const name = "New rarity";
  return { key: uniqueToken(name, taken, "rarity"), name, badge_colour: "8A2BE2", weight: 0.05 };
}

export function blankConsumableType(taken: ReadonlySet<string>): CustomConsumableType {
  const name = "New card type";
  return {
    key: uniqueToken(name, taken, "type"),
    name,
    primary_colour: "3D8BFF",
    secondary_colour: "9EC1FF",
    shop_rate: 2,
  };
}

export function defaultAction(kind: ActionKind, selectMax: number): Action {
  switch (kind) {
    case "enhance":
      return { kind, enhancement: { ...GOLD_ENHANCEMENT } };
    case "set_suit":
      return { kind, suit: "Hearts" };
    case "rank_up":
      return { kind, amount: 1 };
    case "add_seal":
      return { kind, seal: { ...GOLD_SEAL } };
    case "add_edition":
      return { kind, edition: { ...FOIL_EDITION }, target: selectMax >= 1 ? "selected" : "random_joker" };
    case "destroy_selected":
      return { kind: "destroy_selected" };
    case "copy_selected":
      return { kind, copies: 1 };
    case "money":
      return { kind, amount: 10 };
    case "double_money":
      return { kind, max: 20 };
    case "level_up_hand":
      return { kind, hand: "most_played", levels: 1 };
    case "create":
      return { kind, set: "Joker", count: 1 };
  }
}

function joinAnd(parts: string[]): string {
  if (parts.length <= 1) return parts[0] ?? "";
  if (parts.length === 2) return `${parts[0]} and ${parts[1]}`;
  return `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;
}

function formatAmount(n: number): string {
  if (!Number.isFinite(n)) return "0";
  const rounded = Math.round(n * 100) / 100;
  return String(rounded);
}

function signed(n: number): string {
  return n >= 0 ? `+${formatAmount(n)}` : formatAmount(n);
}

function attention(text: string): string {
  return `{C:attention}${text}{}`;
}

function article(text: string): string {
  return /^[AEIOU]/i.test(text) ? "an" : "a";
}

function suitSingular(suit: string): string {
  return suit.endsWith("s") ? suit.slice(0, -1) : suit;
}

function rankPhrase(ranks: number[]): string {
  const labels = [...ranks]
    .filter((r) => RANK_NAME[r])
    .sort((a, b) => a - b)
    .map((r) => RANK_NAME[r]);
  return joinAnd(labels);
}

function cardNoun(conditions: Condition[]): string {
  let suit = "";
  let ranks = "";
  let face = false;
  for (const c of conditions) {
    if (c.kind === "card_suit") suit = suitSingular(c.suit);
    else if (c.kind === "card_rank") ranks = rankPhrase(c.ranks);
    else if (c.kind === "card_face") face = true;
  }
  const parts = [suit, face ? "face card" : "", ranks].filter(Boolean);
  return parts.length ? parts.join(" ") : "card";
}

function wrapCard(noun: string): string {
  return noun === "card" ? "card" : attention(noun);
}

function handPhrases(conditions: Condition[]): string[] {
  const out: string[] = [];
  for (const c of conditions) {
    if (c.kind === "hand_type") {
      const hand = attention(c.hand);
      out.push(
        c.mode === "is"
          ? `the played hand is ${article(c.hand)} ${hand}`
          : `the played hand contains ${article(c.hand)} ${hand}`,
      );
    } else if (c.kind === "hand_size") {
      out.push(c.op === "lte" ? `${c.n} or fewer cards are played` : `${c.n} or more cards are played`);
    } else if (c.kind === "no_discards_left") {
      out.push("no discards are left");
    }
  }
  return out;
}

function isScaling(effect: Effect): effect is Extract<Effect, { kind: "grow" | "reset" | "give_stored" }> {
  return effect.kind === "grow" || effect.kind === "reset" || effect.kind === "give_stored";
}

function effectPhrase(effect: Effect, money: "signed" | "plain"): string {
  switch (effect.kind) {
    case "chips":
      return `{C:chips}${signed(effect.amount)}{} Chips`;
    case "mult":
      return `{C:mult}${signed(effect.amount)}{} Mult`;
    case "xmult":
      return `{X:mult,C:white}X${formatAmount(effect.amount)}{} Mult`;
    case "dollars":
      if (money === "plain") {
        const n = effect.amount;
        return n < 0 ? `{C:money}-$${formatAmount(Math.abs(n))}{}` : `{C:money}$${formatAmount(n)}{}`;
      }
      return effect.amount < 0
        ? `{C:money}-$${formatAmount(Math.abs(effect.amount))}{}`
        : `{C:money}+$${formatAmount(effect.amount)}{}`;
    case "repetitions":
      return effect.amount === 1 ? "1 extra time" : `${formatAmount(effect.amount)} extra times`;
    case "grow":
    case "reset":
    case "give_stored":
      return "";
  }
}

function scalingPhrase(effect: Extract<Effect, { kind: "grow" | "reset" | "give_stored" }>, trigger: Trigger): string {
  if (effect.kind === "grow") {
    const abs = formatAmount(Math.abs(effect.amount));
    const verb = effect.amount < 0 ? "loses" : "gains";
    const sign = effect.amount < 0 ? "" : "+";
    if (effect.stat === "xmult") return `${verb} {X:mult,C:white}X${abs}{} Mult`;
    if (effect.stat === "dollars") return `${verb} {C:money}${sign}$${abs}{}`;
    if (effect.stat === "chips") return `${verb} {C:chips}${sign}${abs}{} Chips`;
    return `${verb} {C:mult}${sign}${abs}{} Mult`;
  }
  if (effect.kind === "reset") {
    if (effect.stat === "xmult") return "resets its {X:mult,C:white}XMult{}";
    if (effect.stat === "dollars") return "resets its {C:money}${}";
    if (effect.stat === "chips") return "resets its {C:chips}Chips{}";
    return "resets its {C:mult}Mult{}";
  }
  const verb = trigger === "end_of_round" && effect.stat === "dollars" ? "pays its" : "gives its";
  if (effect.stat === "xmult") return `${verb} {X:mult,C:white}XMult{}`;
  if (effect.stat === "dollars") return `${verb} {C:money}\${}`;
  if (effect.stat === "chips") return `${verb} {C:chips}Chips{}`;
  return `${verb} {C:mult}Mult{}`;
}

function scaleTiming(rule: Rule): string {
  const noun = wrapCard(cardNoun(rule.conditions));
  switch (rule.trigger) {
    case "before_scoring":
      return "before the hand scores";
    case "hand_scored":
      return "when a hand is played";
    case "card_scored":
      return `for each scored ${noun}`;
    case "card_held":
      return `for each ${noun} held in hand`;
    case "card_discarded":
      return `for each discarded ${noun}`;
    case "blind_selected":
      return "when a blind is selected";
    case "end_of_round":
      return "at end of round";
    case "retrigger_scored":
      return "";
  }
}

function chanceMarkup(counter: { n: number }): string {
  const slot = counter.n;
  counter.n += 1;
  // #1# is the game's probability. Each chance condition takes the next #N#.
  return `{C:green}#1# in #${slot}#{}`;
}

function classicSentence(rule: Rule, chanceText: string): string | null {
  const classic = rule.effects.filter((effect) => !isScaling(effect));
  if (classic.length === 0) return null;
  const hands = handPhrases(rule.conditions);
  const handTail = hands.length ? ` if ${joinAnd(hands)}` : "";
  const ruled: Rule = { ...rule, effects: classic };

  if (ruled.trigger === "retrigger_scored") {
    const extra = classic.reduce((sum, e) => sum + (e.kind === "repetitions" ? e.amount : 0), 0);
    const noun = wrapCard(cardNoun(ruled.conditions));
    let line = `Retrigger each scored ${noun}`;
    if (extra > 1) line += ` ${attention(formatAmount(extra))} extra times`;
    else if (extra < 1) line = `No retrigger for each scored ${noun}`;
    line += handTail;
    if (chanceText) {
      const lower = line.charAt(0).toLowerCase() + line.slice(1);
      return `${chanceText} to ${lower}`;
    }
    return line;
  }

  if (ruled.trigger === "card_discarded" || ruled.trigger === "blind_selected" || ruled.trigger === "end_of_round") {
    const money = joinAnd(classic.filter((e) => e.kind === "dollars").map((e) => effectPhrase(e, "plain")));
    const payout = money || "nothing";
    if (ruled.trigger === "card_discarded") {
      const noun = wrapCard(cardNoun(ruled.conditions));
      const core = `earn ${payout} for each discarded ${noun}`;
      return chanceText ? `${chanceText} to ${core}` : `Earn ${payout} for each discarded ${noun}`;
    }
    if (ruled.trigger === "blind_selected") {
      return chanceText
        ? `${chanceText} to earn ${payout} when a blind is selected`
        : `Earn ${payout} when a blind is selected`;
    }
    const core = `Earn ${payout} at end of round${handTail}`;
    return chanceText ? `${chanceText} to earn ${payout} at end of round${handTail}` : core;
  }

  const gains = joinAnd(classic.map((e) => effectPhrase(e, "signed")).filter(Boolean)) || "nothing";
  if (ruled.trigger === "card_scored" || ruled.trigger === "card_held") {
    const noun = wrapCard(cardNoun(ruled.conditions));
    const where = ruled.trigger === "card_scored" ? "scored" : "held in hand";
    const held = ruled.trigger === "card_held" ? ` for each ${noun} held in hand` : ` for each scored ${noun}`;
    if (chanceText) return `${chanceText} for ${gains}${held}${handTail}`.replace("  ", " ");
    if (ruled.trigger === "card_held") return `${gains} for each ${noun} ${where}${handTail}`;
    return `${gains}${held}${handTail}`;
  }

  if (ruled.trigger === "before_scoring") return null;
  if (chanceText) return `${chanceText} for ${gains}${handTail}`;
  return `${gains}${handTail}`;
}

function scalingSentence(rule: Rule, chanceText: string): string | null {
  const phrases = rule.effects.filter(isScaling).map((effect) => scalingPhrase(effect, rule.trigger));
  if (!phrases.length) return null;
  const hands = handPhrases(rule.conditions);
  const handTail = hands.length ? ` if ${joinAnd(hands)}` : "";
  const timing = scaleTiming(rule);
  let line = `This Joker ${joinAnd(phrases)}`;
  if (timing) line += ` ${timing}`;
  line += handTail;
  if (!chanceText) return line;
  return `${chanceText} ${line.charAt(0).toLowerCase()}${line.slice(1)}`;
}

function describeRule(rule: Rule, counter: { n: number }): string[] {
  const chances = rule.conditions.filter((c) => c.kind === "chance");
  const chanceText = chances.length ? `${joinAnd(chances.map(() => chanceMarkup(counter)))} chance` : "";
  const lines = [classicSentence(rule, chanceText), scalingSentence(rule, chanceText)].filter((line): line is string => !!line);
  return lines.length ? lines : ["Does nothing"];
}

function usedCounterStats(joker: CustomJoker): Stat[] {
  const mentioned = new Set(statsUsedByRules(joker.rules ?? []));
  return STATS.filter((stat) => mentioned.has(stat) && joker.stored?.[stat] != null);
}

function currentlyLine(stat: Stat, slot: number): string {
  const n = `#${slot}#`;
  switch (stat) {
    case "chips":
      return `{C:inactive}(Currently {C:chips}+${n}{C:inactive} Chips){}`;
    case "mult":
      return `{C:inactive}(Currently {C:mult}+${n}{C:inactive} Mult){}`;
    case "xmult":
      return `{C:inactive}(Currently {X:mult,C:white}X${n}{C:inactive} Mult){}`;
    case "dollars":
      return `{C:inactive}(Currently {C:money}$${n}{C:inactive}){}`;
  }
}

export function describeJoker(joker: CustomJoker): string[] {
  if (!joker.rules?.length) return [];
  const counter = { n: 2 };
  const lines = joker.rules.flatMap((rule) => describeRule(rule, counter));
  for (const stat of usedCounterStats(joker)) {
    lines.push(currentlyLine(stat, counter.n));
    counter.n += 1;
  }
  return lines;
}

export function jokerPreviewLines(joker: CustomJoker): string[] {
  const lines = joker.description_auto ? describeJoker(joker) : (joker.description ?? []);
  if (!joker.description_auto) return lines;
  let slot = 2;
  for (const rule of joker.rules ?? []) {
    for (const condition of rule.conditions ?? []) {
      if (condition.kind === "chance") slot += 1;
    }
  }
  const values = new Map<number, string>();
  for (const stat of usedCounterStats(joker)) {
    const value = joker.stored?.[stat];
    if (value != null) values.set(slot, formatAmount(value));
    slot += 1;
  }
  return lines.map((line) => {
    let next = line;
    for (const [index, value] of values) next = next.replaceAll(`#${index}#`, value);
    return next;
  });
}

function selectionPhrase(select: { min: number; max: number }): string {
  const min = Math.max(0, select.min);
  const max = Math.max(min, select.max);
  if (max <= 1) return `{C:attention}${Math.max(min, 1)}{} selected card`;
  if (min <= 1) return `up to {C:attention}${max}{} selected cards`;
  if (min === max) return `{C:attention}${min}{} selected cards`;
  return `{C:attention}${min}{} to {C:attention}${max}{} selected cards`;
}

function refText(kind: "enhancement" | "seal" | "edition", ref: ItemRef, mod?: CreatorMod): string {
  if (!ref || (ref.source !== "vanilla" && ref.source !== "mod")) return "card";
  return itemLabel(mod ?? {}, kind, ref);
}

function describeAction(action: Action, select: { min: number; max: number }, mod?: CreatorMod): string {
  const picked = selectionPhrase(select);
  switch (action.kind) {
    case "enhance": {
      const name = refText("enhancement", action.enhancement, mod);
      const label = action.enhancement?.source === "vanilla" ? `${name} Cards` : name;
      return `Enhances ${picked} to ${attention(label)}`;
    }
    case "set_suit":
      return `Converts ${picked} to ${attention(action.suit)}`;
    case "rank_up":
      return action.amount === 1
        ? `Increases the rank of ${picked} by ${attention("1")}, up to Ace`
        : `Increases the rank of ${picked} by ${attention(formatAmount(action.amount))}, up to Ace`;
    case "add_seal": {
      const name = refText("seal", action.seal, mod);
      return `Adds a ${attention(name)} to ${picked}`;
    }
    case "add_edition": {
      const name = refText("edition", action.edition, mod);
      return action.target === "random_joker"
        ? `Adds ${attention(name)} to a random Joker`
        : `Adds ${attention(name)} to ${picked}`;
    }
    case "destroy_selected":
      return `Destroys ${picked}`;
    case "copy_selected":
      return action.copies === 1
        ? `Copies ${picked} into your hand and deck`
        : `Makes ${attention(formatAmount(action.copies))} copies of ${picked}`;
    case "money":
      return action.amount < 0
        ? `Loses {C:money}$${formatAmount(Math.abs(action.amount))}{}`
        : `Gives {C:money}$${formatAmount(action.amount)}{}`;
    case "double_money":
      return `Doubles your money, up to {C:money}$${formatAmount(action.max)}{}`;
    case "level_up_hand": {
      const times = action.levels === 1 ? "" : ` ${attention(formatAmount(action.levels))} times`;
      return action.hand === "most_played"
        ? `Levels up your most played hand${times}`
        : `Levels up ${attention(action.hand)}${times}`;
    }
    case "create": {
      const label = action.set === "Joker" ? "Joker" : action.set;
      return action.count === 1
        ? `Creates a random ${attention(label)}`
        : `Creates up to ${attention(formatAmount(action.count))} random ${attention(label)} cards`;
    }
  }
}

export function describeConsumable(card: CustomConsumable, mod?: CreatorMod): string[] {
  if (!card.actions?.length) return [];
  return card.actions.map((action) => describeAction(action, card.select ?? { min: 0, max: 0 }, mod));
}

export type TextStyle = "plain" | "mult" | "chips" | "money" | "attention" | "green" | "xmult" | "inactive";

export interface TextSeg {
  text: string;
  style: TextStyle;
}

function styleFromTag(body: string): TextStyle {
  const tag = body.trim();
  if (!tag) return "plain";
  if (/X:\s*mult/i.test(tag)) return "xmult";
  const color = tag.match(/C:\s*([a-z]+)/i);
  if (!color) return "plain";
  switch (color[1].toLowerCase()) {
    case "mult":
      return "mult";
    case "chips":
      return "chips";
    case "money":
      return "money";
    case "attention":
      return "attention";
    case "green":
      return "green";
    case "inactive":
      return "inactive";
    default:
      return "plain";
  }
}

export function parseBalatroText(input: string): TextSeg[] {
  const segs: TextSeg[] = [];
  const re = /\{([^{}]*)\}/g;
  let style: TextStyle = "plain";
  let last = 0;
  for (const match of input.matchAll(re)) {
    const idx = match.index ?? 0;
    if (idx > last) segs.push({ text: input.slice(last, idx), style });
    style = styleFromTag(match[1] ?? "");
    last = idx + match[0].length;
  }
  if (last < input.length) segs.push({ text: input.slice(last), style });
  return segs.filter((s) => s.text.length > 0);
}

export function renderJokerArt(
  width: number,
  height: number,
  source: CanvasImageSource | null,
  sourceWidth: number,
  sourceHeight: number,
  placeholder: { bg: string; fg: string; glyph: string },
): string {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("art: couldn't draw");
  if (!source || sourceWidth <= 0 || sourceHeight <= 0) {
    ctx.fillStyle = cssHex(placeholder.bg, "1F232A");
    ctx.fillRect(0, 0, width, height);
    ctx.fillStyle = cssHex(placeholder.fg, "F1F2F4");
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    const glyph = placeholder.glyph.trim() || "?";
    ctx.font = `700 ${Math.round(height * 0.42)}px "Segoe UI Emoji", "Segoe UI", sans-serif`;
    ctx.fillText(glyph, width / 2, height / 2);
    return canvas.toDataURL("image/png");
  }
  const pixelArt = sourceWidth <= 142 && sourceHeight <= 190;
  ctx.imageSmoothingEnabled = !pixelArt;
  if (!pixelArt) ctx.imageSmoothingQuality = "high";
  const scale = Math.max(width / sourceWidth, height / sourceHeight);
  const dw = sourceWidth * scale;
  const dh = sourceHeight * scale;
  ctx.drawImage(source, (width - dw) / 2, (height - dh) / 2, dw, dh);
  return canvas.toDataURL("image/png");
}

function fail(field: string, message: string): never {
  throw `${field}: ${message}`;
}

function normHex(field: string, value: unknown): string {
  const raw = String(value ?? "")
    .trim()
    .replace(/^#/, "");
  if (!/^[0-9A-Fa-f]{6}$/.test(raw)) fail(field, "use 6 hex digits, no hash");
  return raw.toUpperCase();
}

function isPokerHand(value: string): value is PokerHand {
  return (POKER_HANDS as string[]).includes(value);
}

function isSuit(value: string): value is Suit {
  return (SUITS as readonly string[]).includes(value);
}

function checkRule(rule: Rule, index: number, ruleIndex: number): void {
  const field = `jokers[${index}].rules`;
  const spec = TRIGGERS.find((t) => t.id === rule.trigger);
  if (!spec) fail(field, `unknown trigger on rule ${ruleIndex + 1}`);
  if (!Array.isArray(rule.conditions) || !Array.isArray(rule.effects)) {
    fail(field, `rule ${ruleIndex + 1} needs conditions and effects`);
  }
  rule.conditions.forEach((c, ci) => {
    if (!spec.conditions.includes(c.kind)) {
      fail(field, `${c.kind} is not allowed when ${spec.when}`);
    }
    if (c.kind === "hand_type") {
      if (!isPokerHand(c.hand)) fail(field, `rule ${ruleIndex + 1} has an unknown hand`);
      if (c.mode !== "is" && c.mode !== "contains") fail(field, `rule ${ruleIndex + 1} has a bad hand match`);
    } else if (c.kind === "card_suit") {
      if (!isSuit(c.suit)) fail(field, `rule ${ruleIndex + 1} has an unknown suit`);
    } else if (c.kind === "card_rank") {
      if (!Array.isArray(c.ranks) || c.ranks.length === 0) fail(field, "pick at least one rank");
      if (c.ranks.some((r) => !Number.isInteger(r) || r < 2 || r > 14)) {
        fail(field, "ranks must be from 2 to Ace");
      }
      rule.conditions[ci] = { kind: "card_rank", ranks: [...new Set(c.ranks)].sort((a, b) => a - b) };
    } else if (c.kind === "hand_size") {
      if (c.op !== "lte" && c.op !== "gte") fail(field, `rule ${ruleIndex + 1} has a bad size comparison`);
      if (!Number.isInteger(c.n) || c.n < 1 || c.n > 5) fail(field, "cards played must be from 1 to 5");
    } else if (c.kind === "chance") {
      if (!Number.isInteger(c.one_in) || c.one_in < 2 || c.one_in > 1000) {
        fail(field, "chance must be a 1 in N from 2 to 1000");
      }
    }
  });
  rule.effects.forEach((e) => {
    if (!spec.effects.includes(e.kind)) fail(field, `${e.kind} is not allowed when ${spec.when}`);
    if (e.kind === "grow") {
      if (!isStat(e.stat)) fail(field, "unknown counter");
      if (typeof e.amount !== "number" || !Number.isFinite(e.amount)) fail(field, "grow amount must be a finite number");
      return;
    }
    if (e.kind === "reset" || e.kind === "give_stored") {
      if (!isStat(e.stat)) fail(field, "unknown counter");
      if (e.kind === "give_stored" && !spec.giveStored.includes(e.stat)) {
        fail(field, `give_stored ${e.stat} is not allowed when ${spec.when}`);
      }
      return;
    }
    if (typeof e.amount !== "number" || !Number.isFinite(e.amount)) fail(field, "effect amount must be a finite number");
    if (e.kind === "xmult" && !(e.amount > 0)) fail(field, "xmult must be greater than 0");
    if (e.kind === "repetitions" && (!Number.isInteger(e.amount) || e.amount < 1 || e.amount > 10)) {
      fail(field, "retriggers must be a whole number from 1 to 10");
    }
  });
}

function checkStored(joker: CustomJoker, base: string): void {
  const stored = joker.stored ?? emptyStored();
  joker.stored = {
    chips: typeof stored.chips === "number" ? stored.chips : null,
    mult: typeof stored.mult === "number" ? stored.mult : null,
    xmult: typeof stored.xmult === "number" ? stored.xmult : null,
    dollars: typeof stored.dollars === "number" ? stored.dollars : null,
  };
  const used = new Set(statsUsedByRules(joker.rules));
  for (const stat of STATS) {
    const value = joker.stored[stat];
    if (used.has(stat)) {
      if (typeof value !== "number" || !Number.isFinite(value)) fail(`${base}.stored.${stat}`, "set a starting value");
    } else {
      joker.stored[stat] = null;
    }
  }
}

function isVanillaSet(value: string): value is VanillaSet {
  return VANILLA_SETS.some((item) => item.id === value);
}

function checkCreateSet(set: string, typeKeys: ReadonlySet<string>, field: string): string {
  if (set === "Tarot" || set === "Planet" || set === "Spectral" || set === "Joker") return set;
  const key = set.trim().toLowerCase();
  if (!typeKeys.has(key)) fail(field, "unknown set");
  return key;
}

function checkAction(action: Action, index: number, actionIndex: number, selectMax: number, typeKeys: ReadonlySet<string>, mod: CreatorMod): void {
  const field = `consumables[${index}].actions`;
  const label = `action ${actionIndex + 1}`;
  if (!action || typeof action !== "object") fail(field, `${label} is missing`);
  if (actionNeedsSelection(action) && selectMax < 1) fail(field, `${action.kind} needs a selection`);
  switch (action.kind) {
    case "enhance":
      checkItemRef(`${field}[${actionIndex}].enhancement`, action.enhancement, "enhancement", mod);
      return;
    case "set_suit":
      if (!isSuit(action.suit)) fail(field, `${label} has an unknown suit`);
      return;
    case "rank_up":
      if (!Number.isInteger(action.amount) || action.amount < 1 || action.amount > 12) {
        fail(field, "rank up must be a whole number from 1 to 12");
      }
      return;
    case "add_seal":
      checkItemRef(`${field}[${actionIndex}].seal`, action.seal, "seal", mod);
      return;
    case "add_edition":
      checkItemRef(`${field}[${actionIndex}].edition`, action.edition, "edition", mod);
      if (action.target !== "selected" && action.target !== "random_joker") fail(field, `${label} has an unknown target`);
      if (action.target === "selected" && selectMax < 1) fail(field, "adding an edition to selected cards needs a selection");
      return;
    case "destroy_selected":
    case "copy_selected":
      if (action.kind === "copy_selected" && (!Number.isInteger(action.copies) || action.copies < 1 || action.copies > 5)) {
        fail(field, "copies must be a whole number from 1 to 5");
      }
      return;
    case "money":
      if (!Number.isInteger(action.amount) || action.amount < -50 || action.amount > 100) {
        fail(field, "money must be a whole number from -50 to 100");
      }
      return;
    case "double_money":
      if (!Number.isInteger(action.max) || action.max < 1 || action.max > 100) {
        fail(field, "the money cap must be a whole number from 1 to 100");
      }
      return;
    case "level_up_hand":
      if (action.hand !== "most_played" && !isPokerHand(action.hand)) fail(field, `${label} has an unknown hand`);
      if (!Number.isInteger(action.levels) || action.levels < 1 || action.levels > 10) {
        fail(field, "levels must be a whole number from 1 to 10");
      }
      return;
    case "create":
      if (!Number.isInteger(action.count) || action.count < 1 || action.count > 5) {
        fail(field, "create count must be a whole number from 1 to 5");
      }
      action.set = checkCreateSet(String(action.set ?? ""), typeKeys, field);
      return;
    default:
      fail(field, `${label} is not a known action`);
  }
}

function checkConsumable(card: CustomConsumable, index: number, keys: Set<string>, typeKeys: ReadonlySet<string>, mod: CreatorMod): void {
  const base = `consumables[${index}]`;
  if (!card || typeof card !== "object") fail(base, "expected a card");
  card.name = String(card.name ?? "").trim();
  if (!card.name) fail(`${base}.name`, "name is required");
  if (card.name.length > 64) fail(`${base}.name`, "name is too long");
  card.key = String(card.key ?? "").trim().toLowerCase();
  if (!ID_RE.test(card.key)) fail(`${base}.key`, "must match [a-z0-9_]{1,32}");
  if (keys.has(card.key)) fail(`${base}.key`, "key is already used in this mod");
  keys.add(card.key);
  const set = String(card.set ?? "");
  if (isVanillaSet(set)) card.set = set;
  else {
    const key = set.trim().toLowerCase();
    if (!typeKeys.has(key)) fail(`${base}.set`, "unknown card set");
    card.set = key;
  }
  if (!Number.isInteger(card.cost) || card.cost < 1 || card.cost > 20) {
    fail(`${base}.cost`, "cost must be a whole number from 1 to 20");
  }
  if (!card.placeholder || typeof card.placeholder !== "object") {
    fail(`${base}.placeholder`, "placeholder needs a background, glyph, and foreground");
  }
  card.placeholder.bg = normHex(`${base}.placeholder.bg`, card.placeholder.bg);
  card.placeholder.fg = normHex(`${base}.placeholder.fg`, card.placeholder.fg);
  const glyph = String(card.placeholder.glyph ?? "").trim();
  if ([...glyph].length > 8) fail(`${base}.placeholder.glyph`, "glyph is too long");
  card.placeholder.glyph = glyph || "?";
  if (!card.select || typeof card.select !== "object") fail(`${base}.select`, "set a minimum and maximum");
  if (!Number.isInteger(card.select.min) || card.select.min < 0 || card.select.min > 5) {
    fail(`${base}.select`, "minimum must be a whole number from 0 to 5");
  }
  if (!Number.isInteger(card.select.max) || card.select.max < 0 || card.select.max > 5) {
    fail(`${base}.select`, "maximum must be a whole number from 0 to 5");
  }
  if (card.select.min > card.select.max) fail(`${base}.select`, "minimum cannot be above the maximum");
  if (!Array.isArray(card.actions) || card.actions.length === 0) fail(`${base}.actions`, "add at least one action");
  const needsSelection = card.actions.some((action) => action && actionNeedsSelection(action));
  if (needsSelection && card.select.min < 1) fail(`${base}.select`, "minimum must be at least 1 when an action uses the selection");
  card.actions.forEach((action, actionIndex) => checkAction(action, index, actionIndex, card.select.max, typeKeys, mod));
  if (!Array.isArray(card.description)) fail(`${base}.description`, "description must be a list of lines");
  card.description = card.description.map((line) => String(line));
  card.description_auto = Boolean(card.description_auto);
  if (card.description_auto) card.description = describeConsumable(card, mod);
  card.has_art = Boolean(card.has_art);
}

export function withCreatorDefaults(input: CreatorMod): CreatorMod {
  const mod = structuredClone(input);
  if (!mod || typeof mod !== "object") return mod;
  if (!Array.isArray(mod.rarities)) mod.rarities = [];
  if (!Array.isArray(mod.consumable_types)) mod.consumable_types = [];
  if (!Array.isArray(mod.consumables)) mod.consumables = [];
  fillRunSetup(mod);
  fillInRun(mod);
  fillCards(mod);
  if (Array.isArray(mod.jokers)) {
    for (const joker of mod.jokers) {
      if (!joker || typeof joker !== "object") continue;
      const stored = joker.stored ?? emptyStored();
      joker.stored = {
        chips: typeof stored.chips === "number" ? stored.chips : null,
        mult: typeof stored.mult === "number" ? stored.mult : null,
        xmult: typeof stored.xmult === "number" ? stored.xmult : null,
        dollars: typeof stored.dollars === "number" ? stored.dollars : null,
      };
    }
  }
  return mod;
}

export function normaliseCreatorMod(input: CreatorMod, others: readonly CreatorMod[]): CreatorMod {
  if (!input || typeof input !== "object") fail("mod", "expected a mod");
  const mod = withCreatorDefaults(input);
  if (typeof mod.id !== "string" || !ID_RE.test(mod.id)) fail("id", "must match [a-z0-9_]{1,32}");
  mod.name = String(mod.name ?? "").trim();
  if (!mod.name) fail("name", "name is required");
  if (mod.name.length > 64) fail("name", "name is too long");
  mod.author = String(mod.author ?? "").trim();
  if (mod.author.length > 64) fail("author", "author is too long");
  mod.description = String(mod.description ?? "").trim();
  if (mod.description.length > 400) fail("description", "description is too long");
  mod.version = String(mod.version ?? "").trim();
  if (!/^\d+\.\d+\.\d+$/.test(mod.version)) fail("version", "use a version like 1.0.0");
  mod.prefix = String(mod.prefix ?? "").trim().toLowerCase();
  if (!PREFIX_RE.test(mod.prefix)) fail("prefix", "must match [a-z][a-z0-9]{1,9}");
  if (others.some((m) => m.id !== mod.id && m.prefix === mod.prefix)) fail("prefix", "prefix is already used");
  mod.badge_colour = normHex("badge_colour", mod.badge_colour);
  if (!Array.isArray(mod.rarities)) mod.rarities = [];
  if (!Array.isArray(mod.consumable_types)) mod.consumable_types = [];
  if (!Array.isArray(mod.consumables)) mod.consumables = [];
  if (!Array.isArray(mod.jokers)) fail("jokers", "expected a list of jokers");

  const rarityKeys = new Set<string>();
  mod.rarities.forEach((rarity, index) => {
    const base = `rarities[${index}]`;
    if (!rarity || typeof rarity !== "object") fail(base, "expected a rarity");
    rarity.name = String(rarity.name ?? "").trim();
    if (!rarity.name) fail(`${base}.name`, "name is required");
    if (rarity.name.length > 32) fail(`${base}.name`, "name is too long");
    rarity.key = String(rarity.key ?? "").trim().toLowerCase();
    if (!ID_RE.test(rarity.key)) fail(`${base}.key`, "must match [a-z0-9_]{1,32}");
    if (rarityKeys.has(rarity.key)) fail(`${base}.key`, "key is already used");
    rarityKeys.add(rarity.key);
    rarity.badge_colour = normHex(`${base}.badge_colour`, rarity.badge_colour);
    if (typeof rarity.weight !== "number" || !(rarity.weight > 0) || rarity.weight > 1) {
      fail(`${base}.weight`, "weight must be greater than 0 and at most 1");
    }
  });

  const typeKeys = new Set<string>();
  mod.consumable_types.forEach((type, index) => {
    const base = `consumable_types[${index}]`;
    if (!type || typeof type !== "object") fail(base, "expected a card type");
    type.name = String(type.name ?? "").trim();
    if (!type.name) fail(`${base}.name`, "name is required");
    if (type.name.length > 32) fail(`${base}.name`, "name is too long");
    type.key = String(type.key ?? "").trim().toLowerCase();
    if (!ID_RE.test(type.key)) fail(`${base}.key`, "must match [a-z0-9_]{1,32}");
    if (typeKeys.has(type.key)) fail(`${base}.key`, "key is already used");
    typeKeys.add(type.key);
    type.primary_colour = normHex(`${base}.primary_colour`, type.primary_colour);
    type.secondary_colour = normHex(`${base}.secondary_colour`, type.secondary_colour);
    if (typeof type.shop_rate !== "number" || !Number.isFinite(type.shop_rate) || type.shop_rate < 0 || type.shop_rate > 10) {
      fail(`${base}.shop_rate`, "shop rate must be from 0 to 10");
    }
  });

  const keys = new Set<string>();
  mod.jokers.forEach((joker, index) => {
    const base = `jokers[${index}]`;
    joker.name = String(joker.name ?? "").trim();
    if (!joker.name) fail(`${base}.name`, "name is required");
    if (joker.name.length > 64) fail(`${base}.name`, "name is too long");
    joker.key = String(joker.key ?? "").trim().toLowerCase();
    if (!ID_RE.test(joker.key)) fail(`${base}.key`, "must match [a-z0-9_]{1,32}");
    if (keys.has(joker.key)) fail(`${base}.key`, "key is already used in this mod");
    keys.add(joker.key);
    if (typeof joker.rarity === "string") {
      const key = joker.rarity.trim().toLowerCase();
      if (!rarityKeys.has(key)) fail(`${base}.rarity`, "unknown rarity");
      joker.rarity = key;
    } else if (!isVanillaRarity(joker.rarity)) {
      fail(`${base}.rarity`, "rarity must be 1, 2, 3, 4, or a rarity in this mod");
    }
    if (!Number.isInteger(joker.cost) || joker.cost < 1 || joker.cost > 50) {
      fail(`${base}.cost`, "cost must be a whole number from 1 to 50");
    }
    if (typeof joker.blueprint_compat !== "boolean") fail(`${base}.blueprint_compat`, "expected true or false");
    if (typeof joker.eternal_compat !== "boolean") fail(`${base}.eternal_compat`, "expected true or false");
    if (typeof joker.perishable_compat !== "boolean") fail(`${base}.perishable_compat`, "expected true or false");
    if (!joker.placeholder || typeof joker.placeholder !== "object") {
      fail(`${base}.placeholder`, "placeholder needs a background, glyph, and foreground");
    }
    joker.placeholder.bg = normHex(`${base}.placeholder.bg`, joker.placeholder.bg);
    joker.placeholder.fg = normHex(`${base}.placeholder.fg`, joker.placeholder.fg);
    const glyph = String(joker.placeholder.glyph ?? "").trim();
    if ([...glyph].length > 8) fail(`${base}.placeholder.glyph`, "glyph is too long");
    joker.placeholder.glyph = glyph || "?";
    if (!Array.isArray(joker.rules)) fail(`${base}.rules`, "expected a list of rules");
    joker.rules.forEach((rule, ruleIndex) => checkRule(rule, index, ruleIndex));
    checkStored(joker, base);
    if (!Array.isArray(joker.description)) fail(`${base}.description`, "description must be a list of lines");
    joker.description = joker.description.map((line) => String(line));
    joker.description_auto = Boolean(joker.description_auto);
    if (joker.description_auto) joker.description = describeJoker(joker);
    joker.has_art = Boolean(joker.has_art);
  });
  mod.consumables.forEach((card, index) => checkConsumable(card, index, keys, typeKeys, mod));
  checkRunSetup(mod, normHex);
  checkInRun(mod, normHex);
  checkCards(mod, normHex);
  if (typeof mod.created_at !== "number" || !Number.isFinite(mod.created_at)) {
    mod.created_at = Math.floor(Date.now() / 1000);
  }
  mod.updated_at = Math.floor(Date.now() / 1000);
  return mod;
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
  if (Number.isInteger(n) && Math.abs(n) <= Number.MAX_SAFE_INTEGER) return String(n === 0 ? 0 : n);
  const rounded = Math.round(n * 1000) / 1000;
  if (!Number.isFinite(rounded) || Math.abs(rounded) > 1e15) return "0";
  const text = rounded
    .toFixed(3)
    .replace(/0+$/, "")
    .replace(/\.$/, "");
  if (!text || text.includes("e")) return "0";
  return text;
}

function luaBool(value: boolean): string {
  return value ? "true" : "false";
}

function condExpr(condition: Condition, seed: string, slot: number): string {
  switch (condition.kind) {
    case "hand_type":
      return condition.mode === "contains"
        ? `next(context.poker_hands[${luaString(condition.hand)}])`
        : `context.scoring_name == ${luaString(condition.hand)}`;
    case "card_suit":
      return `c:is_suit(${luaString(condition.suit)})`;
    case "card_rank":
      if (condition.ranks.length === 1) return `c:get_id() == ${luaNumber(condition.ranks[0])}`;
      return `(${condition.ranks.map((r) => `c:get_id() == ${luaNumber(r)}`).join(" or ")})`;
    case "card_face":
      return "c:is_face()";
    case "hand_size":
      return condition.op === "lte"
        ? `#context.full_hand <= ${luaNumber(condition.n)}`
        : `#context.full_hand >= ${luaNumber(condition.n)}`;
    case "no_discards_left":
      return "G.GAME.current_round.discards_left == 0";
    case "chance":
      return `SMODS.pseudorandom_probability(card, ${luaString(`${seed}_${slot}`)}, 1, card.ability.extra.odds_${slot})`;
  }
}

function effectLine(effect: Effect): string | null {
  if (effect.kind === "chips" || effect.kind === "mult" || effect.kind === "dollars" || effect.kind === "repetitions") {
    return `ret.${effect.kind} = (ret.${effect.kind} or 0) + ${luaNumber(effect.amount)}`;
  }
  if (effect.kind === "xmult") return `ret.xmult = (ret.xmult or 1) * ${luaNumber(effect.amount)}`;
  return null;
}

interface PreparedRule {
  rule: Rule;
  conds: string[];
}

function prepareRules(joker: CustomJoker, seed: string): { prepared: PreparedRule[]; odds: number[] } {
  const odds: number[] = [];
  let slot = 0;
  const prepared = (joker.rules ?? []).map((rule) => {
    const conds = (rule.conditions ?? []).map((c) => {
      if (c.kind === "chance") {
        slot += 1;
        odds.push(c.one_in);
        return condExpr(c, seed, slot);
      }
      return condExpr(c, seed, slot);
    });
    return { rule, conds };
  });
  return { prepared, odds };
}

const CALC_ORDER: Trigger[] = [
  "before_scoring",
  "hand_scored",
  "card_scored",
  "card_held",
  "retrigger_scored",
  "card_discarded",
  "blind_selected",
  "end_of_round",
];

function contextHeader(trigger: Trigger): string | null {
  switch (trigger) {
    case "before_scoring":
      return "context.before";
    case "hand_scored":
      return "context.joker_main";
    case "card_scored":
      return "context.individual and context.cardarea == G.play";
    case "card_held":
      return "context.individual and context.cardarea == G.hand and not context.end_of_round";
    case "retrigger_scored":
      return "context.repetition and context.cardarea == G.play";
    case "card_discarded":
      return "context.discard";
    case "blind_selected":
      return "context.setting_blind";
    case "end_of_round":
      return "context.end_of_round and context.main_eval and not context.blueprint";
    default:
      return null;
  }
}

function needsCard(trigger: Trigger): boolean {
  return (
    trigger === "card_scored" ||
    trigger === "card_held" ||
    trigger === "retrigger_scored" ||
    trigger === "card_discarded"
  );
}

function pad(level: number, line: string): string {
  return `${"  ".repeat(level)}${line}`;
}

function storedField(stat: Stat): string {
  return `card.ability.extra.s_${stat}`;
}

function emitEffectLines(effect: Effect, trigger: Trigger, stored: StoredCounters, level: number): string[] {
  if (effect.kind === "grow" || effect.kind === "reset") {
    const field = storedField(effect.stat);
    const start = stored?.[effect.stat] ?? defaultCounter(effect.stat);
    const body =
      effect.kind === "grow"
        ? [`${field} = ${field} + (${luaNumber(effect.amount)})`, "ret.message = localize('k_upgrade_ex')"]
        : [`${field} = ${luaNumber(start)}`, "ret.message = localize('k_reset')"];
    if (trigger === "end_of_round") return body.map((line) => pad(level, line));
    return [pad(level, "if not context.blueprint then"), ...body.map((line) => pad(level + 1, line)), pad(level, "end")];
  }
  if (effect.kind === "give_stored") {
    if (trigger === "end_of_round" && effect.stat === "dollars") return [];
    if (!giveStoredStats(trigger).includes(effect.stat)) return [];
    const field = storedField(effect.stat);
    if (effect.stat === "xmult") {
      return [
        pad(level, `if ${field} > 1 then`),
        pad(level + 1, `ret.xmult = (ret.xmult or 1) * ${field}`),
        pad(level, "end"),
      ];
    }
    return [
      pad(level, `if ${field} ~= 0 then`),
      pad(level + 1, `ret.${effect.stat} = (ret.${effect.stat} or 0) + ${field}`),
      pad(level, "end"),
    ];
  }
  if (effect.kind === "dollars" && trigger === "end_of_round") return [];
  const line = effectLine(effect);
  return line ? [pad(level, line)] : [];
}

function ruleFeedsCalculate(rule: Rule): boolean {
  return rule.effects.some((effect) => {
    if (effect.kind === "dollars" && rule.trigger === "end_of_round") return false;
    if (effect.kind === "give_stored" && effect.stat === "dollars" && rule.trigger === "end_of_round") return false;
    if (rule.trigger === "end_of_round") return effect.kind === "grow" || effect.kind === "reset";
    return effect.kind !== "grow" && effect.kind !== "reset" && effect.kind !== "give_stored"
      ? true
      : effect.kind === "grow" || effect.kind === "reset" || giveStoredStats(rule.trigger).includes(effect.stat);
  });
}

function emitCalculate(prepared: PreparedRule[], stored: StoredCounters): string[] {
  const lines: string[] = [pad(1, "calculate = function(self, card, context)")];
  let wrote = false;
  for (const trigger of CALC_ORDER) {
    const header = contextHeader(trigger);
    const mine = prepared.filter((item) => item.rule.trigger === trigger && ruleFeedsCalculate(item.rule));
    if (!mine.length || !header) continue;
    const chunks: string[] = [];
    for (const item of mine) {
      const body = item.rule.effects.flatMap((effect) => emitEffectLines(effect, trigger, stored, item.conds.length ? 4 : 3));
      if (!body.length) continue;
      if (item.conds.length === 0) chunks.push(...body);
      else {
        chunks.push(pad(3, `if ${item.conds.join(" and ")} then`));
        chunks.push(...body);
        chunks.push(pad(3, "end"));
      }
    }
    if (!chunks.length) continue;
    wrote = true;
    lines.push(pad(2, `if ${header} then`));
    if (needsCard(trigger)) lines.push(pad(3, "local c = context.other_card"));
    lines.push(pad(3, "local ret = {}"));
    lines.push(...chunks);
    lines.push(pad(3, "if next(ret) then return ret end"));
    lines.push(pad(2, "end"));
  }
  if (!wrote) return [];
  lines.push(pad(1, "end,"));
  return lines;
}

function endOfRoundPayout(effect: Effect): boolean {
  return effect.kind === "dollars" || (effect.kind === "give_stored" && effect.stat === "dollars");
}

function emitDollars(prepared: PreparedRule[]): string[] {
  const mine = prepared.filter((p) => p.rule.trigger === "end_of_round" && p.rule.effects.some(endOfRoundPayout));
  if (!mine.length) return [];
  const lines = [pad(1, "calc_dollar_bonus = function(self, card)"), pad(2, "local d = 0")];
  for (const item of mine) {
    const adds = item.rule.effects.flatMap((effect) => {
      if (effect.kind === "dollars") return [`d = d + ${luaNumber(effect.amount)}`];
      if (effect.kind === "give_stored" && effect.stat === "dollars") {
        return ["local v = card.ability.extra.s_dollars", "if v ~= 0 then d = d + v end"];
      }
      return [];
    });
    if (!adds.length) continue;
    if (item.conds.length === 0) {
      for (const line of adds) lines.push(pad(2, line));
    } else {
      lines.push(pad(2, `if ${item.conds.join(" and ")} then`));
      for (const line of adds) lines.push(pad(3, line));
      lines.push(pad(2, "end"));
    }
  }
  lines.push(pad(2, "if d ~= 0 then return d end"));
  lines.push(pad(1, "end,"));
  return lines;
}

function luaRarity(mod: CreatorMod, rarity: CustomJoker["rarity"]): string {
  if (typeof rarity === "string") return luaString(`${mod.prefix}_${rarity}`);
  return luaNumber(rarity);
}

function counterStats(joker: CustomJoker): Stat[] {
  return STATS.filter((stat) => joker.stored?.[stat] != null);
}

function jokerLua(mod: CreatorMod, joker: CustomJoker): string[] {
  const seed = `${mod.prefix}_${joker.key}`;
  const stored = joker.stored ?? emptyStored();
  const { prepared, odds } = prepareRules(joker, seed);
  const counters = counterStats({ ...joker, stored });
  const text = (joker.description?.length ? joker.description : [" "]).map((line) => pad(3, `${luaString(line)},`));
  const lines: string[] = [
    "SMODS.Atlas {",
    pad(1, `key = ${luaString(`j_${joker.key}`)},`),
    pad(1, `path = ${luaString(`j_${joker.key}.png`)},`),
    pad(1, "px = 71,"),
    pad(1, "py = 95,"),
    "}",
    "",
    "SMODS.Joker {",
    pad(1, `key = ${luaString(joker.key)},`),
    pad(1, "loc_txt = {"),
    pad(2, `name = ${luaString(joker.name)},`),
    pad(2, "text = {"),
    ...text,
    pad(2, "},"),
    pad(1, "},"),
    pad(1, `rarity = ${luaRarity(mod, joker.rarity)},`),
    pad(1, `cost = ${luaNumber(joker.cost)},`),
    pad(1, `atlas = ${luaString(`j_${joker.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, `blueprint_compat = ${luaBool(joker.blueprint_compat)},`),
    pad(1, `eternal_compat = ${luaBool(joker.eternal_compat)},`),
    pad(1, `perishable_compat = ${luaBool(joker.perishable_compat)},`),
    pad(1, "unlocked = true,"),
    pad(1, "discovered = true,"),
  ];
  const extras = [
    ...odds.map((n, i) => `odds_${i + 1} = ${luaNumber(n)}`),
    ...counters.map((stat) => `s_${stat} = ${luaNumber(stored[stat] ?? 0)}`),
  ];
  if (extras.length) {
    const vars = [
      "G.GAME.probabilities.normal or 1",
      ...odds.map((_, i) => `card.ability.extra.odds_${i + 1}`),
      ...counters.map((stat) => `card.ability.extra.s_${stat}`),
    ].join(", ");
    lines.push(pad(1, `config = { extra = { ${extras.join(", ")} } },`));
    lines.push(pad(1, "loc_vars = function(self, info_queue, card)"));
    lines.push(pad(2, `return { vars = { ${vars} } }`));
    lines.push(pad(1, "end,"));
  }
  lines.push(...emitCalculate(prepared, stored));
  lines.push(...emitDollars(prepared));
  lines.push("}");
  return lines;
}

function rarityLua(rarity: CustomRarity): string[] {
  return [
    "SMODS.Rarity {",
    pad(1, `key = ${luaString(rarity.key)},`),
    pad(1, "loc_txt = {"),
    pad(2, `name = ${luaString(rarity.name)},`),
    pad(1, "},"),
    pad(1, `badge_colour = HEX(${luaString(rarity.badge_colour)}),`),
    pad(1, `default_weight = ${luaNumber(rarity.weight)},`),
    pad(1, 'pools = { ["Joker"] = true },'),
    "}",
  ];
}

function consumableTypeLua(type: CustomConsumableType): string[] {
  return [
    "SMODS.ConsumableType {",
    pad(1, `key = ${luaString(type.key)},`),
    pad(1, "loc_txt = {"),
    pad(2, `name = ${luaString(type.name)},`),
    pad(1, "},"),
    pad(1, `primary_colour = HEX(${luaString(type.primary_colour)}),`),
    pad(1, `secondary_colour = HEX(${luaString(type.secondary_colour)}),`),
    pad(1, `shop_rate = ${luaNumber(type.shop_rate)},`),
    "}",
  ];
}

function luaRegisteredSet(mod: CreatorMod, set: string): string {
  // SMODS.ConsumableType sets prefix_config.key = false, so custom set keys stay unprefixed
  // (matches the Rust codegen). `mod` is kept for call-site symmetry.
  void mod;
  return set;
}

function editionArg(mod: CreatorMod, ref: ItemRef): string {
  if (ref.source === "vanilla") {
    if (ref.key === "e_foil") return "{ foil = true }";
    if (ref.key === "e_holo") return "{ holo = true }";
    if (ref.key === "e_polychrome") return "{ polychrome = true }";
    if (ref.key === "e_negative") return "{ negative = true }";
  }
  return luaString(runtimeKey(mod.prefix, "edition", ref));
}

function emitAction(mod: CreatorMod, action: Action, level: number): string[] {
  const lines: string[] = [];
  const push = (line: string) => lines.push(pad(level, line));
  switch (action.kind) {
    case "enhance":
      push("for _, c in ipairs(targets) do");
      push("  c:flip()");
      push(`  c:set_ability(G.P_CENTERS[${luaString(runtimeKey(mod.prefix, "enhancement", action.enhancement))}])`);
      push("  c:flip()");
      push("  c:juice_up()");
      push("end");
      return lines;
    case "set_suit":
      push("for _, c in ipairs(targets) do");
      push(`  c:flip()`);
      push(`  SMODS.change_base(c, ${luaString(action.suit)})`);
      push("  c:flip()");
      push("  c:juice_up()");
      push("end");
      return lines;
    case "rank_up":
      push("for _, c in ipairs(targets) do");
      push("  c:flip()");
      push(`  SMODS.change_base(c, nil, math.min(14, (c:get_id() or 2) + ${luaNumber(action.amount)}))`);
      push("  c:flip()");
      push("  c:juice_up()");
      push("end");
      return lines;
    case "add_seal":
      push("for _, c in ipairs(targets) do");
      push(`  c:set_seal(${luaString(runtimeKey(mod.prefix, "seal", action.seal))}, true)`);
      push("  c:juice_up()");
      push("end");
      return lines;
    case "add_edition":
      if (action.target === "random_joker") {
        push("local pool = {}");
        push("if G.jokers then");
        push("  for _, j in ipairs(G.jokers.cards) do pool[#pool + 1] = j end");
        push("end");
        push("if #pool > 0 then");
        push(`  local j = pseudorandom_element(pool, ${luaString(`edition_${action.edition.key}`)})`);
        push(`  if j then j:set_edition(${editionArg(mod, action.edition)}, true) j:juice_up() end`);
        push("end");
      } else {
        push("for _, c in ipairs(targets) do");
        push(`  c:set_edition(${editionArg(mod, action.edition)}, true)`);
        push("  c:juice_up()");
        push("end");
      }
      return lines;
    case "destroy_selected":
      push("SMODS.destroy_cards(targets)");
      return lines;
    case "copy_selected":
      push("for _, c in ipairs(targets) do");
      push(`  for _ = 1, ${luaNumber(action.copies)} do`);
      push("    local added = SMODS.add_card({ set = 'Base', suit = c.base.suit, rank = c.base.value, area = G.hand, key_append = 'copy' })");
      push("    if added then added:add_to_deck() added:juice_up() end");
      push("  end");
      push("end");
      return lines;
    case "money":
      push(`ease_dollars(${luaNumber(action.amount)})`);
      push("card:juice_up()");
      return lines;
    case "double_money":
      push(`ease_dollars(math.min(math.max(G.GAME.dollars or 0, 0), ${luaNumber(action.max)}))`);
      push("card:juice_up()");
      return lines;
    case "level_up_hand":
      if (action.hand === "most_played") {
        push("local hand, best = 'High Card', -1");
        push("for name, data in pairs(G.GAME.hands or {}) do");
        push("  if (data.played or 0) > best then best = data.played or 0 hand = name end");
        push("end");
        push(`level_up_hand(card, hand, nil, ${luaNumber(action.levels)})`);
      } else {
        push(`level_up_hand(card, ${luaString(action.hand)}, nil, ${luaNumber(action.levels)})`);
      }
      push("card:juice_up()");
      return lines;
    case "create": {
      const set = luaRegisteredSet(mod, action.set);
      const area = action.set === "Joker" ? "G.jokers" : "G.consumeables";
      push(`for _ = 1, ${luaNumber(action.count)} do`);
      push(`  if ${area} and #${area}.cards < ${area}.config.card_limit then`);
      push(`    SMODS.add_card({ set = ${luaString(set)}, area = ${area}, key_append = 'create' })`);
      push("  end");
      push("end");
      push("card:juice_up()");
      return lines;
    }
  }
}

function emitCanUse(card: CustomConsumable): string[] {
  const lines = [pad(1, "can_use = function(self, card)")];
  const needs = (card.actions ?? []).some((action) => action && actionNeedsSelection(action));
  const max = card.select?.max ?? 0;
  const min = card.select?.min ?? 0;
  if (max > 0) {
    const lo = needs ? Math.max(1, min) : min;
    lines.push(pad(2, "if not G.hand then return false end"));
    lines.push(pad(2, "local n = #G.hand.highlighted"));
    lines.push(pad(2, `return n >= ${luaNumber(lo)} and n <= ${luaNumber(max)}`));
  } else if ((card.actions ?? []).some((action) => action?.kind === "create")) {
    const sets = new Set((card.actions ?? []).filter((action) => action.kind === "create").map((action) => action.set));
    lines.push(pad(2, "local ok = true"));
    if ([...sets].some((set) => set === "Joker")) {
      lines.push(pad(2, "if not (G.jokers and #G.jokers.cards < G.jokers.config.card_limit) then ok = false end"));
    }
    if ([...sets].some((set) => set !== "Joker")) {
      lines.push(pad(2, "if not (G.consumeables and #G.consumeables.cards < G.consumeables.config.card_limit) then ok = false end"));
    }
    lines.push(pad(2, "return ok"));
  } else {
    lines.push(pad(2, "return true"));
  }
  lines.push(pad(1, "end,"));
  return lines;
}

function consumableLua(mod: CreatorMod, card: CustomConsumable): string[] {
  const set = luaRegisteredSet(mod, card.set);
  const text = (card.description?.length ? card.description : [" "]).map((line) => pad(3, `${luaString(line)},`));
  const lines: string[] = [
    "SMODS.Atlas {",
    pad(1, `key = ${luaString(`c_${card.key}`)},`),
    pad(1, `path = ${luaString(`c_${card.key}.png`)},`),
    pad(1, "px = 71,"),
    pad(1, "py = 95,"),
    "}",
    "",
    "SMODS.Consumable {",
    pad(1, `key = ${luaString(card.key)},`),
    pad(1, `set = ${luaString(set)},`),
    pad(1, "loc_txt = {"),
    pad(2, `name = ${luaString(card.name)},`),
    pad(2, "text = {"),
    ...text,
    pad(2, "},"),
    pad(1, "},"),
    pad(1, `cost = ${luaNumber(card.cost)},`),
    pad(1, `atlas = ${luaString(`c_${card.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, "unlocked = true,"),
    pad(1, "discovered = true,"),
    pad(1, "config = { extra = {} },"),
    ...emitCanUse(card),
    pad(1, "use = function(self, card, area, copier)"),
    pad(2, "local targets = (G.hand and G.hand.highlighted) or {}"),
    pad(2, "G.E_MANAGER:add_event(Event({"),
    pad(3, 'trigger = "after",'),
    pad(3, "delay = 0.4,"),
    pad(3, "func = function()"),
  ];
  for (const action of card.actions ?? []) lines.push(...emitAction(mod, action, 4));
  lines.push(pad(4, "return true"));
  lines.push(pad(3, "end,"));
  lines.push(pad(2, "}))"));
  lines.push(pad(1, "end,"));
  lines.push("}");
  return lines;
}

/** Mock-only: one item's Lua, blocks only. Kinds the preview doesn't mirror get a stub. */
export function previewItemLines(mod: CreatorMod, list: string, key: string): string[] | null {
  const safe = withCreatorDefaults(mod);
  const items = (safe as unknown as Record<string, { key: string; name?: string }[] | undefined>)[list] ?? [];
  const item = items.find((x) => x.key === key);
  if (!item) return null;
  if (list === "jokers") return jokerLua(safe, item as CustomJoker);
  if (list === "rarities") return rarityLua(item as CustomRarity);
  if (list === "consumable_types") return consumableTypeLua(item as CustomConsumableType);
  if (list === "consumables") return consumableLua(safe, item as CustomConsumable);
  const cls: Record<string, string> = {
    decks: "Back",
    vouchers: "Voucher",
    challenges: "Challenge",
    tags: "Tag",
    blinds: "Blind",
    boosters: "Booster",
    enhancements: "Enhancement",
    seals: "Seal",
    editions: "Edition",
    suits: "Suit",
  };
  return [
    `SMODS.${cls[list] ?? "Center"} {`,
    pad(1, `key = ${luaString(item.key)},`),
    pad(1, `loc_txt = { name = ${luaString(item.name ?? item.key)} },`),
    "}",
  ];
}

export function previewBuild(mod: CreatorMod): CreatorBuild {
  const safe = mod && typeof mod === "object" ? withCreatorDefaults(mod) : withCreatorDefaults({} as CreatorMod);
  const jokers = Array.isArray(safe.jokers) ? safe.jokers : [];
  const rarities = Array.isArray(safe.rarities) ? safe.rarities : [];
  const types = Array.isArray(safe.consumable_types) ? safe.consumable_types : [];
  const consumables = Array.isArray(safe.consumables) ? safe.consumables : [];
  const warnings: string[] = [];
  const decks = Array.isArray(safe.decks) ? safe.decks : [];
  const vouchers = Array.isArray(safe.vouchers) ? safe.vouchers : [];
  const challenges = Array.isArray(safe.challenges) ? safe.challenges : [];
  const tags = Array.isArray(safe.tags) ? safe.tags : [];
  const blinds = Array.isArray(safe.blinds) ? safe.blinds : [];
  const boosters = Array.isArray(safe.boosters) ? safe.boosters : [];
  const enhancements = Array.isArray(safe.enhancements) ? safe.enhancements : [];
  const seals = Array.isArray(safe.seals) ? safe.seals : [];
  const editions = Array.isArray(safe.editions) ? safe.editions : [];
  const suits = Array.isArray(safe.suits) ? safe.suits : [];
  const ranks = Array.isArray(safe.ranks) ? safe.ranks : [];
  const sounds = Array.isArray(safe.sounds) ? safe.sounds : [];
  const textures = Array.isArray(safe.textures) ? safe.textures : [];
  if (
    jokers.length === 0 &&
    consumables.length === 0 &&
    decks.length === 0 &&
    vouchers.length === 0 &&
    challenges.length === 0 &&
    tags.length === 0 &&
    blinds.length === 0 &&
    boosters.length === 0 &&
    enhancements.length === 0 &&
    seals.length === 0 &&
    editions.length === 0 &&
    suits.length === 0 &&
    ranks.length === 0 &&
    sounds.length === 0 &&
    textures.length === 0
  ) {
    warnings.push("This mod has no jokers or cards.");
  }
  warnings.push(...runWarnings(safe));
  warnings.push(...inRunWarnings(safe));
  warnings.push(...assetWarnings(safe));
  for (const joker of jokers) {
    const label = joker?.name || joker?.key || "A joker";
    if (!joker?.rules?.length) warnings.push(`${label} has no effects.`);
    else if (joker.rules.some((rule) => !rule.effects?.length)) warnings.push(`${label} has a rule that gives nothing.`);
  }
  for (const card of consumables) {
    const label = card?.name || card?.key || "A card";
    if (!card?.actions?.length) warnings.push(`${label} has no actions.`);
  }
  const manifest = {
    id: `bmm_${safe.id ?? "mod"}`,
    name: safe.name ?? "",
    author: [safe.author ?? ""],
    description: safe.description ?? "",
    prefix: safe.prefix ?? "",
    main_file: "main.lua",
    version: safe.version ?? "1.0.0",
    badge_colour: safe.badge_colour ?? "E5484D",
    dependencies: ["Steamodded (>=1.0.0~BETA-0711a)"],
  };
  const body = ["-- made with Balatro Mod Menu's joker creator", ""];
  if (safe.custom_lua?.trim()) body.push("-- your mod code", safe.custom_lua.trimEnd(), "");
  for (const rarity of rarities) {
    body.push(...applyCodePreview(rarityLua(rarity), rarity.code));
    body.push("");
  }
  for (const joker of jokers) {
    body.push(...applyCodePreview(jokerLua(safe, joker), joker.code));
    body.push("");
  }
  for (const type of types) {
    body.push(...applyCodePreview(consumableTypeLua(type), type.code));
    body.push("");
  }
  for (const card of consumables) {
    body.push(...applyCodePreview(consumableLua(safe, card), card.code));
    body.push("");
  }
  body.push(...emitCards(safe));
  body.push(...emitRunSetup(safe));
  body.push(...emitInRun(safe));
  return {
    main_lua: body.join("\n").replace(/\n$/, "") + "\n",
    manifest_json: JSON.stringify(manifest, null, 2),
    warnings,
  };
}
