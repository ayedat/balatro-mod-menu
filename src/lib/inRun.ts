// Round 2 in-run content (boss blinds, boosters, enhancements, seals, editions).
//
// Checked against Steamodded `main` on 2026-12-12:
// - `src/game_object.lua` `SMODS.Booster`: `class_prefix = 'p'`, `weight`,
//   `cost`, `config = { extra = size, choose = choose }`, `draw_hand`,
//   `create_card`, `ease_background_colour` (calls `ease_colour` and
//   `ease_background_colour{ new_colour, special_colour, contrast }`),
//   `loc_txt.group_name` via `process_loc_text`. Default `loc_vars` fills
//   `#1#` (choose) and `#2#` (size).
// - `src/game_objects/blind.lua`: `class_prefix = 'bl'`, `dollars`, `mult`
//   (base-chip multiplier), `boss_colour`. `lovely/blind.toml` pools bosses
//   with `boss.min` and `boss.showdown`. `boss.max` is cleared on vanilla
//   blinds and the pool does not read it, so a max ante is `in_pool`
//   (that branch replaces the min check, so `in_pool` also enforces min).
//   Hooks: `recalc_debuff(self, card, from_blind)` (preferred over
//   `debuff_card`), `debuff_hand(self, cards, hand, handname, check)`,
//   `modify_hand(self, cards, poker_hands, text, mult, hand_chips)`,
//   `set_blind(self)` (called with no args), `disable`, `defeat`,
//   `press_play`.
// - `SMODS.Atlas`: `atlas_table = 'ANIMATION_ATLAS'` is the animation table.
//   There is no `frames` field; columns are image width / px. The installed
//   png is the 21-frame strip the core builds from the 34x34 upload.
// - `SMODS.Enhancement`: `class_prefix = 'm'`, `replace_base_card`,
//   `no_rank`, `no_suit`, `always_scores`, `weight` (wiki default 5).
//   Glass `calculate` uses `context.destroy_card`, `context.cardarea == G.play`,
//   `SMODS.pseudorandom_probability`, and returns `{ remove = true }`.
//   Lucky `loc_vars` uses `SMODS.get_probability_vars`. `shatters = true`
//   is set on glass.
// - `SMODS.Seal`: no `class_prefix`. `badge_colour`, required `pos`.
//   Vanilla keys from `take_ownership`: Purple, Gold, Blue, Red.
// - `SMODS.Edition`: `class_prefix = 'e'`, required `shader` (`false` is
//   allowed). `weight`, `in_shop`, `extra_cost`, `config.card_limit` for
//   the negative slot. Foil/holo/polychrome `calculate` uses
//   `context.pre_joker` / `context.post_joker` and
//   `context.main_scoring and context.cardarea == G.play`, returning
//   `chips`, `mult`, or `x_mult`. Shader keys in those blocks are
//   `foil`, `holo`, `polychrome`, `negative`. `prefix_config.shader = false`
//   keeps a reused shader from being prefixed (`SMODS.add_prefixes`).
//   Sound keys on those blocks: `foil1`, `holo1`, `polychrome1`, `negative`.
//
// Vanilla center keys for enhancements are `m_*` and editions `e_*`
// because of the class prefix. Seal keys stay `Gold` / `Red` / `Blue` /
// `Purple`.

import type {
  Blind,
  BlindDebuff,
  Booster,
  CreatorMod,
  Edition,
  EditionLook,
  Effect,
  Enhancement,
  ItemRef,
  PokerHand,
  Seal,
  SuitName,
} from "./types";
import { EDITION_ALIASES, ENHANCEMENT_ALIASES, SEAL_ALIASES, legacyCenterRef } from "./vanillaItems";
import { itemLabel, runtimeKey } from "./runSetup";

const ID_RE = /^[a-z0-9_]{1,32}$/;
const SUITS = ["Spades", "Hearts", "Clubs", "Diamonds"] as const;
const HANDS: readonly PokerHand[] = [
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
const HAND_SET = new Set<string>(HANDS);
const BOOSTER_SETS = ["Joker", "Tarot", "Planet", "Spectral", "Playing"] as const;
const LOOKS = ["foil", "holo", "polychrome", "negative", "none"] as const;
const DISCARD_SETS = ["Tarot", "Planet", "Spectral"] as const;

const SCORED_KINDS = new Set(["chips", "mult", "xmult", "dollars"]);
const HELD_KINDS = new Set(["mult", "xmult", "dollars"]);
const SEAL_SCORED_KINDS = new Set(["chips", "mult", "xmult", "dollars", "repetitions"]);

export const BLIND_DEBUFF_KINDS: { id: BlindDebuff["kind"]; label: string }[] = [
  { id: "suit", label: "Debuff a suit" },
  { id: "face", label: "Debuff face cards" },
  { id: "ranks", label: "Debuff ranks" },
  { id: "hand_types", label: "Hand type" },
  { id: "max_cards", label: "Max cards in hand" },
  { id: "min_cards", label: "Min cards in hand" },
  { id: "hand_size", label: "Hand size" },
  { id: "lose_dollars_per_card", label: "Lose $ per card" },
  { id: "halve_base", label: "Halve base chips and mult" },
];

export const EDITION_LOOKS: { id: EditionLook; label: string }[] = [
  { id: "foil", label: "Foil" },
  { id: "holo", label: "Holographic" },
  { id: "polychrome", label: "Polychrome" },
  { id: "negative", label: "Negative" },
  { id: "none", label: "No shader" },
];

export const BOOSTER_SET_CHOICES = [
  { id: "Joker", label: "Jokers" },
  { id: "Tarot", label: "Tarot" },
  { id: "Planet", label: "Planet" },
  { id: "Spectral", label: "Spectral" },
  { id: "Playing", label: "Playing cards" },
] as const;

export interface TemplateChoice {
  id: string;
  name: string;
  blurb: string;
}

function fail(field: string, message: string): never {
  throw `${field}: ${message}`;
}

function attention(text: string): string {
  return `{C:attention}${text}{}`;
}

function money(text: string): string {
  return `{C:money}${text}{}`;
}

function placeholder(bg: string, fg: string, glyph: string) {
  return { bg, fg, glyph };
}

function asObject(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" ? (value as Record<string, unknown>) : null;
}

function num(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function whole(field: string, value: number, min: number, max: number, label: string): void {
  if (!Number.isInteger(value) || value < min || value > max) {
    fail(field, `${label} must be a whole number from ${min} to ${max}`);
  }
}

function isSuit(value: string): value is SuitName {
  return (SUITS as readonly string[]).includes(value);
}

function emptyBoss(): Blind["boss"] {
  return { min_ante: 1, max_ante: null, showdown: false };
}

export function defaultDebuff(kind: BlindDebuff["kind"]): BlindDebuff {
  switch (kind) {
    case "suit":
      return { kind, suit: "Hearts" };
    case "face":
      return { kind: "face" };
    case "ranks":
      return { kind, ranks: [14] };
    case "hand_types":
      return { kind, hands: ["Pair"], mode: "banned" };
    case "max_cards":
      return { kind, n: 3 };
    case "min_cards":
      return { kind, n: 5 };
    case "hand_size":
      return { kind, delta: -1 };
    case "lose_dollars_per_card":
      return { kind, amount: 1 };
    case "halve_base":
      return { kind: "halve_base" };
  }
}

function baseCard(key: string, name: string, bg: string, fg: string, glyph: string) {
  return {
    key,
    name,
    description: [] as string[],
    description_auto: true,
    placeholder: placeholder(bg, fg, glyph),
    has_art: false,
  };
}

export function makeBlind(key: string, name: string, debuffs: BlindDebuff[] = []): Blind {
  return {
    ...baseCard(key, name, "3A2418", "F0C48A", "B"),
    boss: emptyBoss(),
    chips_mult: 2,
    dollars: 5,
    colour: "C46A2B",
    debuffs,
  };
}

export function makeBooster(key: string, name: string, contents: Booster["contents"]): Booster {
  return {
    ...baseCard(key, name, "3A2414", "F2C48A", "P"),
    cost: 4,
    weight: 1,
    size: 3,
    choose: 1,
    contents,
    draw_hand: contents.set === "Tarot" || contents.set === "Spectral",
    colour: "7A4E9A",
  };
}

export function makeEnhancement(key: string, name: string, scored: Effect[] = []): Enhancement {
  return {
    ...baseCard(key, name, "4A2418", "F6C07A", "E"),
    replace_base: false,
    no_rank: false,
    no_suit: false,
    always_scores: false,
    scored,
    held: [],
    destroy_chance: null,
    weight: 5,
  };
}

export function makeSeal(key: string, name: string, scored: Effect[] = []): Seal {
  return {
    ...baseCard(key, name, "1A2744", "C9D8FF", "S"),
    badge_colour: "5B8DEF",
    scored,
    end_of_round_held: [],
    on_discard: { create: null },
    weight: 5,
  };
}

export function makeEdition(key: string, name: string, look: EditionLook = "foil"): Edition {
  return {
    key,
    name,
    description: [],
    description_auto: true,
    look,
    chips: look === "foil" ? 50 : 0,
    mult: look === "holo" ? 10 : 0,
    xmult: look === "polychrome" ? 1.5 : 1,
    extra_slot: look === "negative",
    weight: 5,
    in_shop: true,
    extra_cost: 2,
  };
}

const BLIND_TEMPLATES: { id: string; blurb: string; build: (key: string) => Blind }[] = [
  {
    id: "drought",
    blurb: "Hearts are debuffed",
    build: (key) => makeBlind(key, "The Drought", [{ kind: "suit", suit: "Hearts" }]),
  },
  {
    id: "narrow",
    blurb: "Hands with more than 3 cards don't score",
    build: (key) => makeBlind(key, "The Narrow", [{ kind: "max_cards", n: 3 }]),
  },
];

const BOOSTER_TEMPLATES: { id: string; blurb: string; build: (key: string) => Booster }[] = [
  {
    id: "joker_crate",
    blurb: "Pick 1 of 3 jokers from this mod",
    build: (key) => {
      const pack = makeBooster(key, "Joker Crate", { set: "Joker", only_mod: true });
      pack.colour = "C45A12";
      pack.placeholder = placeholder("4A2E12", "F2C48A", "J");
      pack.size = 3;
      pack.choose = 1;
      pack.draw_hand = false;
      return pack;
    },
  },
];

const ENHANCEMENT_TEMPLATES: { id: string; blurb: string; build: (key: string) => Enhancement }[] = [
  {
    id: "ember",
    blurb: "+15 Mult, 1 in 6 chance to be destroyed",
    build: (key) => {
      const card = makeEnhancement(key, "Ember", [{ kind: "mult", amount: 15 }]);
      card.destroy_chance = 6;
      card.placeholder = placeholder("6B2410", "F6C07A", "E");
      return card;
    },
  },
];

const SEAL_TEMPLATES: { id: string; blurb: string; build: (key: string) => Seal }[] = [
  {
    id: "echo_seal",
    blurb: "Retrigger the card once",
    build: (key) => makeSeal(key, "Echo Seal", [{ kind: "repetitions", amount: 1 }]),
  },
];

const EDITION_TEMPLATES: { id: string; blurb: string; build: (key: string) => Edition }[] = [
  {
    id: "gilt",
    blurb: "Holographic look, +$2 cost, X1.2 Mult",
    build: (key) => {
      const edition = makeEdition(key, "Gilt", "holo");
      edition.mult = 0;
      edition.xmult = 1.2;
      edition.extra_cost = 2;
      edition.extra_slot = false;
      return edition;
    },
  },
];

function choices<T extends { name: string }>(rows: { id: string; blurb: string; build: (key: string) => T }[]): TemplateChoice[] {
  return rows.map(({ id, blurb, build }) => ({ id, name: build("x").name, blurb }));
}

export function blindTemplateChoices(): TemplateChoice[] {
  return choices(BLIND_TEMPLATES);
}
export function boosterTemplateChoices(): TemplateChoice[] {
  return choices(BOOSTER_TEMPLATES);
}
export function enhancementTemplateChoices(): TemplateChoice[] {
  return choices(ENHANCEMENT_TEMPLATES);
}
export function sealTemplateChoices(): TemplateChoice[] {
  return choices(SEAL_TEMPLATES);
}
export function editionTemplateChoices(): TemplateChoice[] {
  return choices(EDITION_TEMPLATES);
}

export function blindFromTemplate(id: string, key: string): Blind | null {
  const found = BLIND_TEMPLATES.find((item) => item.id === id);
  return found ? finishBlind(found.build(key)) : null;
}
export function boosterFromTemplate(id: string, key: string): Booster | null {
  const found = BOOSTER_TEMPLATES.find((item) => item.id === id);
  return found ? finishBooster(found.build(key)) : null;
}
export function enhancementFromTemplate(id: string, key: string): Enhancement | null {
  const found = ENHANCEMENT_TEMPLATES.find((item) => item.id === id);
  return found ? finishEnhancement(found.build(key)) : null;
}
export function sealFromTemplate(id: string, key: string): Seal | null {
  const found = SEAL_TEMPLATES.find((item) => item.id === id);
  return found ? finishSeal(found.build(key)) : null;
}
export function editionFromTemplate(id: string, key: string): Edition | null {
  const found = EDITION_TEMPLATES.find((item) => item.id === id);
  return found ? finishEdition(found.build(key)) : null;
}

function copyEffect(value: unknown, allowed: Set<string>, fallback: Effect): Effect | null {
  const obj = asObject(value);
  if (!obj || typeof obj.kind !== "string" || !allowed.has(obj.kind)) return null;
  if (obj.kind === "repetitions") return { kind: "repetitions", amount: num(obj.amount, 1) };
  if (obj.kind === "chips" || obj.kind === "mult" || obj.kind === "xmult" || obj.kind === "dollars") {
    return { kind: obj.kind, amount: num(obj.amount, obj.kind === "xmult" ? 1.5 : fallback.kind === "chips" ? 30 : 4) };
  }
  return null;
}

function copyEffects(value: unknown, allowed: Set<string>): Effect[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    const effect = copyEffect(item, allowed, { kind: "mult", amount: 4 });
    return effect ? [effect] : [];
  });
}

function copyDebuff(value: unknown): BlindDebuff | null {
  const obj = asObject(value);
  if (!obj || typeof obj.kind !== "string") return null;
  switch (obj.kind) {
    case "suit":
      return { kind: "suit", suit: isSuit(String(obj.suit)) ? (obj.suit as SuitName) : "Hearts" };
    case "face":
      return { kind: "face" };
    case "ranks":
      return {
        kind: "ranks",
        ranks: Array.isArray(obj.ranks) ? obj.ranks.filter((rank): rank is number => typeof rank === "number") : [14],
      };
    case "hand_types":
      return {
        kind: "hand_types",
        hands: Array.isArray(obj.hands) ? obj.hands.filter((hand): hand is PokerHand => typeof hand === "string" && HAND_SET.has(hand)) : ["Pair"],
        mode: obj.mode === "only" ? "only" : "banned",
      };
    case "max_cards":
      return { kind: "max_cards", n: num(obj.n, 3) };
    case "min_cards":
      return { kind: "min_cards", n: num(obj.n, 5) };
    case "hand_size":
      return { kind: "hand_size", delta: num(obj.delta, -1) };
    case "lose_dollars_per_card":
      return { kind: "lose_dollars_per_card", amount: num(obj.amount, 1) };
    case "halve_base":
      return { kind: "halve_base" };
    default:
      return null;
  }
}

function fillPlaceholder(target: { placeholder?: { bg: string; fg: string; glyph: string } }, bg: string, fg: string, glyph: string) {
  const current = target.placeholder;
  target.placeholder = {
    bg: typeof current?.bg === "string" && current.bg ? current.bg : bg,
    fg: typeof current?.fg === "string" && current.fg ? current.fg : fg,
    glyph: typeof current?.glyph === "string" && current.glyph ? current.glyph : glyph,
  };
}

function fillBlind(blind: Blind): void {
  if (typeof blind.key === "string") blind.key = blind.key.trim().toLowerCase();
  blind.description = Array.isArray(blind.description) ? blind.description.map((line) => String(line)) : [];
  if (typeof blind.description_auto !== "boolean") blind.description_auto = true;
  blind.has_art = Boolean(blind.has_art);
  fillPlaceholder(blind, "3A2418", "F0C48A", "B");
  const boss = asObject(blind.boss);
  blind.boss = {
    min_ante: num(boss?.min_ante, 1),
    max_ante: boss && (boss.max_ante === null || typeof boss.max_ante === "number") ? (boss.max_ante as number | null) : null,
    showdown: Boolean(boss?.showdown),
  };
  blind.chips_mult = num(blind.chips_mult, 2);
  blind.dollars = num(blind.dollars, 5);
  blind.colour = typeof blind.colour === "string" ? blind.colour : "C46A2B";
  blind.debuffs = Array.isArray(blind.debuffs) ? blind.debuffs.flatMap((item) => {
    const debuff = copyDebuff(item);
    return debuff ? [debuff] : [];
  }) : [];
}

function fillBooster(booster: Booster): void {
  if (typeof booster.key === "string") booster.key = booster.key.trim().toLowerCase();
  booster.description = Array.isArray(booster.description) ? booster.description.map((line) => String(line)) : [];
  if (typeof booster.description_auto !== "boolean") booster.description_auto = true;
  booster.has_art = Boolean(booster.has_art);
  fillPlaceholder(booster, "3A2414", "F2C48A", "P");
  booster.cost = num(booster.cost, 4);
  booster.weight = num(booster.weight, 1);
  booster.size = num(booster.size, 3);
  booster.choose = num(booster.choose, 1);
  const contents = asObject(booster.contents);
  booster.contents = {
    set: typeof contents?.set === "string" && contents.set ? contents.set : "Joker",
    only_mod: Boolean(contents?.only_mod),
  };
  booster.draw_hand = Boolean(booster.draw_hand);
  booster.colour = typeof booster.colour === "string" ? booster.colour : "7A4E9A";
}

function fillEnhancement(card: Enhancement): void {
  if (typeof card.key === "string") card.key = card.key.trim().toLowerCase();
  card.description = Array.isArray(card.description) ? card.description.map((line) => String(line)) : [];
  if (typeof card.description_auto !== "boolean") card.description_auto = true;
  card.has_art = Boolean(card.has_art);
  fillPlaceholder(card, "4A2418", "F6C07A", "E");
  card.replace_base = Boolean(card.replace_base);
  card.no_rank = Boolean(card.no_rank);
  card.no_suit = Boolean(card.no_suit);
  card.always_scores = Boolean(card.always_scores);
  card.scored = copyEffects(card.scored, SCORED_KINDS);
  card.held = copyEffects(card.held, HELD_KINDS);
  card.destroy_chance = typeof card.destroy_chance === "number" ? card.destroy_chance : null;
  card.weight = num(card.weight, 5);
}

function fillSeal(seal: Seal): void {
  if (typeof seal.key === "string") seal.key = seal.key.trim().toLowerCase();
  seal.description = Array.isArray(seal.description) ? seal.description.map((line) => String(line)) : [];
  if (typeof seal.description_auto !== "boolean") seal.description_auto = true;
  seal.has_art = Boolean(seal.has_art);
  fillPlaceholder(seal, "1A2744", "C9D8FF", "S");
  seal.badge_colour = typeof seal.badge_colour === "string" ? seal.badge_colour : "5B8DEF";
  seal.scored = copyEffects(seal.scored, SEAL_SCORED_KINDS);
  seal.end_of_round_held = copyEffects(seal.end_of_round_held, new Set(["dollars"]));
  const discard = asObject(seal.on_discard);
  const create = discard?.create;
  seal.on_discard = {
    create: create === "Tarot" || create === "Planet" || create === "Spectral" ? create : null,
  };
  seal.weight = num(seal.weight, 5);
}

function fillEdition(edition: Edition): void {
  if (typeof edition.key === "string") edition.key = edition.key.trim().toLowerCase();
  edition.description = Array.isArray(edition.description) ? edition.description.map((line) => String(line)) : [];
  if (typeof edition.description_auto !== "boolean") edition.description_auto = true;
  edition.look = (LOOKS as readonly string[]).includes(edition.look) ? edition.look : "foil";
  edition.chips = num(edition.chips, 0);
  edition.mult = num(edition.mult, 0);
  edition.xmult = num(edition.xmult, 1);
  edition.extra_slot = Boolean(edition.extra_slot);
  edition.weight = num(edition.weight, 5);
  edition.in_shop = edition.in_shop !== false;
  edition.extra_cost = num(edition.extra_cost, 0);
}

function upgradeActions(mod: CreatorMod): void {
  for (const card of mod.consumables ?? []) {
    if (!card || !Array.isArray(card.actions)) continue;
    for (const action of card.actions) {
      if (!action || typeof action !== "object") continue;
      if (action.kind === "enhance") {
        const next = legacyCenterRef(action.enhancement, ENHANCEMENT_ALIASES);
        if (next) action.enhancement = next;
      } else if (action.kind === "add_seal") {
        const next = legacyCenterRef(action.seal, SEAL_ALIASES);
        if (next) action.seal = next;
      } else if (action.kind === "add_edition") {
        const next = legacyCenterRef(action.edition, EDITION_ALIASES);
        if (next) action.edition = next;
      }
    }
  }
}

/** Fills round 2 arrays and turns old enhancement/seal/edition strings into ItemRefs. */
export function fillInRun(mod: CreatorMod): void {
  if (!mod || typeof mod !== "object") return;
  if (!Array.isArray(mod.blinds)) mod.blinds = [];
  if (!Array.isArray(mod.boosters)) mod.boosters = [];
  if (!Array.isArray(mod.enhancements)) mod.enhancements = [];
  if (!Array.isArray(mod.seals)) mod.seals = [];
  if (!Array.isArray(mod.editions)) mod.editions = [];
  for (const blind of mod.blinds) if (blind && typeof blind === "object") fillBlind(blind);
  for (const booster of mod.boosters) if (booster && typeof booster === "object") fillBooster(booster);
  for (const card of mod.enhancements) if (card && typeof card === "object") fillEnhancement(card);
  for (const seal of mod.seals) if (seal && typeof seal === "object") fillSeal(seal);
  for (const edition of mod.editions) if (edition && typeof edition === "object") fillEdition(edition);
  upgradeActions(mod);
}

function checkKey(field: string, key: string, taken: Set<string>): string {
  const next = key.trim().toLowerCase();
  if (!ID_RE.test(next)) fail(field, "must match [a-z0-9_]{1,32}");
  if (taken.has(next)) fail(field, "key is already used in this mod");
  taken.add(next);
  return next;
}

function checkName(field: string, name: unknown): string {
  const next = String(name ?? "").trim();
  if (!next) fail(field, "name is required");
  if (next.length > 64) fail(field, "name is too long");
  return next;
}

function checkPlaceholder(base: string, item: { placeholder: { bg: string; fg: string; glyph: string } }, normHex: (field: string, value: unknown) => string): void {
  if (!item.placeholder || typeof item.placeholder !== "object") {
    fail(`${base}.placeholder`, "placeholder needs a background, glyph, and foreground");
  }
  item.placeholder.bg = normHex(`${base}.placeholder.bg`, item.placeholder.bg);
  item.placeholder.fg = normHex(`${base}.placeholder.fg`, item.placeholder.fg);
  const glyph = String(item.placeholder.glyph ?? "").trim();
  if ([...glyph].length > 8) fail(`${base}.placeholder.glyph`, "glyph is too long");
  item.placeholder.glyph = glyph || "?";
}

function checkLines(field: string, lines: unknown): string[] {
  if (!Array.isArray(lines)) fail(field, "description must be a list of lines");
  return lines.map((line) => String(line));
}

function checkEffect(effect: Effect, field: string, allowed: Set<string>): void {
  if (!effect || !allowed.has(effect.kind)) fail(field, "that effect doesn't fit here");
  if (effect.kind === "chips" || effect.kind === "mult" || effect.kind === "dollars" || effect.kind === "repetitions" || effect.kind === "xmult") {
    if (typeof effect.amount !== "number" || !Number.isFinite(effect.amount)) fail(field, "amount must be a finite number");
    if (effect.kind === "xmult" && !(effect.amount > 0)) fail(field, "xmult must be greater than 0");
    if (effect.kind === "repetitions" && (!Number.isInteger(effect.amount) || effect.amount < 1 || effect.amount > 10)) {
      fail(field, "retriggers must be a whole number from 1 to 10");
    }
    if (effect.kind !== "xmult" && effect.kind !== "repetitions" && !Number.isInteger(effect.amount)) {
      fail(field, "amount must be a whole number");
    }
    return;
  }
  fail(field, "that effect doesn't fit here");
}

function checkDebuff(debuff: BlindDebuff, field: string): void {
  if (!debuff || typeof debuff !== "object") fail(field, "expected a debuff");
  switch (debuff.kind) {
    case "suit":
      if (!isSuit(debuff.suit)) fail(field, "unknown suit");
      return;
    case "face":
    case "halve_base":
      return;
    case "ranks": {
      if (!Array.isArray(debuff.ranks) || debuff.ranks.length === 0) fail(field, "pick at least one rank");
      const seen = new Set<number>();
      for (const rank of debuff.ranks) {
        if (!Number.isInteger(rank) || rank < 2 || rank > 14) fail(field, "ranks must be whole numbers from 2 to 14");
        if (seen.has(rank)) fail(field, "rank is listed twice");
        seen.add(rank);
      }
      debuff.ranks = [...debuff.ranks].sort((a, b) => a - b);
      return;
    }
    case "hand_types": {
      if (debuff.mode !== "banned" && debuff.mode !== "only") fail(field, "hand mode must be banned or only");
      if (!Array.isArray(debuff.hands) || debuff.hands.length === 0) fail(field, "pick at least one hand");
      const seen = new Set<string>();
      for (const hand of debuff.hands) {
        if (!HAND_SET.has(hand)) fail(field, "unknown hand");
        if (seen.has(hand)) fail(field, "hand is listed twice");
        seen.add(hand);
      }
      return;
    }
    case "max_cards":
    case "min_cards":
      whole(field, debuff.n, 1, 5, "cards");
      return;
    case "hand_size":
      whole(field, debuff.delta, -3, -1, "hand size");
      return;
    case "lose_dollars_per_card":
      whole(field, debuff.amount, 1, 20, "dollars");
      return;
    default:
      fail(field, "unknown debuff");
  }
}

function normalSet(set: string, typeKeys: ReadonlySet<string>): string | null {
  const trimmed = set.trim();
  const titled = BOOSTER_SETS.find((item) => item.toLowerCase() === trimmed.toLowerCase());
  if (titled) return titled;
  const key = trimmed.toLowerCase();
  if (typeKeys.has(key)) return key;
  return null;
}

export function checkInRun(mod: CreatorMod, normHex: (field: string, value: unknown) => string): void {
  const keys = new Set<string>();
  for (const item of [...(mod.jokers ?? []), ...(mod.consumables ?? []), ...(mod.decks ?? []), ...(mod.vouchers ?? []), ...(mod.tags ?? [])]) {
    if (item?.key) keys.add(item.key);
  }
  const typeKeys = new Set((mod.consumable_types ?? []).map((type) => type.key));

  mod.blinds.forEach((blind, index) => {
    const base = `blinds[${index}]`;
    if (!blind || typeof blind !== "object") fail(base, "expected a blind");
    blind.name = checkName(`${base}.name`, blind.name);
    blind.key = checkKey(`${base}.key`, blind.key, keys);
    checkPlaceholder(base, blind, normHex);
    whole(`${base}.boss.min_ante`, blind.boss.min_ante, 1, 16, "minimum ante");
    if (blind.boss.max_ante !== null) {
      whole(`${base}.boss.max_ante`, blind.boss.max_ante, blind.boss.min_ante, 16, "maximum ante");
    }
    blind.boss.showdown = Boolean(blind.boss.showdown);
    whole(`${base}.chips_mult`, blind.chips_mult, 1, 10, "chip multiplier");
    whole(`${base}.dollars`, blind.dollars, 0, 20, "reward");
    blind.colour = normHex(`${base}.colour`, blind.colour);
    if (!Array.isArray(blind.debuffs)) fail(`${base}.debuffs`, "expected a list of debuffs");
    blind.debuffs.forEach((debuff, debuffIndex) => checkDebuff(debuff, `${base}.debuffs[${debuffIndex}]`));
    blind.description = checkLines(`${base}.description`, blind.description);
    blind.description_auto = Boolean(blind.description_auto);
    blind.has_art = Boolean(blind.has_art);
    if (blind.description_auto) blind.description = describeBlind(blind);
  });

  mod.boosters.forEach((booster, index) => {
    const base = `boosters[${index}]`;
    if (!booster || typeof booster !== "object") fail(base, "expected a booster");
    booster.name = checkName(`${base}.name`, booster.name);
    booster.key = checkKey(`${base}.key`, booster.key, keys);
    checkPlaceholder(base, booster, normHex);
    whole(`${base}.cost`, booster.cost, 0, 20, "cost");
    if (typeof booster.weight !== "number" || !Number.isFinite(booster.weight) || booster.weight < 0 || booster.weight > 5) {
      fail(`${base}.weight`, "weight must be from 0 to 5");
    }
    whole(`${base}.size`, booster.size, 2, 6, "pack size");
    whole(`${base}.choose`, booster.choose, 1, booster.size, "cards to choose");
    const set = normalSet(String(booster.contents?.set ?? ""), typeKeys);
    if (!set) fail(`${base}.contents.set`, "unknown set");
    booster.contents = { set, only_mod: Boolean(booster.contents?.only_mod) };
    if (booster.contents.set === "Playing") booster.contents.only_mod = false;
    booster.draw_hand = Boolean(booster.draw_hand);
    booster.colour = normHex(`${base}.colour`, booster.colour);
    booster.description = checkLines(`${base}.description`, booster.description);
    booster.description_auto = Boolean(booster.description_auto);
    booster.has_art = Boolean(booster.has_art);
    if (booster.description_auto) booster.description = describeBooster(booster, mod);
  });

  mod.enhancements.forEach((card, index) => {
    const base = `enhancements[${index}]`;
    if (!card || typeof card !== "object") fail(base, "expected an enhancement");
    card.name = checkName(`${base}.name`, card.name);
    card.key = checkKey(`${base}.key`, card.key, keys);
    checkPlaceholder(base, card, normHex);
    card.replace_base = Boolean(card.replace_base);
    card.no_rank = Boolean(card.no_rank);
    card.no_suit = Boolean(card.no_suit);
    card.always_scores = Boolean(card.always_scores);
    if (!Array.isArray(card.scored)) fail(`${base}.scored`, "expected a list of effects");
    if (!Array.isArray(card.held)) fail(`${base}.held`, "expected a list of effects");
    card.scored.forEach((effect, effectIndex) => checkEffect(effect, `${base}.scored[${effectIndex}]`, SCORED_KINDS));
    card.held.forEach((effect, effectIndex) => checkEffect(effect, `${base}.held[${effectIndex}]`, HELD_KINDS));
    if (card.destroy_chance !== null) whole(`${base}.destroy_chance`, card.destroy_chance, 2, 1000, "destroy chance");
    if (typeof card.weight !== "number" || !Number.isFinite(card.weight) || card.weight < 0 || card.weight > 10) {
      fail(`${base}.weight`, "weight must be from 0 to 10");
    }
    card.description = checkLines(`${base}.description`, card.description);
    card.description_auto = Boolean(card.description_auto);
    card.has_art = Boolean(card.has_art);
    if (card.description_auto) card.description = describeEnhancement(card);
  });

  mod.seals.forEach((seal, index) => {
    const base = `seals[${index}]`;
    if (!seal || typeof seal !== "object") fail(base, "expected a seal");
    seal.name = checkName(`${base}.name`, seal.name);
    seal.key = checkKey(`${base}.key`, seal.key, keys);
    checkPlaceholder(base, seal, normHex);
    seal.badge_colour = normHex(`${base}.badge_colour`, seal.badge_colour);
    if (!Array.isArray(seal.scored)) fail(`${base}.scored`, "expected a list of effects");
    if (!Array.isArray(seal.end_of_round_held)) fail(`${base}.end_of_round_held`, "expected a list of effects");
    seal.scored.forEach((effect, effectIndex) => checkEffect(effect, `${base}.scored[${effectIndex}]`, SEAL_SCORED_KINDS));
    seal.end_of_round_held.forEach((effect, effectIndex) => checkEffect(effect, `${base}.end_of_round_held[${effectIndex}]`, new Set(["dollars"])));
    const create = seal.on_discard?.create ?? null;
    if (create !== null && !(DISCARD_SETS as readonly string[]).includes(create)) fail(`${base}.on_discard.create`, "unknown set");
    seal.on_discard = { create };
    if (typeof seal.weight !== "number" || !Number.isFinite(seal.weight) || seal.weight < 0 || seal.weight > 20) {
      fail(`${base}.weight`, "weight must be from 0 to 20");
    }
    seal.description = checkLines(`${base}.description`, seal.description);
    seal.description_auto = Boolean(seal.description_auto);
    seal.has_art = Boolean(seal.has_art);
    if (seal.description_auto) seal.description = describeSeal(seal);
  });

  mod.editions.forEach((edition, index) => {
    const base = `editions[${index}]`;
    if (!edition || typeof edition !== "object") fail(base, "expected an edition");
    edition.name = checkName(`${base}.name`, edition.name);
    edition.key = checkKey(`${base}.key`, edition.key, keys);
    if (!(LOOKS as readonly string[]).includes(edition.look)) fail(`${base}.look`, "unknown look");
    if (typeof edition.chips !== "number" || !Number.isInteger(edition.chips)) fail(`${base}.chips`, "chips must be a whole number");
    if (typeof edition.mult !== "number" || !Number.isInteger(edition.mult)) fail(`${base}.mult`, "mult must be a whole number");
    if (typeof edition.xmult !== "number" || !Number.isFinite(edition.xmult) || !(edition.xmult > 0)) {
      fail(`${base}.xmult`, "xmult must be greater than 0");
    }
    edition.extra_slot = Boolean(edition.extra_slot);
    if (typeof edition.weight !== "number" || !Number.isFinite(edition.weight) || edition.weight < 0 || edition.weight > 100) {
      fail(`${base}.weight`, "weight must be from 0 to 100");
    }
    edition.in_shop = Boolean(edition.in_shop);
    whole(`${base}.extra_cost`, edition.extra_cost, 0, 20, "extra cost");
    edition.description = checkLines(`${base}.description`, edition.description);
    edition.description_auto = Boolean(edition.description_auto);
    if (edition.description_auto) edition.description = describeEdition(edition);
  });
}

function formatAmount(n: number): string {
  if (!Number.isFinite(n)) return "0";
  const rounded = Math.round(n * 1000) / 1000;
  return String(rounded);
}

function effectLines(effects: Effect[], where: "scored" | "held" | "seal" | "round"): string[] {
  const lines: string[] = [];
  for (const effect of effects) {
    if (effect.kind === "chips") lines.push(`{C:chips}+${formatAmount(effect.amount)}{} Chips${where === "scored" || where === "seal" ? " when scored" : ""}`);
    else if (effect.kind === "mult") {
      const tail = where === "held" ? " while this card is held in hand" : " when scored";
      lines.push(`{C:mult}+${formatAmount(effect.amount)}{} Mult${tail}`);
    } else if (effect.kind === "xmult") {
      const tail = where === "held" ? " while this card is held in hand" : " when scored";
      lines.push(`{X:mult,C:white}X${formatAmount(effect.amount)}{} Mult${tail}`);
    } else if (effect.kind === "dollars") {
      const tail = where === "round" || where === "held" ? " at end of round if held" : " when scored";
      lines.push(`${money(`$${formatAmount(effect.amount)}`)}${tail}`);
    } else if (effect.kind === "repetitions") {
      lines.push(effect.amount === 1 ? `Retrigger this card ${attention("1")} time` : `Retrigger this card ${attention(formatAmount(effect.amount))} times`);
    }
  }
  return lines;
}

const RANK_NAME: Record<number, string> = { 11: "Jack", 12: "Queen", 13: "King", 14: "Ace" };

function rankLabel(rank: number): string {
  return RANK_NAME[rank] ?? String(rank);
}

function handList(hands: string[]): string {
  if (hands.length <= 1) return hands[0] ?? "";
  if (hands.length === 2) return `${hands[0]} or ${hands[1]}`;
  return `${hands.slice(0, -1).join(", ")}, or ${hands[hands.length - 1]}`;
}

export function describeBlind(blind: Blind): string[] {
  const lines: string[] = [];
  for (const debuff of blind.debuffs ?? []) {
    if (debuff.kind === "suit") lines.push(`All ${attention(debuff.suit)} cards are debuffed`);
    else if (debuff.kind === "face") lines.push(`All ${attention("face")} cards are debuffed`);
    else if (debuff.kind === "ranks") lines.push(`${attention(debuff.ranks.map(rankLabel).join(", "))} are debuffed`);
    else if (debuff.kind === "hand_types") {
      const names = handList(debuff.hands);
      const verb = debuff.hands.length > 1 ? "don't" : "doesn't";
      lines.push(debuff.mode === "only" ? `Only ${attention(names)} scores` : `${attention(names)} ${verb} score`);
    } else if (debuff.kind === "max_cards") lines.push(`Hands with more than ${attention(String(debuff.n))} cards don't score`);
    else if (debuff.kind === "min_cards") lines.push(`Hands with fewer than ${attention(String(debuff.n))} cards don't score`);
    else if (debuff.kind === "hand_size") lines.push(`${attention(String(debuff.delta))} hand size`);
    else if (debuff.kind === "lose_dollars_per_card") lines.push(`Lose ${money(`$${debuff.amount}`)} per card played`);
    else if (debuff.kind === "halve_base") lines.push("Halves base chips and Mult");
  }
  if ((blind.chips_mult ?? 2) !== 2) lines.push(`${attention(`${blind.chips_mult}x`)} base chips`);
  if ((blind.dollars ?? 5) !== 5) lines.push(`Reward: ${money(`$${blind.dollars}`)}`);
  if (blind.boss?.showdown) lines.push("Showdown boss");
  if ((blind.boss?.min_ante ?? 1) > 1) lines.push(`From Ante ${attention(String(blind.boss.min_ante))}`);
  if (blind.boss?.max_ante != null) lines.push(`Until Ante ${attention(String(blind.boss.max_ante))}`);
  return lines;
}

function setLabel(set: string, mod?: CreatorMod): string {
  if (set === "Playing") return "Playing cards";
  const custom = mod?.consumable_types?.find((type) => type.key === set);
  return custom?.name || set;
}

export function describeBooster(booster: Booster, mod?: CreatorMod): string[] {
  const set = setLabel(booster.contents?.set ?? "Joker", mod);
  const only = booster.contents?.only_mod ? " from this mod" : "";
  // Saved text keeps #1# and #2#. SMODS.Booster loc_vars supplies choose, then config.extra (the pack size).
  const lines = [`Choose ${attention("#1#")} of up to ${attention("#2#")} ${attention(set)}${only}`];
  if (booster.draw_hand) lines.push("You can play cards from your hand");
  return lines;
}

function fillLocVars(lines: string[], vars: readonly string[]): string[] {
  return lines.map((line) => vars.reduce((text, value, index) => text.replaceAll(`#${index + 1}#`, value), line));
}

/** Preview of the booster text. The saved description still uses #1# (choose) and #2# (size). */
export function boosterPreviewLines(booster: Booster, mod?: CreatorMod): string[] {
  const lines = booster.description_auto ? describeBooster(booster, mod) : (booster.description ?? []);
  const choose = Math.min(Math.max(1, booster.choose || 1), Math.max(1, booster.size || 1));
  const size = Math.max(1, booster.size || 1);
  return fillLocVars(lines, [String(choose), String(size)]);
}

export function describeEnhancement(card: Enhancement): string[] {
  const lines = [...effectLines(card.scored ?? [], "scored"), ...effectLines(card.held ?? [], "held")];
  // #1# is the probability numerator and #2# the denominator, matching loc_vars { num, den }.
  if (card.destroy_chance) lines.push(`{C:green}#1# in #2#{} chance to be destroyed`);
  if (card.replace_base) lines.push("No base chips");
  if (card.no_rank) lines.push("No rank");
  if (card.no_suit) lines.push("No suit");
  if (card.always_scores) lines.push("Always scores");
  return lines;
}

/** Preview of the enhancement text. The saved description still uses #1# in #2# when it can shatter. */
export function enhancementPreviewLines(card: Enhancement): string[] {
  const lines = card.description_auto ? describeEnhancement(card) : (card.description ?? []);
  if (!card.destroy_chance) return lines;
  return fillLocVars(lines, ["1", String(card.destroy_chance)]);
}

export function describeSeal(seal: Seal): string[] {
  const lines = [...effectLines(seal.scored ?? [], "seal"), ...effectLines(seal.end_of_round_held ?? [], "round")];
  if (seal.on_discard?.create) lines.push(`Creates a ${attention(seal.on_discard.create)} card when discarded`);
  return lines;
}

export function describeEdition(edition: Edition): string[] {
  const lines: string[] = [];
  if (edition.chips) lines.push(`{C:chips}+${formatAmount(edition.chips)}{} Chips`);
  if (edition.mult) lines.push(`{C:mult}+${formatAmount(edition.mult)}{} Mult`);
  if (edition.xmult > 1) lines.push(`{X:mult,C:white}X${formatAmount(edition.xmult)}{} Mult`);
  if (edition.extra_slot) lines.push(`${attention("+1")} card slot`);
  if (edition.extra_cost) lines.push(`Costs ${money(`$${edition.extra_cost}`)} extra`);
  if (edition.look === "none" && lines.length === 0) lines.push("No extra effect");
  return lines;
}

export function finishBlind(blind: Blind): Blind {
  if (blind.description_auto) blind.description = describeBlind(blind);
  return blind;
}
export function finishBooster(booster: Booster, mod?: CreatorMod): Booster {
  if (booster.description_auto) booster.description = describeBooster(booster, mod);
  return booster;
}
export function finishEnhancement(card: Enhancement): Enhancement {
  if (card.description_auto) card.description = describeEnhancement(card);
  return card;
}
export function finishSeal(seal: Seal): Seal {
  if (seal.description_auto) seal.description = describeSeal(seal);
  return seal;
}
export function finishEdition(edition: Edition): Edition {
  if (edition.description_auto) edition.description = describeEdition(edition);
  return edition;
}

export function inRunWarnings(mod: CreatorMod): string[] {
  const warnings: string[] = [];
  for (const blind of mod.blinds ?? []) {
    if (!blind.debuffs?.length) warnings.push(`${blind.name || "A blind"} has no debuff.`);
  }
  for (const booster of mod.boosters ?? []) {
    if (!booster.contents?.only_mod) continue;
    const set = booster.contents.set;
    const count =
      set === "Joker"
        ? (mod.jokers ?? []).length
        : (mod.consumables ?? []).filter((card) => card.set === set).length;
    if (count === 0) warnings.push(`${booster.name || "A pack"} is limited to this mod, which has no ${setLabel(set, mod)} cards.`);
  }
  for (const card of mod.enhancements ?? []) {
    if (!card.scored?.length && !card.held?.length && !card.destroy_chance) warnings.push(`${card.name || "An enhancement"} does nothing yet.`);
  }
  for (const seal of mod.seals ?? []) {
    if (!seal.scored?.length && !seal.end_of_round_held?.length && !seal.on_discard?.create) warnings.push(`${seal.name || "A seal"} does nothing yet.`);
  }
  for (const edition of mod.editions ?? []) {
    if (edition.look === "none" && !edition.chips && !edition.mult && !(edition.xmult > 1) && !edition.extra_slot) {
      warnings.push(`${edition.name || "An edition"} has no look and no effect.`);
    }
  }
  return warnings;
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
  const text = (Math.round(n * 1000) / 1000).toString();
  return text.includes("e") ? "0" : text;
}

function pad(level: number, line: string): string {
  return `${"    ".repeat(level)}${line}`;
}

function locText(name: string, lines: string[], extra?: string): string[] {
  const text = (lines.length ? lines : [" "]).map((line) => pad(3, `${luaString(line)},`));
  const tail = extra ? [pad(2, extra)] : [];
  return [pad(1, "loc_txt = {"), pad(2, `name = ${luaString(name)},`), pad(2, "text = {"), ...text, pad(2, "},"), ...tail, pad(1, "},")];
}

function atlasBlock(classPrefix: string, key: string, px: number, py: number, animation = false): string[] {
  const atlas = `${classPrefix}_${key}`;
  const lines = ["SMODS.Atlas {", pad(1, `key = ${luaString(atlas)},`), pad(1, `path = ${luaString(`${atlas}.png`)},`), pad(1, `px = ${px},`), pad(1, `py = ${py},`)];
  if (animation) lines.push(pad(1, 'atlas_table = "ANIMATION_ATLAS",'));
  lines.push("}");
  return lines;
}

interface Tally {
  chips: number;
  mult: number;
  xmult: number;
  dollars: number;
  repetitions: number;
}

function tally(effects: Effect[]): Tally {
  const out: Tally = { chips: 0, mult: 0, xmult: 1, dollars: 0, repetitions: 0 };
  for (const effect of effects ?? []) {
    if (effect.kind === "chips") out.chips += effect.amount;
    else if (effect.kind === "mult") out.mult += effect.amount;
    else if (effect.kind === "xmult") out.xmult *= effect.amount;
    else if (effect.kind === "dollars") out.dollars += effect.amount;
    else if (effect.kind === "repetitions") out.repetitions += effect.amount;
  }
  return out;
}

function retLines(level: number, totals: Tally, seed: string): string[] {
  const parts: string[] = [];
  if (totals.chips) parts.push(`chips = ${luaNumber(totals.chips)}`);
  if (totals.mult) parts.push(`mult = ${luaNumber(totals.mult)}`);
  if (totals.xmult > 1) parts.push(`x_mult = ${luaNumber(totals.xmult)}`);
  if (totals.dollars) parts.push(`dollars = ${luaNumber(totals.dollars)}`);
  if (totals.repetitions) parts.push(`repetitions = ${luaNumber(totals.repetitions)}`);
  if (!parts.length) return [];
  return [pad(level, `return { ${parts.join(", ")} } -- ${seed}`)].map((line) => line.replace(` -- ${seed}`, ""));
}

function luaBlind(blind: Blind): string[] {
  const lines = [
    ...atlasBlock("bl", blind.key, 34, 34, true),
    "",
    "SMODS.Blind {",
    pad(1, `key = ${luaString(blind.key)},`),
    ...locText(blind.name, blind.description ?? []),
    pad(1, `atlas = ${luaString(`bl_${blind.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, `dollars = ${luaNumber(blind.dollars)},`),
    pad(1, `mult = ${luaNumber(blind.chips_mult)},`),
    pad(1, `boss_colour = HEX(${luaString(blind.colour)}),`),
    pad(1, `boss = { min = ${luaNumber(blind.boss.min_ante)}, showdown = ${blind.boss.showdown ? "true" : "false"} },`),
    pad(1, "discovered = true,"),
  ];
  if (blind.boss.max_ante != null) {
    lines.push(pad(1, "in_pool = function(self)"));
    lines.push(pad(2, "local ante = (G.GAME and G.GAME.round_resets and G.GAME.round_resets.ante) or 1"));
    lines.push(pad(2, `if ante < ${luaNumber(blind.boss.min_ante)} then return false end`));
    lines.push(pad(2, `if ante > ${luaNumber(blind.boss.max_ante)} then return false end`));
    lines.push(pad(2, "return true"));
    lines.push(pad(1, "end,"));
  }
  const cardDebuffs = blind.debuffs.filter((debuff) => debuff.kind === "suit" || debuff.kind === "face" || debuff.kind === "ranks");
  if (cardDebuffs.length) {
    lines.push(pad(1, "recalc_debuff = function(self, card, from_blind)"));
    lines.push(pad(2, "if not card or card.area == G.jokers then return false end"));
    const checks: string[] = [];
    for (const debuff of cardDebuffs) {
      if (debuff.kind === "suit") checks.push(`card:is_suit(${luaString(debuff.suit)})`);
      else if (debuff.kind === "face") checks.push("card:is_face()");
      else if (debuff.kind === "ranks") checks.push(`(${debuff.ranks.map((rank) => `card:get_id() == ${luaNumber(rank)}`).join(" or ")})`);
    }
    lines.push(pad(2, `return ${checks.join(" or ")}`));
    lines.push(pad(1, "end,"));
  }
  const handDebuffs = blind.debuffs.filter((debuff) => debuff.kind === "hand_types" || debuff.kind === "max_cards" || debuff.kind === "min_cards");
  if (handDebuffs.length) {
    lines.push(pad(1, "debuff_hand = function(self, cards, hand, handname, check)"));
    for (const debuff of handDebuffs) {
      if (debuff.kind === "max_cards") lines.push(pad(2, `if #cards > ${luaNumber(debuff.n)} then return true end`));
      else if (debuff.kind === "min_cards") lines.push(pad(2, `if #cards < ${luaNumber(debuff.n)} then return true end`));
      else if (debuff.kind === "hand_types") {
        const names = debuff.hands.map((hand) => `handname == ${luaString(hand)}`).join(" or ");
        lines.push(pad(2, debuff.mode === "only" ? `if not (${names}) then return true end` : `if ${names} then return true end`));
      }
    }
    lines.push(pad(2, "return false"));
    lines.push(pad(1, "end,"));
  }
  const size = blind.debuffs.filter((debuff) => debuff.kind === "hand_size").reduce((sum, debuff) => sum + (debuff.kind === "hand_size" ? debuff.delta : 0), 0);
  if (size) {
    lines.push(pad(1, "set_blind = function(self)"));
    lines.push(pad(2, `if G.hand then G.hand:change_size(${luaNumber(size)}) end`));
    lines.push(pad(2, "self.bmm_hand_size = true"));
    lines.push(pad(1, "end,"));
    lines.push(pad(1, "disable = function(self)"));
    lines.push(pad(2, "if self.bmm_hand_size and G.hand then"));
    lines.push(pad(3, `G.hand:change_size(${luaNumber(-size)})`));
    lines.push(pad(3, "self.bmm_hand_size = false"));
    lines.push(pad(2, "end"));
    lines.push(pad(1, "end,"));
    lines.push(pad(1, "defeat = function(self)"));
    lines.push(pad(2, "if self.bmm_hand_size and G.hand then"));
    lines.push(pad(3, `G.hand:change_size(${luaNumber(-size)})`));
    lines.push(pad(3, "self.bmm_hand_size = false"));
    lines.push(pad(2, "end"));
    lines.push(pad(1, "end,"));
  }
  const dollars = blind.debuffs.filter((debuff) => debuff.kind === "lose_dollars_per_card").reduce((sum, debuff) => sum + (debuff.kind === "lose_dollars_per_card" ? debuff.amount : 0), 0);
  if (dollars) {
    lines.push(pad(1, "press_play = function(self)"));
    lines.push(pad(2, "local n = G.play and #G.play.cards or 0"));
    lines.push(pad(2, `ease_dollars(-${luaNumber(dollars)} * n)`));
    lines.push(pad(2, "return true"));
    lines.push(pad(1, "end,"));
  }
  if (blind.debuffs.some((debuff) => debuff.kind === "halve_base")) {
    lines.push(pad(1, "modify_hand = function(self, cards, poker_hands, text, mult, hand_chips)"));
    lines.push(pad(2, "mult = math.max(math.floor(mult * 0.5 + 0.5), 1)"));
    lines.push(pad(2, "hand_chips = math.max(math.floor(hand_chips * 0.5 + 0.5), 0)"));
    lines.push(pad(2, "return mult, hand_chips, true"));
    lines.push(pad(1, "end,"));
  }
  lines.push("}");
  return lines;
}

function packPool(mod: CreatorMod, set: string): string[] {
  if (set === "Joker") return (mod.jokers ?? []).map((joker) => runtimeKey(mod.prefix, "joker", { source: "mod", key: joker.key }));
  if (set === "Playing") return [];
  return (mod.consumables ?? []).filter((card) => card.set === set).map((card) => runtimeKey(mod.prefix, "consumable", { source: "mod", key: card.key }));
}

function luaBooster(mod: CreatorMod, booster: Booster): string[] {
  const set = booster.contents.set === "Playing" ? "Base" : booster.contents.set;
  const pool = booster.contents.only_mod ? packPool(mod, booster.contents.set) : [];
  const lines = [
    ...atlasBlock("p", booster.key, 71, 95),
    "",
    "SMODS.Booster {",
    pad(1, `key = ${luaString(booster.key)},`),
    ...locText(booster.name, booster.description ?? [], `group_name = ${luaString(booster.name)},`),
    pad(1, `atlas = ${luaString(`p_${booster.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, `cost = ${luaNumber(booster.cost)},`),
    pad(1, `weight = ${luaNumber(booster.weight)},`),
    pad(1, `config = { extra = ${luaNumber(booster.size)}, choose = ${luaNumber(booster.choose)} },`),
    pad(1, `draw_hand = ${booster.draw_hand ? "true" : "false"},`),
    pad(1, "discovered = true,"),
    pad(1, "create_card = function(self, card, i)"),
  ];
  if (pool.length) {
    const keys = pool.map((key) => luaString(key)).join(", ");
    lines.push(pad(2, `local pool = { ${keys} }`));
    lines.push(pad(2, `local key = pseudorandom_element(pool, pseudoseed(self.key .. tostring(i or 1)))`));
    lines.push(pad(2, "return { key = key, area = G.pack_cards, skip_materialize = true, soulable = true, key_append = 'bmm' }"));
  } else {
    lines.push(pad(2, `return { set = ${luaString(set)}, area = G.pack_cards, skip_materialize = true, soulable = true, key_append = 'bmm' }`));
  }
  lines.push(pad(1, "end,"));
  lines.push(pad(1, "ease_background_colour = function(self)"));
  lines.push(pad(2, `ease_colour(G.C.DYN_UI.MAIN, HEX(${luaString(booster.colour)}))`));
  lines.push(pad(2, `ease_background_colour{ new_colour = HEX(${luaString(booster.colour)}), special_colour = G.C.BLACK, contrast = 2 }`));
  lines.push(pad(1, "end,"));
  lines.push("}");
  return lines;
}

function scoringBody(level: number, totals: Tally): string[] {
  const body = retLines(level, totals, "");
  return body;
}

function luaEnhancement(card: Enhancement): string[] {
  const scored = tally(card.scored ?? []);
  const held = tally(card.held ?? []);
  const extra: string[] = [];
  if (card.destroy_chance) extra.push(`odds = ${luaNumber(card.destroy_chance)}`);
  if (scored.mult) extra.push(`mult = ${luaNumber(scored.mult)}`);
  if (scored.chips) extra.push(`chips = ${luaNumber(scored.chips)}`);
  if (scored.xmult > 1) extra.push(`x_mult = ${luaNumber(scored.xmult)}`);
  const lines = [
    ...atlasBlock("m", card.key, 71, 95),
    "",
    "SMODS.Enhancement {",
    pad(1, `key = ${luaString(card.key)},`),
    ...locText(card.name, card.description ?? []),
    pad(1, `atlas = ${luaString(`m_${card.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, `config = { extra = { ${extra.join(", ")} } },`),
    pad(1, `replace_base_card = ${card.replace_base ? "true" : "false"},`),
    pad(1, `no_rank = ${card.no_rank ? "true" : "false"},`),
    pad(1, `no_suit = ${card.no_suit ? "true" : "false"},`),
    pad(1, `always_scores = ${card.always_scores ? "true" : "false"},`),
    pad(1, `weight = ${luaNumber(card.weight)},`),
  ];
  if (card.destroy_chance) lines.push(pad(1, "shatters = true,"));
  if (card.destroy_chance) {
    lines.push(pad(1, "loc_vars = function(self, info_queue, card)"));
    lines.push(pad(2, `local num, den = SMODS.get_probability_vars(card, 1, card.ability.extra.odds, ${luaString(card.key)})`));
    lines.push(pad(2, "return { vars = { num, den } }"));
    lines.push(pad(1, "end,"));
  }
  const needsCalc = card.scored.length || card.held.length || card.destroy_chance;
  if (needsCalc) {
    lines.push(pad(1, "calculate = function(self, card, context)"));
    if (card.scored.length) {
      lines.push(pad(2, "if context.main_scoring and context.cardarea == G.play then"));
      lines.push(...scoringBody(3, scored));
      lines.push(pad(2, "end"));
    }
    if (held.mult || held.xmult > 1) {
      lines.push(pad(2, "if context.main_scoring and context.cardarea == G.hand then"));
      lines.push(...scoringBody(3, { ...held, dollars: 0, chips: 0, repetitions: 0 }));
      lines.push(pad(2, "end"));
    }
    if (held.dollars) {
      lines.push(pad(2, "if context.end_of_round and context.individual and context.cardarea == G.hand then"));
      lines.push(pad(3, `return { dollars = ${luaNumber(held.dollars)} }`));
      lines.push(pad(2, "end"));
    }
    if (card.destroy_chance) {
      lines.push(pad(2, "if context.destroy_card and context.cardarea == G.play and context.destroy_card == card and SMODS.pseudorandom_probability(card, self.key, 1, card.ability.extra.odds) then"));
      lines.push(pad(3, "return { remove = true }"));
      lines.push(pad(2, "end"));
    }
    lines.push(pad(1, "end,"));
  }
  lines.push("}");
  return lines;
}

function luaSeal(seal: Seal): string[] {
  const scored = tally(seal.scored ?? []);
  const held = tally(seal.end_of_round_held ?? []);
  const lines = [
    ...atlasBlock("seal", seal.key, 71, 95),
    "",
    "SMODS.Seal {",
    pad(1, `key = ${luaString(seal.key)},`),
    ...locText(seal.name, seal.description ?? []),
    pad(1, `atlas = ${luaString(`seal_${seal.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, `badge_colour = HEX(${luaString(seal.badge_colour)}),`),
    pad(1, `weight = ${luaNumber(seal.weight)},`),
    pad(1, "discovered = true,"),
    pad(1, "config = {},"),
  ];
  const needs = seal.scored.length || seal.end_of_round_held.length || seal.on_discard.create;
  if (needs) {
    lines.push(pad(1, "calculate = function(self, card, context)"));
    if (scored.repetitions) {
      lines.push(pad(2, "if context.repetition and context.cardarea == G.play then"));
      lines.push(pad(3, `return { repetitions = ${luaNumber(scored.repetitions)} }`));
      lines.push(pad(2, "end"));
    }
    if (scored.chips || scored.mult || scored.xmult > 1 || scored.dollars) {
      lines.push(pad(2, "if context.main_scoring and context.cardarea == G.play then"));
      lines.push(...scoringBody(3, { ...scored, repetitions: 0 }));
      lines.push(pad(2, "end"));
    }
    if (held.dollars) {
      lines.push(pad(2, "if context.end_of_round and context.individual and context.cardarea == G.hand then"));
      lines.push(pad(3, `return { dollars = ${luaNumber(held.dollars)} }`));
      lines.push(pad(2, "end"));
    }
    if (seal.on_discard.create) {
      lines.push(pad(2, "if context.discard then"));
      lines.push(pad(3, "if G.consumeables and #G.consumeables.cards < G.consumeables.config.card_limit then"));
      lines.push(pad(4, `SMODS.add_card({ set = ${luaString(seal.on_discard.create)}, area = G.consumeables, key_append = 'seal' })`));
      lines.push(pad(3, "end"));
      lines.push(pad(2, "end"));
    }
    lines.push(pad(1, "end,"));
  }
  lines.push("}");
  return lines;
}

const EDITION_SOUND: Record<Exclude<EditionLook, "none">, string> = {
  foil: '{ sound = "foil1", per = 1.2, vol = 0.4 }',
  holo: "{ sound = \"holo1\", per = 1.2 * 1.58, vol = 0.4 }",
  polychrome: '{ sound = "polychrome1", per = 1.2, vol = 0.7 }',
  negative: '{ sound = "negative", per = 1.5, vol = 0.4 }',
};

function luaEdition(edition: Edition): string[] {
  const config: string[] = [];
  if (edition.chips) config.push(`chips = ${luaNumber(edition.chips)}`);
  if (edition.mult) config.push(`mult = ${luaNumber(edition.mult)}`);
  if (edition.xmult > 1) config.push(`x_mult = ${luaNumber(edition.xmult)}`);
  if (edition.extra_slot) config.push("card_limit = 1");
  const lines = [
    "SMODS.Edition {",
    pad(1, `key = ${luaString(edition.key)},`),
    ...locText(edition.name, edition.description ?? []),
  ];
  if (edition.look === "none") lines.push(pad(1, "shader = false,"));
  else {
    lines.push(pad(1, "prefix_config = { shader = false },"));
    lines.push(pad(1, `shader = ${luaString(edition.look)},`));
    lines.push(pad(1, `sound = ${EDITION_SOUND[edition.look]},`));
  }
  lines.push(pad(1, `config = { ${config.join(", ")} },`));
  lines.push(pad(1, `weight = ${luaNumber(edition.weight)},`));
  lines.push(pad(1, `in_shop = ${edition.in_shop ? "true" : "false"},`));
  if (edition.extra_cost) lines.push(pad(1, `extra_cost = ${luaNumber(edition.extra_cost)},`));
  lines.push(pad(1, "unlocked = true,"));
  lines.push(pad(1, "discovered = true,"));
  const give = edition.chips || edition.mult || edition.xmult > 1;
  if (give) {
    lines.push(pad(1, "calculate = function(self, card, context)"));
    lines.push(pad(2, "if context.main_scoring and context.cardarea == G.play then"));
    const parts: string[] = [];
    if (edition.chips) parts.push(`chips = card.edition.chips`);
    if (edition.mult) parts.push(`mult = card.edition.mult`);
    if (edition.xmult > 1) parts.push(`x_mult = card.edition.x_mult`);
    lines.push(pad(3, `return { ${parts.join(", ")} }`));
    lines.push(pad(2, "end"));
    if (edition.chips || edition.mult) {
      const parts2: string[] = [];
      if (edition.chips) parts2.push("chips = card.edition.chips");
      if (edition.mult) parts2.push("mult = card.edition.mult");
      lines.push(pad(2, "if context.pre_joker then"));
      lines.push(pad(3, `return { ${parts2.join(", ")} }`));
      lines.push(pad(2, "end"));
    }
    if (edition.xmult > 1) {
      lines.push(pad(2, "if context.post_joker then"));
      lines.push(pad(3, "return { x_mult = card.edition.x_mult }"));
      lines.push(pad(2, "end"));
    }
    lines.push(pad(1, "end,"));
  }
  lines.push("}");
  return lines;
}

export function emitInRun(mod: CreatorMod): string[] {
  const lines: string[] = [];
  for (const blind of mod.blinds ?? []) {
    lines.push(...luaBlind(blind));
    lines.push("");
  }
  for (const booster of mod.boosters ?? []) {
    lines.push(...luaBooster(mod, booster));
    lines.push("");
  }
  for (const card of mod.enhancements ?? []) {
    lines.push(...luaEnhancement(card));
    lines.push("");
  }
  for (const seal of mod.seals ?? []) {
    lines.push(...luaSeal(seal));
    lines.push("");
  }
  for (const edition of mod.editions ?? []) {
    lines.push(...luaEdition(edition));
    lines.push("");
  }
  return lines;
}

export function enhancementPhrase(mod: CreatorMod | undefined, ref: ItemRef): string {
  const name = itemLabel(mod ?? {}, "enhancement", ref);
  return ref.source === "vanilla" ? `${name} Cards` : name;
}
