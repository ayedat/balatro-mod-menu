// Round 1 run setup (decks, vouchers, challenges, tags).
//
// Checked against Steamodded `main` on 2026-12-12:
// - `src/game_object.lua`: `SMODS.Back` (`class_prefix = 'b'`, `set = 'Back'`,
//   `apply` is invoked from `Back:apply_to_run` via `lovely/back.toml`),
//   `SMODS.Voucher` (`class_prefix = 'v'`, `cost = 10`, `requires` is a
//   string array — `lsp_def/classes/voucher.lua`), `SMODS.Challenge`
//   (`rules`, `jokers`, `consumeables` — that spelling — `vouchers`,
//   `restrictions`, `deck`), `SMODS.Tag` (`class_prefix = 'tag'`,
//   `min_ante`, `atlas = 'tags'`). `SMODS.add_prefixes` writes the mod
//   prefix first and the class prefix in front, so a mod joker `cool` in
//   prefix `demo` is `j_demo_cool`.
// - `lovely/back.toml`: `config.jokers` is a list of center keys added at
//   run start. Vanilla `Back:apply_to_run` still reads `config.dollars`,
//   `hands`, `discards`, `hand_size`, `joker_slot`, `consumable_slot`,
//   `consumables`, and a single `config.voucher` (the patch sits in front
//   of that check).
// - `lovely/playing_card.toml`: `initial_deck.suits` / `initial_deck.ranks`
//   (or `Suits` / `Ranks`) whitelist starting cards. Compared to `v.suit`
//   and `v.value`, which `SMODS.inject_p_card` sets to the suit key
//   (`Spades`) and rank key (`Ace`, `10`, `2`). A mod suit or rank is
//   stored as its bare key and emitted as `<prefix>_<key>` (the registered
//   key). Challenge `yes_suits` / `yes_ranks` use `card_key`, which is the
//   same prefixed key for mod items and `S`/`T`/`A` for vanilla.
// - `lovely/center.toml`: if a voucher defines `redeem`, `Card:apply_to_run`
//   calls it and skips the vanilla name switch.
// - `src/utils.lua`: `SMODS.add_card` / `SMODS.create_card` (`key`, `set`,
//   `rarity`, `area`), `SMODS.change_free_rerolls`, `SMODS.add_booster_to_shop`.
//   `CardArea:change_size` is the card-limit patch (`lovely/card_limit.toml`).
//   `G.GAME.shop.joker_max` is what the shop width reads (`lovely/shop.toml`).
//   `calculate_reroll_cost` is what `change_free_rerolls` calls.
// - docs.smods.dev `SMODS.Challenge`: custom rule ids include `no_reward`,
//   `no_interest`, `no_extra_hand_money`, `no_shop_jokers`, `all_eternal`,
//   `inflation`, `chips_dollar_cap`. Modifiers set `G.GAME.starting_params`
//   for `dollars`, `hands`, `discards`, `hand_size`, `joker_slots`,
//   `consumable_slots`, `reroll_cost`. `deck.yes_suits` / `yes_ranks` are
//   card_key tables (`S`, `T`, `A`). `deck.enhancement` is a center key
//   (`m_gold`). `restrictions.banned_other` entries use `type = 'blind'`.
//   `jokers[].edition` is written without the `e_` prefix. Tag `apply`
//   must check `context.type` and call `tag:yep`.
// - `src/game_object.lua` suit/rank `card_key`s: Spades S, Hearts H,
//   Clubs C, Diamonds D; 10 is T; faces J Q K A.
// - Rarity has no class prefix, so a custom rarity key is `<prefix>_<key>`.
//
// `G.GAME.interest_cap` and `G.GAME.discount_percent` are the vanilla shop
// fields (Seed Money / Clearance Sale). SMODS does not replace them.
// Opening a pack calls `Card:open` after `SMODS.create_card`; there is no
// SMODS helper that opens a pack immediately (`add_booster_to_shop` only
// puts one in the shop).

import type {
  Challenge,
  ChallengeEdition,
  ChallengeJoker,
  ChallengeModifiers,
  ChallengeRule,
  CreatorMod,
  Deck,
  DeckStart,
  ItemRef,
  Tag,
  TagReward,
  Voucher,
  VoucherEffect,
  VoucherSlot,
} from "./types";
import {
  CLASS_PREFIX,
  ENHANCEMENT_ALIASES,
  isVanillaKey,
  legacyCenterRef,
  rankCardKey,
  rankObjectKey,
  suitCardKey,
  vanillaName,
  type ArtKind,
  type ItemKind,
} from "./vanillaItems";

const ID_RE = /^[a-z0-9_]{1,32}$/;

const SUITS = ["Spades", "Hearts", "Clubs", "Diamonds"] as const;
type SuitName = (typeof SUITS)[number];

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

export const CHALLENGE_RULES: { id: string; label: string; detail: string }[] = [
  { id: "no_reward", label: "No blind reward", detail: "Beating a blind pays nothing" },
  { id: "no_interest", label: "No interest", detail: "Cash at the end of the round earns nothing" },
  { id: "no_extra_hand_money", label: "No money per hand", detail: "Leftover hands don't pay" },
  { id: "no_shop_jokers", label: "No shop jokers", detail: "The shop never sells jokers" },
  { id: "all_eternal", label: "All jokers eternal", detail: "Jokers can't be sold or destroyed" },
  { id: "inflation", label: "Inflation", detail: "Prices go up every ante" },
  { id: "chips_dollar_cap", label: "Chips capped by money", detail: "Chips can't score past your dollars" },
];

const RULE_IDS = new Set(CHALLENGE_RULES.map((rule) => rule.id));

export const VOUCHER_EFFECT_KINDS: { id: VoucherEffect["kind"]; label: string }[] = [
  { id: "hand_size", label: "Hand size" },
  { id: "hands", label: "Hands" },
  { id: "discards", label: "Discards" },
  { id: "joker_slots", label: "Joker slots" },
  { id: "consumable_slots", label: "Consumable slots" },
  { id: "shop_slots", label: "Shop slots" },
  { id: "dollars", label: "Dollars, once" },
  { id: "interest_cap", label: "Interest cap" },
  { id: "reroll_discount", label: "Cheaper rerolls" },
  { id: "shop_discount", label: "Shop discount" },
];

export const TAG_REWARD_KINDS: { id: TagReward["kind"]; label: string }[] = [
  { id: "dollars", label: "Dollars" },
  { id: "booster", label: "Free pack" },
  { id: "create", label: "Create a card" },
  { id: "free_reroll", label: "Free rerolls" },
];

const SLOT_KINDS = new Set<VoucherSlot>(["hand_size", "hands", "discards", "joker_slots", "consumable_slots", "shop_slots"]);

export const CREATE_SETS = ["Joker", "Tarot", "Planet", "Spectral"] as const;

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

function joinAnd(parts: string[]): string {
  if (parts.length <= 1) return parts[0] ?? "";
  if (parts.length === 2) return `${parts[0]} and ${parts[1]}`;
  return `${parts.slice(0, -1).join(", ")}, and ${parts[parts.length - 1]}`;
}

function isSuit(value: string): value is SuitName {
  return (SUITS as readonly string[]).includes(value);
}

function emptyStart(): DeckStart {
  return {
    dollars: 0,
    hands: 0,
    discards: 0,
    hand_size: 0,
    joker_slots: 0,
    consumable_slots: 0,
    suits: null,
    ranks: null,
    enhancement: null,
    jokers: [],
    consumables: [],
    vouchers: [],
  };
}

function emptyModifiers(): ChallengeModifiers {
  return {
    dollars: null,
    hands: null,
    discards: null,
    hand_size: null,
    joker_slots: null,
    consumable_slots: null,
    reroll_cost: null,
  };
}

function placeholder(bg: string, fg: string, glyph: string) {
  return { bg, fg, glyph };
}

function asObject(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" ? (value as Record<string, unknown>) : null;
}

export function defaultVoucherEffect(kind: VoucherEffect["kind"]): VoucherEffect {
  switch (kind) {
    case "shop_discount":
      return { kind, percent: 25 };
    case "interest_cap":
      return { kind, amount: 10 };
    case "reroll_discount":
      return { kind, amount: 1 };
    case "dollars":
      return { kind, amount: 10 };
    default:
      return { kind, amount: 1 };
  }
}

export function defaultTagReward(kind: TagReward["kind"]): TagReward {
  switch (kind) {
    case "dollars":
      return { kind, amount: 15 };
    case "booster":
      return { kind, pack: { source: "vanilla", key: "p_arcana_normal_1" } };
    case "create":
      return { kind, item: null, set: "Joker" };
    case "free_reroll":
      return { kind, count: 1 };
  }
}

export function redDeck(): ItemRef {
  return { source: "vanilla", key: "b_red" };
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

export function makeDeck(key: string, name: string, start: DeckStart = emptyStart()): Deck {
  return { ...baseCard(key, name, "1E3A5F", "F4E4C4", "D"), start };
}

export function makeVoucher(key: string, name: string, effects: VoucherEffect[]): Voucher {
  return { ...baseCard(key, name, "3A2A14", "F2D48A", "V"), cost: 10, requires: null, effects };
}

export function makeTag(key: string, name: string, reward: TagReward): Tag {
  return { ...baseCard(key, name, "1F4A38", "D6F5E3", "T"), min_ante: 1, reward };
}

export function makeChallenge(key: string, name: string, rules: ChallengeRule[]): Challenge {
  return {
    key,
    name,
    deck: redDeck(),
    rules,
    modifiers: emptyModifiers(),
    jokers: [],
    consumables: [],
    vouchers: [],
    banned: { jokers: [], consumables: [], vouchers: [], tags: [], blinds: [] },
    suits: null,
    ranks: null,
  };
}

const DECK_TEMPLATES: { id: string; blurb: string; build: (key: string) => Deck }[] = [
  {
    id: "gilded_start",
    blurb: "Start with $10 more, and every card is Gold",
    build: (key) => makeDeck(key, "Gilded Start", { ...emptyStart(), dollars: 10, enhancement: { source: "vanilla", key: "m_gold" } }),
  },
  {
    id: "spade_purist",
    blurb: "Spades only, and +1 hand",
    build: (key) => makeDeck(key, "Spade Purist", { ...emptyStart(), hands: 1, suits: ["Spades"] }),
  },
];

const VOUCHER_TEMPLATES: { id: string; blurb: string; build: (key: string) => Voucher }[] = [
  {
    id: "big_pockets",
    blurb: "+1 hand size",
    build: (key) => makeVoucher(key, "Big Pockets", [{ kind: "hand_size", amount: 1 }]),
  },
  {
    id: "coupon_book",
    blurb: "25% off the shop",
    build: (key) => makeVoucher(key, "Coupon Book", [{ kind: "shop_discount", percent: 25 }]),
  },
];

const TAG_TEMPLATES: { id: string; blurb: string; build: (key: string) => Tag }[] = [
  {
    id: "pay_day",
    blurb: "Gain $15",
    build: (key) => makeTag(key, "Pay Day", { kind: "dollars", amount: 15 }),
  },
  {
    id: "free_pack",
    blurb: "Open a free Arcana Pack",
    build: (key) => makeTag(key, "Free Pack", { kind: "booster", pack: { source: "vanilla", key: "p_arcana_normal_1" } }),
  },
];

const CHALLENGE_TEMPLATES: { id: string; blurb: string; build: (key: string) => Challenge }[] = [
  {
    id: "glass_ceiling",
    blurb: "Every joker is eternal, and interest is off",
    build: (key) => makeChallenge(key, "Glass Ceiling", [{ id: "all_eternal" }, { id: "no_interest" }]),
  },
];

export function deckTemplateChoices(): TemplateChoice[] {
  return DECK_TEMPLATES.map(({ id, blurb, build }) => ({ id, name: build("x").name, blurb }));
}

export function voucherTemplateChoices(): TemplateChoice[] {
  return VOUCHER_TEMPLATES.map(({ id, blurb, build }) => ({ id, name: build("x").name, blurb }));
}

export function tagTemplateChoices(): TemplateChoice[] {
  return TAG_TEMPLATES.map(({ id, blurb, build }) => ({ id, name: build("x").name, blurb }));
}

export function challengeTemplateChoices(): TemplateChoice[] {
  return CHALLENGE_TEMPLATES.map(({ id, blurb, build }) => ({ id, name: build("x").name, blurb }));
}

export function deckFromTemplate(id: string, key: string): Deck | null {
  const found = DECK_TEMPLATES.find((item) => item.id === id);
  return found ? finishDeck(found.build(key)) : null;
}

export function voucherFromTemplate(id: string, key: string): Voucher | null {
  const found = VOUCHER_TEMPLATES.find((item) => item.id === id);
  return found ? finishVoucher(found.build(key)) : null;
}

export function tagFromTemplate(id: string, key: string): Tag | null {
  const found = TAG_TEMPLATES.find((item) => item.id === id);
  return found ? finishTag(found.build(key)) : null;
}

export function challengeFromTemplate(id: string, key: string): Challenge | null {
  const found = CHALLENGE_TEMPLATES.find((item) => item.id === id);
  return found ? found.build(key) : null;
}

function numOr(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function intOrNull(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function copyRef(value: unknown): ItemRef | null {
  const obj = asObject(value);
  if (!obj) return null;
  const source = obj.source === "mod" ? "mod" : obj.source === "vanilla" ? "vanilla" : null;
  if (!source || typeof obj.key !== "string") return null;
  return { source, key: obj.key };
}

function copyRefs(value: unknown): ItemRef[] {
  if (!Array.isArray(value)) return [];
  return value.flatMap((item) => {
    const ref = copyRef(item);
    return ref ? [ref] : [];
  });
}

function fillPlaceholder(target: { placeholder?: { bg: string; fg: string; glyph: string } }, bg: string, fg: string, glyph: string) {
  const current = target.placeholder;
  target.placeholder = {
    bg: typeof current?.bg === "string" && current.bg ? current.bg : bg,
    fg: typeof current?.fg === "string" && current.fg ? current.fg : fg,
    glyph: typeof current?.glyph === "string" && current.glyph ? current.glyph : glyph,
  };
}

function keepPoolSuit(value: unknown): string | null {
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (isSuit(trimmed)) return trimmed;
  const key = trimmed.toLowerCase();
  return ID_RE.test(key) ? key : null;
}

function keepPoolRank(value: unknown): number | string | null {
  if (typeof value === "number" && Number.isInteger(value) && value >= 2 && value <= 14) return value;
  if (typeof value === "string") {
    const key = value.trim().toLowerCase();
    if (ID_RE.test(key)) return key;
  }
  return null;
}

function poolList<T>(value: unknown, keep: (item: unknown) => T | null): T[] | null {
  if (!Array.isArray(value)) return null;
  const next = value.flatMap((item) => {
    const kept = keep(item);
    return kept === null ? [] : [kept];
  });
  return next.length ? next : null;
}

function fillDeck(deck: Deck): void {
  deck.description = Array.isArray(deck.description) ? deck.description.map((line) => String(line)) : [];
  if (typeof deck.description_auto !== "boolean") deck.description_auto = true;
  deck.has_art = Boolean(deck.has_art);
  fillPlaceholder(deck, "1E3A5F", "F4E4C4", "D");
  const start = asObject(deck.start);
  const suits = start ? poolList(start.suits, keepPoolSuit) : null;
  const ranks = start ? poolList(start.ranks, keepPoolRank) : null;
  const enhancement = start && start.enhancement != null ? legacyCenterRef(start.enhancement, ENHANCEMENT_ALIASES) : null;
  deck.start = {
    dollars: numOr(start?.dollars, 0),
    hands: numOr(start?.hands, 0),
    discards: numOr(start?.discards, 0),
    hand_size: numOr(start?.hand_size, 0),
    joker_slots: numOr(start?.joker_slots, 0),
    consumable_slots: numOr(start?.consumable_slots, 0),
    suits: start && start.suits === null ? null : suits && suits.length ? suits : null,
    ranks: start && start.ranks === null ? null : ranks && ranks.length ? ranks : null,
    enhancement: start && start.enhancement === null ? null : enhancement,
    jokers: copyRefs(start?.jokers),
    consumables: copyRefs(start?.consumables),
    vouchers: copyRefs(start?.vouchers),
  };
}

function fillEffect(value: unknown): VoucherEffect | null {
  const obj = asObject(value);
  if (!obj || typeof obj.kind !== "string") return null;
  if (obj.kind === "shop_discount") return { kind: "shop_discount", percent: numOr(obj.percent, 25) };
  if (SLOT_KINDS.has(obj.kind as VoucherSlot) || obj.kind === "dollars" || obj.kind === "interest_cap" || obj.kind === "reroll_discount") {
    return { kind: obj.kind as VoucherEffect["kind"], amount: numOr(obj.amount, 1) } as VoucherEffect;
  }
  return null;
}

function fillVoucher(voucher: Voucher): void {
  voucher.description = Array.isArray(voucher.description) ? voucher.description.map((line) => String(line)) : [];
  if (typeof voucher.description_auto !== "boolean") voucher.description_auto = true;
  voucher.has_art = Boolean(voucher.has_art);
  voucher.cost = numOr(voucher.cost, 10);
  voucher.requires = copyRef(voucher.requires);
  fillPlaceholder(voucher, "3A2A14", "F2D48A", "V");
  voucher.effects = Array.isArray(voucher.effects) ? voucher.effects.flatMap((effect) => {
    const next = fillEffect(effect);
    return next ? [next] : [];
  }) : [];
}

function fillRarity(value: unknown): 1 | 2 | 3 | 4 | string | undefined {
  if (value === 1 || value === 2 || value === 3 || value === 4) return value;
  if (typeof value === "string" && value.trim()) return value;
  return undefined;
}

function fillReward(value: unknown): TagReward {
  const obj = asObject(value);
  const kind = obj?.kind;
  if (kind === "dollars") return { kind, amount: numOr(obj?.amount, 15) };
  if (kind === "booster") return { kind, pack: copyRef(obj?.pack) ?? { source: "vanilla", key: "p_arcana_normal_1" } };
  if (kind === "free_reroll") return { kind, count: numOr(obj?.count, 1) };
  if (kind === "create") {
    const reward: TagReward = { kind, item: copyRef(obj?.item), set: typeof obj?.set === "string" && obj.set ? obj.set : "Joker" };
    const rarity = fillRarity(obj?.rarity);
    if (rarity !== undefined) reward.rarity = rarity;
    return reward;
  }
  return { kind: "dollars", amount: 15 };
}

function fillTag(tag: Tag): void {
  tag.description = Array.isArray(tag.description) ? tag.description.map((line) => String(line)) : [];
  if (typeof tag.description_auto !== "boolean") tag.description_auto = true;
  tag.has_art = Boolean(tag.has_art);
  tag.min_ante = numOr(tag.min_ante, 1);
  tag.reward = fillReward(tag.reward);
  fillPlaceholder(tag, "1F4A38", "D6F5E3", "T");
}

const EDITIONS = new Set<ChallengeEdition>(["foil", "holo", "polychrome", "negative"]);

function fillChallenge(challenge: Challenge): void {
  challenge.deck = copyRef(challenge.deck) ?? redDeck();
  challenge.rules = Array.isArray(challenge.rules)
    ? challenge.rules.flatMap((rule) => {
        const obj = asObject(rule);
        return obj && typeof obj.id === "string" ? [{ id: obj.id }] : [];
      })
    : [];
  const mods = asObject(challenge.modifiers);
  challenge.modifiers = {
    dollars: intOrNull(mods?.dollars),
    hands: intOrNull(mods?.hands),
    discards: intOrNull(mods?.discards),
    hand_size: intOrNull(mods?.hand_size),
    joker_slots: intOrNull(mods?.joker_slots),
    consumable_slots: intOrNull(mods?.consumable_slots),
    reroll_cost: intOrNull(mods?.reroll_cost),
  };
  challenge.jokers = Array.isArray(challenge.jokers)
    ? challenge.jokers.flatMap((entry) => {
        const obj = asObject(entry);
        const item = copyRef(obj?.item);
        if (!item) return [];
        const edition = typeof obj?.edition === "string" && EDITIONS.has(obj.edition as ChallengeEdition) ? (obj.edition as ChallengeEdition) : null;
        const next: ChallengeJoker = { item, eternal: Boolean(obj?.eternal), edition };
        return [next];
      })
    : [];
  challenge.consumables = copyRefs(challenge.consumables);
  challenge.vouchers = copyRefs(challenge.vouchers);
  const banned = asObject(challenge.banned);
  challenge.banned = {
    jokers: copyRefs(banned?.jokers),
    consumables: copyRefs(banned?.consumables),
    vouchers: copyRefs(banned?.vouchers),
    tags: copyRefs(banned?.tags),
    blinds: copyRefs(banned?.blinds),
  };
  challenge.suits = poolList(challenge.suits, keepPoolSuit);
  challenge.ranks = poolList(challenge.ranks, keepPoolRank);
}

/** Fills every new array and field so a v1/v2 project still opens. Does not throw. */
export function fillRunSetup(mod: CreatorMod): void {
  if (!mod || typeof mod !== "object") return;
  if (!Array.isArray(mod.decks)) mod.decks = [];
  if (!Array.isArray(mod.vouchers)) mod.vouchers = [];
  if (!Array.isArray(mod.challenges)) mod.challenges = [];
  if (!Array.isArray(mod.tags)) mod.tags = [];
  for (const deck of mod.decks) {
    if (deck && typeof deck === "object") fillDeck(deck);
  }
  for (const voucher of mod.vouchers) {
    if (voucher && typeof voucher === "object") fillVoucher(voucher);
  }
  for (const tag of mod.tags) {
    if (tag && typeof tag === "object") fillTag(tag);
  }
  for (const challenge of mod.challenges) {
    if (challenge && typeof challenge === "object") fillChallenge(challenge);
  }
}

function whole(field: string, value: number, min: number, max: number, label: string): void {
  if (!Number.isInteger(value) || value < min || value > max) {
    fail(field, `${label} must be a whole number from ${min} to ${max}`);
  }
}

function checkKey(field: string, key: string, taken: Set<string>): string {
  const next = key.trim().toLowerCase();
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

function modNames(mod: CreatorMod, kind: ItemKind): Map<string, string> {
  const rows =
    kind === "joker"
      ? (mod.jokers ?? [])
      : kind === "consumable"
        ? (mod.consumables ?? [])
        : kind === "voucher"
          ? (mod.vouchers ?? [])
          : kind === "deck"
            ? (mod.decks ?? [])
            : kind === "tag"
              ? (mod.tags ?? [])
              : kind === "blind"
                ? (mod.blinds ?? [])
                : kind === "booster"
                  ? (mod.boosters ?? [])
                  : kind === "enhancement"
                    ? (mod.enhancements ?? [])
                    : kind === "seal"
                      ? (mod.seals ?? [])
                      : kind === "edition"
                        ? (mod.editions ?? [])
                        : [];
  return new Map(rows.map((item) => [item.key, item.name]));
}

export function runtimeKey(prefix: string, kind: ItemKind, ref: ItemRef): string {
  if (ref.source === "vanilla") return ref.key;
  const cls = CLASS_PREFIX[kind];
  if (!cls) return `${prefix}_${ref.key}`;
  return `${cls}_${prefix}_${ref.key}`;
}

export function itemLabel(
  mod: Partial<Pick<CreatorMod, "jokers" | "consumables" | "vouchers" | "decks" | "tags" | "blinds" | "boosters" | "enhancements" | "seals" | "editions">>,
  kind: ItemKind,
  ref: ItemRef,
): string {
  if (ref.source === "vanilla") return vanillaName(kind, ref.key) ?? ref.key;
  return modNames(mod as CreatorMod, kind).get(ref.key) ?? ref.key;
}

export function checkItemRef(field: string, ref: ItemRef, kind: ItemKind, mod: CreatorMod): void {
  checkRef(field, ref, kind, mod);
}

function checkRef(field: string, ref: ItemRef, kind: ItemKind, mod: CreatorMod): void {
  if (!ref || (ref.source !== "vanilla" && ref.source !== "mod")) fail(field, "pick an item");
  ref.key = String(ref.key ?? "").trim();
  if (ref.source === "vanilla") {
    if (!isVanillaKey(kind, ref.key)) fail(field, "unknown vanilla key");
    return;
  }
  ref.key = ref.key.toLowerCase();
  if (!modNames(mod, kind).has(ref.key)) fail(field, "that item isn't in this mod");
}

function checkRefList(field: string, refs: ItemRef[], kind: ItemKind, mod: CreatorMod): void {
  refs.forEach((ref, index) => checkRef(`${field}[${index}]`, ref, kind, mod));
}

function checkSuitRank(field: string, suits: string[] | null, ranks: (number | string)[] | null, mod: CreatorMod): void {
  if (suits) {
    if (suits.length === 0) fail(field, "pick at least one suit, or leave every suit on");
    const seen = new Set<string>();
    for (const suit of suits) {
      const modSuit = !isSuit(suit) && (mod.suits ?? []).some((item) => item.key === suit);
      if (!isSuit(suit) && !modSuit) fail(field, "unknown suit");
      if (seen.has(suit)) fail(field, "suit is listed twice");
      seen.add(suit);
    }
  }
  if (ranks) {
    if (ranks.length === 0) fail(field, "pick at least one rank, or leave every rank on");
    const seen = new Set<string>();
    for (const rank of ranks) {
      if (typeof rank === "number") {
        if (!Number.isInteger(rank) || rank < 2 || rank > 14) fail(field, "ranks must be whole numbers from 2 to 14, or a rank in this mod");
      } else if (!(mod.ranks ?? []).some((item) => item.key === rank)) {
        fail(field, "unknown rank");
      }
      const token = String(rank);
      if (seen.has(token)) fail(field, "rank is listed twice");
      seen.add(token);
    }
  }
}

function checkDeck(deck: Deck, index: number, keys: Set<string>, normHex: (field: string, value: unknown) => string, mod: CreatorMod): void {
  const base = `decks[${index}]`;
  if (!deck || typeof deck !== "object") fail(base, "expected a deck");
  deck.name = checkName(`${base}.name`, deck.name);
  deck.key = checkKey(`${base}.key`, deck.key, keys);
  checkPlaceholder(base, deck, normHex);
  const start = deck.start;
  const startField = `${base}.start`;
  whole(`${startField}.dollars`, start.dollars, -10, 100, "starting dollars");
  whole(`${startField}.hands`, start.hands, -3, 5, "hands");
  whole(`${startField}.discards`, start.discards, -3, 5, "discards");
  whole(`${startField}.hand_size`, start.hand_size, -3, 5, "hand size");
  whole(`${startField}.joker_slots`, start.joker_slots, -2, 5, "joker slots");
  whole(`${startField}.consumable_slots`, start.consumable_slots, -2, 5, "consumable slots");
  checkSuitRank(startField, start.suits, start.ranks, mod);
  if (!Array.isArray(deck.description)) fail(`${base}.description`, "description must be a list of lines");
  deck.description = deck.description.map((line) => String(line));
  deck.description_auto = Boolean(deck.description_auto);
  deck.has_art = Boolean(deck.has_art);
}

function checkVoucherEffect(effect: VoucherEffect, field: string): void {
  if (effect.kind === "shop_discount") {
    whole(field, effect.percent, 1, 90, "discount");
    return;
  }
  if (effect.kind === "dollars") {
    whole(field, effect.amount, -100, 200, "dollars");
    return;
  }
  if (effect.kind === "interest_cap") {
    whole(field, effect.amount, 0, 50, "interest cap");
    return;
  }
  if (effect.kind === "reroll_discount") {
    whole(field, effect.amount, 1, 5, "reroll discount");
    return;
  }
  if (!SLOT_KINDS.has(effect.kind)) fail(field, "unknown voucher effect");
  whole(field, effect.amount, -2, 5, "amount");
}

function checkVoucher(voucher: Voucher, index: number, keys: Set<string>, normHex: (field: string, value: unknown) => string): void {
  const base = `vouchers[${index}]`;
  if (!voucher || typeof voucher !== "object") fail(base, "expected a voucher");
  voucher.name = checkName(`${base}.name`, voucher.name);
  voucher.key = checkKey(`${base}.key`, voucher.key, keys);
  whole(`${base}.cost`, voucher.cost, 1, 50, "cost");
  checkPlaceholder(base, voucher, normHex);
  if (!Array.isArray(voucher.effects) || voucher.effects.length === 0) fail(`${base}.effects`, "add at least one effect");
  voucher.effects.forEach((effect, effectIndex) => checkVoucherEffect(effect, `${base}.effects[${effectIndex}]`));
  if (!Array.isArray(voucher.description)) fail(`${base}.description`, "description must be a list of lines");
  voucher.description = voucher.description.map((line) => String(line));
  voucher.description_auto = Boolean(voucher.description_auto);
  voucher.has_art = Boolean(voucher.has_art);
}

function checkTagReward(reward: TagReward, field: string, mod: CreatorMod): void {
  if (reward.kind === "dollars") {
    whole(field, reward.amount, 1, 50, "dollars");
    return;
  }
  if (reward.kind === "free_reroll") {
    whole(field, reward.count, 1, 5, "rerolls");
    return;
  }
  if (reward.kind === "booster") {
    checkRef(`${field}.pack`, reward.pack, "booster", mod);
    return;
  }
  if (reward.kind !== "create") fail(field, "unknown tag reward");
  const set = String(reward.set ?? "").trim();
  const typeKeys = new Set((mod.consumable_types ?? []).map((type) => type.key));
  if (set === "Joker" || set === "Tarot" || set === "Planet" || set === "Spectral") reward.set = set;
  else if (typeKeys.has(set.toLowerCase())) reward.set = set.toLowerCase();
  else fail(`${field}.set`, "unknown set");
  if (reward.item) checkRef(`${field}.item`, reward.item, reward.set === "Joker" ? "joker" : "consumable", mod);
  if (reward.rarity === undefined) return;
  if (typeof reward.rarity === "number") {
    if (reward.rarity !== 1 && reward.rarity !== 2 && reward.rarity !== 3 && reward.rarity !== 4) {
      fail(`${field}.rarity`, "rarity must be 1, 2, 3, 4, or a rarity in this mod");
    }
    return;
  }
  const rarity = String(reward.rarity).trim().toLowerCase();
  if (!(mod.rarities ?? []).some((item) => item.key === rarity)) fail(`${field}.rarity`, "unknown rarity");
  reward.rarity = rarity;
}

function checkTag(tag: Tag, index: number, keys: Set<string>, normHex: (field: string, value: unknown) => string, mod: CreatorMod): void {
  const base = `tags[${index}]`;
  if (!tag || typeof tag !== "object") fail(base, "expected a tag");
  tag.name = checkName(`${base}.name`, tag.name);
  tag.key = checkKey(`${base}.key`, tag.key, keys);
  whole(`${base}.min_ante`, tag.min_ante, 1, 8, "minimum ante");
  checkPlaceholder(base, tag, normHex);
  checkTagReward(tag.reward, `${base}.reward`, mod);
  if (!Array.isArray(tag.description)) fail(`${base}.description`, "description must be a list of lines");
  tag.description = tag.description.map((line) => String(line));
  tag.description_auto = Boolean(tag.description_auto);
  tag.has_art = Boolean(tag.has_art);
}

function checkModifier(field: string, value: number | null, min: number, max: number, label: string): void {
  if (value === null) return;
  whole(field, value, min, max, label);
}

function checkChallenge(challenge: Challenge, index: number, keys: Set<string>, mod: CreatorMod): void {
  const base = `challenges[${index}]`;
  if (!challenge || typeof challenge !== "object") fail(base, "expected a challenge");
  challenge.name = checkName(`${base}.name`, challenge.name);
  challenge.key = checkKey(`${base}.key`, challenge.key, keys);
  const seen = new Set<string>();
  challenge.rules.forEach((rule, ruleIndex) => {
    if (!RULE_IDS.has(rule.id)) fail(`${base}.rules[${ruleIndex}]`, "that rule isn't one the game supports on its own");
    if (seen.has(rule.id)) fail(`${base}.rules[${ruleIndex}]`, "rule is listed twice");
    seen.add(rule.id);
  });
  const mods = challenge.modifiers;
  checkModifier(`${base}.modifiers.dollars`, mods.dollars, 0, 400, "starting dollars");
  checkModifier(`${base}.modifiers.hands`, mods.hands, 0, 12, "starting hands");
  checkModifier(`${base}.modifiers.discards`, mods.discards, 0, 12, "starting discards");
  checkModifier(`${base}.modifiers.hand_size`, mods.hand_size, 1, 20, "starting hand size");
  checkModifier(`${base}.modifiers.joker_slots`, mods.joker_slots, 0, 20, "starting joker slots");
  checkModifier(`${base}.modifiers.consumable_slots`, mods.consumable_slots, 0, 10, "starting consumable slots");
  checkModifier(`${base}.modifiers.reroll_cost`, mods.reroll_cost, 0, 20, "reroll cost");
  checkSuitRank(base, challenge.suits, challenge.ranks, mod);
}

export function checkRunSetup(mod: CreatorMod, normHex: (field: string, value: unknown) => string): void {
  const keys = new Set<string>();
  for (const joker of mod.jokers ?? []) if (joker?.key) keys.add(joker.key);
  for (const card of mod.consumables ?? []) if (card?.key) keys.add(card.key);
  mod.decks.forEach((deck, index) => checkDeck(deck, index, keys, normHex, mod));
  mod.vouchers.forEach((voucher, index) => checkVoucher(voucher, index, keys, normHex));
  mod.tags.forEach((tag, index) => checkTag(tag, index, keys, normHex, mod));
  const challengeKeys = new Set<string>();
  mod.challenges.forEach((challenge, index) => checkChallenge(challenge, index, challengeKeys, mod));

  mod.decks.forEach((deck, index) => {
    const base = `decks[${index}].start`;
    checkRefList(`${base}.jokers`, deck.start.jokers, "joker", mod);
    checkRefList(`${base}.consumables`, deck.start.consumables, "consumable", mod);
    checkRefList(`${base}.vouchers`, deck.start.vouchers, "voucher", mod);
    if (deck.start.enhancement) checkRef(`${base}.enhancement`, deck.start.enhancement, "enhancement", mod);
    if (deck.description_auto) deck.description = describeDeck(deck, mod);
  });
  mod.vouchers.forEach((voucher, index) => {
    if (voucher.requires) {
      checkRef(`vouchers[${index}].requires`, voucher.requires, "voucher", mod);
      if (voucher.requires.source === "mod" && voucher.requires.key === voucher.key) {
        fail(`vouchers[${index}].requires`, "a voucher can't require itself");
      }
    }
    if (voucher.description_auto) voucher.description = describeVoucher(voucher, mod);
  });
  mod.tags.forEach((tag, index) => {
    if (tag.description_auto) tag.description = describeTag(tag, mod);
  });
  mod.challenges.forEach((challenge, index) => {
    const base = `challenges[${index}]`;
    checkRef(`${base}.deck`, challenge.deck, "deck", mod);
    challenge.jokers.forEach((entry, jokerIndex) => {
      checkRef(`${base}.jokers[${jokerIndex}].item`, entry.item, "joker", mod);
      if (entry.edition !== null && !EDITIONS.has(entry.edition)) fail(`${base}.jokers[${jokerIndex}].edition`, "unknown edition");
    });
    checkRefList(`${base}.consumables`, challenge.consumables, "consumable", mod);
    checkRefList(`${base}.vouchers`, challenge.vouchers, "voucher", mod);
    checkRefList(`${base}.banned.jokers`, challenge.banned.jokers, "joker", mod);
    checkRefList(`${base}.banned.consumables`, challenge.banned.consumables, "consumable", mod);
    checkRefList(`${base}.banned.vouchers`, challenge.banned.vouchers, "voucher", mod);
    checkRefList(`${base}.banned.tags`, challenge.banned.tags, "tag", mod);
    checkRefList(`${base}.banned.blinds`, challenge.banned.blinds, "blind", mod);
  });
}

function signedCount(n: number, noun: string): string {
  const body = n === 1 || n === -1 ? noun : `${noun}s`;
  const value = n > 0 ? `+${n}` : String(n);
  return `${attention(value)} ${body}`;
}

function namedList(mod: CreatorMod, kind: ItemKind, refs: ItemRef[]): string {
  return joinAnd(refs.map((ref) => attention(itemLabel(mod, kind, ref))));
}

const EMPTY_MOD = { jokers: [], consumables: [], vouchers: [], decks: [], tags: [] } as unknown as CreatorMod;

function hostMod(mod?: CreatorMod): CreatorMod {
  return mod ?? EMPTY_MOD;
}

function suitLabel(mod: CreatorMod, suit: string): string {
  if (isSuit(suit)) return suit;
  return mod.suits?.find((item) => item.key === suit)?.name || suit;
}

function rankLabel(mod: CreatorMod, rank: number | string): string {
  if (typeof rank === "number") return RANK_NAME[rank] ?? String(rank);
  return mod.ranks?.find((item) => item.key === rank)?.name || rank;
}

function orderedPool(ranks: readonly (number | string)[]): (number | string)[] {
  const numbers = ranks.filter((rank): rank is number => typeof rank === "number").sort((a, b) => a - b);
  const keys = ranks.filter((rank): rank is string => typeof rank === "string").slice().sort();
  return [...numbers, ...keys];
}

function suitPoolKey(mod: CreatorMod, suit: string): string {
  if (isSuit(suit)) return suit;
  return `${mod.prefix}_${suit}`;
}

function rankPoolKey(mod: CreatorMod, rank: number | string): string {
  if (typeof rank === "number") return rankObjectKey(rank);
  return `${mod.prefix}_${rank}`;
}

function suitYesKey(mod: CreatorMod, suit: string): string {
  if (isSuit(suit)) return suitCardKey(suit);
  return `${mod.prefix}_${suit}`;
}

function rankYesKey(mod: CreatorMod, rank: number | string): string {
  if (typeof rank === "number") return rankCardKey(rank);
  return `${mod.prefix}_${rank}`;
}

export function describeDeck(deck: Deck, mod?: CreatorMod): string[] {
  const start = deck.start ?? emptyStart();
  const host = hostMod(mod);
  const lines: string[] = [];
  if (start.dollars) lines.push(start.dollars > 0 ? `Start with ${money(`$${start.dollars}`)} extra` : `Start with ${money(`-$${Math.abs(start.dollars)}`)}`);
  if (start.hands) lines.push(`${signedCount(start.hands, "hand")} each round`);
  if (start.discards) lines.push(`${signedCount(start.discards, "discard")} each round`);
  if (start.hand_size) lines.push(`${signedCount(start.hand_size, "card")} of hand size`);
  if (start.joker_slots) lines.push(`${signedCount(start.joker_slots, "Joker slot")}`);
  if (start.consumable_slots) lines.push(`${signedCount(start.consumable_slots, "consumable slot")}`);
  if (start.suits?.length) lines.push(`Start with ${attention(joinAnd(start.suits.map((suit) => suitLabel(host, suit))))} only`);
  if (start.ranks?.length) {
    const names = orderedPool(start.ranks).map((rank) => rankLabel(host, rank));
    lines.push(`Ranks: ${attention(joinAnd(names))}`);
  }
  if (start.enhancement) {
    const name = itemLabel(host, "enhancement", start.enhancement);
    lines.push(`All starting cards are ${attention(start.enhancement.source === "vanilla" ? `${name} Cards` : name)}`);
  }
  if (start.jokers.length) lines.push(`Start with ${namedList(host, "joker", start.jokers)}`);
  if (start.consumables.length) lines.push(`Start with ${namedList(host, "consumable", start.consumables)}`);
  if (start.vouchers.length) lines.push(`Start with ${namedList(host, "voucher", start.vouchers)}`);
  return lines;
}

export function describeVoucher(voucher: Voucher, mod?: CreatorMod): string[] {
  const lines = (voucher.effects ?? []).map((effect) => {
    if (effect.kind === "shop_discount") return `${attention(`${effect.percent}%`)} off in the shop`;
    if (effect.kind === "dollars") {
      return effect.amount >= 0 ? `Gain ${money(`$${effect.amount}`)} when redeemed` : `Lose ${money(`$${Math.abs(effect.amount)}`)} when redeemed`;
    }
    if (effect.kind === "interest_cap") return `${money(`+$${effect.amount}`)} interest cap`;
    if (effect.kind === "reroll_discount") return `Rerolls cost ${money(`$${effect.amount}`)} less`;
    if (effect.kind === "hands") return `${signedCount(effect.amount, "hand")} each round`;
    if (effect.kind === "discards") return `${signedCount(effect.amount, "discard")} each round`;
    if (effect.kind === "hand_size") return `${signedCount(effect.amount, "hand size")}`;
    if (effect.kind === "joker_slots") return `${signedCount(effect.amount, "Joker slot")}`;
    if (effect.kind === "consumable_slots") return `${signedCount(effect.amount, "consumable slot")}`;
    return `${signedCount(effect.amount, "shop slot")}`;
  });
  if (voucher.requires) lines.push(`Requires ${attention(itemLabel(hostMod(mod), "voucher", voucher.requires))}`);
  return lines;
}

export function describeTag(tag: Tag, mod?: CreatorMod): string[] {
  const reward = tag.reward;
  const lines: string[] = [];
  const host = hostMod(mod);
  if (!reward) return lines;
  if (reward.kind === "dollars") lines.push(`Gain ${money(`$${reward.amount}`)}`);
  else if (reward.kind === "booster") lines.push(`Immediately open a free ${attention(itemLabel(host, "booster", reward.pack))}`);
  else if (reward.kind === "free_reroll") lines.push(reward.count === 1 ? "The next reroll is free" : `The next ${attention(String(reward.count))} rerolls are free`);
  else if (reward.item) lines.push(`Create ${attention(itemLabel(host, reward.set === "Joker" ? "joker" : "consumable", reward.item))}`);
  else {
    const rarity = reward.rarity === 1 ? "Common " : reward.rarity === 2 ? "Uncommon " : reward.rarity === 3 ? "Rare " : reward.rarity === 4 ? "Legendary " : "";
    lines.push(`Create a random ${rarity}${attention(reward.set)} card`);
  }
  if ((tag.min_ante ?? 1) > 1) lines.push(`Shows up from Ante ${attention(String(tag.min_ante))}`);
  return lines;
}

export function finishDeck(deck: Deck, mod?: CreatorMod): Deck {
  if (deck.description_auto) deck.description = describeDeck(deck, mod);
  return deck;
}

export function finishVoucher(voucher: Voucher, mod?: CreatorMod): Voucher {
  if (voucher.description_auto) voucher.description = describeVoucher(voucher, mod);
  return voucher;
}

export function finishTag(tag: Tag, mod?: CreatorMod): Tag {
  if (tag.description_auto) tag.description = describeTag(tag, mod);
  return tag;
}

export function artKind(mod: CreatorMod, key: string): ArtKind | null {
  if (mod.jokers?.some((item) => item.key === key)) return "joker";
  if (mod.consumables?.some((item) => item.key === key)) return "consumable";
  if (mod.decks?.some((item) => item.key === key)) return "deck";
  if (mod.vouchers?.some((item) => item.key === key)) return "voucher";
  if (mod.tags?.some((item) => item.key === key)) return "tag";
  if (mod.blinds?.some((item) => item.key === key)) return "blind";
  if (mod.boosters?.some((item) => item.key === key)) return "booster";
  if (mod.enhancements?.some((item) => item.key === key)) return "enhancement";
  if (mod.seals?.some((item) => item.key === key)) return "seal";
  if (mod.suits?.some((item) => item.key === key)) return "suit";
  if (mod.textures?.some((item) => item.key === key)) return "texture";
  return null;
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
  return String(Math.round(n * 1000) / 1000);
}

function pad(level: number, line: string): string {
  return `${"    ".repeat(level)}${line}`;
}

function locText(name: string, lines: string[]): string[] {
  const text = (lines.length ? lines : [" "]).map((line) => pad(3, `${luaString(line)},`));
  return [pad(1, "loc_txt = {"), pad(2, `name = ${luaString(name)},`), pad(2, "text = {"), ...text, pad(2, "},"), pad(1, "},")];
}

function atlasBlock(classPrefix: string, key: string, px: number, py: number): string[] {
  const atlas = `${classPrefix}_${key}`;
  return ["SMODS.Atlas {", pad(1, `key = ${luaString(atlas)},`), pad(1, `path = ${luaString(`${atlas}.png`)},`), pad(1, `px = ${px},`), pad(1, `py = ${py},`), "}"];
}

function keyList(prefix: string, kind: ItemKind, refs: ItemRef[]): string {
  return `{ ${refs.map((ref) => luaString(runtimeKey(prefix, kind, ref))).join(", ")} }`;
}

function luaDeck(mod: CreatorMod, deck: Deck): string[] {
  const start = deck.start;
  const config: string[] = [];
  if (start.dollars) config.push(`dollars = ${luaNumber(start.dollars)}`);
  if (start.hands) config.push(`hands = ${luaNumber(start.hands)}`);
  if (start.discards) config.push(`discards = ${luaNumber(start.discards)}`);
  if (start.hand_size) config.push(`hand_size = ${luaNumber(start.hand_size)}`);
  if (start.joker_slots) config.push(`joker_slot = ${luaNumber(start.joker_slots)}`);
  if (start.consumable_slots) config.push(`consumable_slot = ${luaNumber(start.consumable_slots)}`);
  if (start.jokers.length) config.push(`jokers = ${keyList(mod.prefix, "joker", start.jokers)}`);
  if (start.consumables.length) config.push(`consumables = ${keyList(mod.prefix, "consumable", start.consumables)}`);
  const lines = [
    ...atlasBlock("b", deck.key, 71, 95),
    "",
    "SMODS.Back {",
    pad(1, `key = ${luaString(deck.key)},`),
    ...locText(deck.name, deck.description ?? []),
    pad(1, `atlas = ${luaString(`b_${deck.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, "unlocked = true,"),
    pad(1, "discovered = true,"),
    pad(1, `config = { ${config.join(", ")} },`),
  ];
  if (start.suits?.length || start.ranks?.length) {
    const parts: string[] = [];
    if (start.suits?.length) parts.push(`suits = { ${start.suits.map((suit) => luaString(suitPoolKey(mod, suit))).join(", ")} }`);
    if (start.ranks?.length) parts.push(`ranks = { ${orderedPool(start.ranks).map((rank) => luaString(rankPoolKey(mod, rank))).join(", ")} }`);
    lines.push(pad(1, `initial_deck = { ${parts.join(", ")} },`));
  }
  const needsApply = Boolean(start.enhancement) || start.vouchers.length > 0;
  if (needsApply) {
    lines.push(pad(1, "apply = function(self, back)"));
    if (start.enhancement) {
      const center = luaString(runtimeKey(mod.prefix, "enhancement", start.enhancement));
      lines.push(pad(2, "G.E_MANAGER:add_event(Event({"));
      lines.push(pad(3, "func = function()"));
      lines.push(pad(4, "for _, c in ipairs(G.playing_cards or {}) do"));
      lines.push(pad(5, `c:set_ability(G.P_CENTERS[${center}])`));
      lines.push(pad(4, "end"));
      lines.push(pad(4, "return true"));
      lines.push(pad(3, "end"));
      lines.push(pad(2, "}))"));
    }
    if (start.vouchers.length) {
      const keys = start.vouchers.map((ref) => luaString(runtimeKey(mod.prefix, "voucher", ref))).join(", ");
      lines.push(pad(2, `for _, key in ipairs({ ${keys} }) do`));
      lines.push(pad(3, "G.GAME.used_vouchers[key] = true"));
      lines.push(pad(3, "G.GAME.starting_voucher_count = (G.GAME.starting_voucher_count or 0) + 1"));
      lines.push(pad(3, "local center = G.P_CENTERS[key]"));
      lines.push(pad(3, "if center then Card.apply_to_run(nil, center) end"));
      lines.push(pad(2, "end"));
    }
    lines.push(pad(1, "end,"));
  }
  lines.push("}");
  return lines;
}

function luaVoucher(mod: CreatorMod, voucher: Voucher): string[] {
  const lines = [
    ...atlasBlock("v", voucher.key, 71, 95),
    "",
    "SMODS.Voucher {",
    pad(1, `key = ${luaString(voucher.key)},`),
    ...locText(voucher.name, voucher.description ?? []),
    pad(1, `cost = ${luaNumber(voucher.cost)},`),
    pad(1, `atlas = ${luaString(`v_${voucher.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, "unlocked = true,"),
    pad(1, "discovered = true,"),
  ];
  if (voucher.requires) lines.push(pad(1, `requires = { ${luaString(runtimeKey(mod.prefix, "voucher", voucher.requires))} },`));
  lines.push(pad(1, "redeem = function(self, card)"));
  for (const effect of voucher.effects ?? []) {
    if (effect.kind === "hand_size") {
      lines.push(pad(2, `if G.hand then G.hand:change_size(${luaNumber(effect.amount)}) end`));
    } else if (effect.kind === "joker_slots") {
      lines.push(pad(2, `if G.jokers then G.jokers:change_size(${luaNumber(effect.amount)}) end`));
    } else if (effect.kind === "consumable_slots") {
      lines.push(pad(2, `if G.consumeables then G.consumeables:change_size(${luaNumber(effect.amount)}) end`));
    } else if (effect.kind === "shop_slots") {
      lines.push(pad(2, `if G.GAME.shop then G.GAME.shop.joker_max = (G.GAME.shop.joker_max or 0) + ${luaNumber(effect.amount)} end`));
    } else if (effect.kind === "hands") {
      lines.push(pad(2, `G.GAME.round_resets.hands = G.GAME.round_resets.hands + ${luaNumber(effect.amount)}`));
      lines.push(pad(2, `G.GAME.current_round.hands_left = G.GAME.current_round.hands_left + ${luaNumber(effect.amount)}`));
    } else if (effect.kind === "discards") {
      lines.push(pad(2, `G.GAME.round_resets.discards = G.GAME.round_resets.discards + ${luaNumber(effect.amount)}`));
      lines.push(pad(2, `G.GAME.current_round.discards_left = G.GAME.current_round.discards_left + ${luaNumber(effect.amount)}`));
    } else if (effect.kind === "dollars") {
      lines.push(pad(2, `ease_dollars(${luaNumber(effect.amount)})`));
    } else if (effect.kind === "interest_cap") {
      lines.push(pad(2, `G.GAME.interest_cap = (G.GAME.interest_cap or 0) + ${luaNumber(effect.amount)}`));
    } else if (effect.kind === "reroll_discount") {
      lines.push(pad(2, `G.GAME.round_resets.reroll_cost = math.max(0, (G.GAME.round_resets.reroll_cost or 0) - ${luaNumber(effect.amount)})`));
      lines.push(pad(2, "calculate_reroll_cost(true)"));
    } else if (effect.kind === "shop_discount") {
      lines.push(pad(2, `G.GAME.discount_percent = (G.GAME.discount_percent or 0) + ${luaNumber(effect.percent)}`));
    }
  }
  lines.push(pad(1, "end,"));
  lines.push("}");
  return lines;
}

function rarityLua(mod: CreatorMod, rarity: number | string): string {
  if (typeof rarity === "number") return luaNumber(rarity);
  return luaString(`${mod.prefix}_${rarity}`);
}

function luaTag(mod: CreatorMod, tag: Tag): string[] {
  const lines = [
    ...atlasBlock("tag", tag.key, 34, 34),
    "",
    "SMODS.Tag {",
    pad(1, `key = ${luaString(tag.key)},`),
    ...locText(tag.name, tag.description ?? []),
    pad(1, `atlas = ${luaString(`tag_${tag.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, `min_ante = ${luaNumber(tag.min_ante)},`),
    pad(1, "discovered = true,"),
    pad(1, "config = {},"),
    pad(1, "apply = function(self, tag, context)"),
    pad(2, "if context.type ~= 'immediate' then return end"),
  ];
  const reward = tag.reward;
  if (reward?.kind === "dollars") {
    lines.push(pad(2, `tag:yep(${luaString(`+$${reward.amount}`)}, G.C.MONEY, function()`));
    lines.push(pad(3, `ease_dollars(${luaNumber(reward.amount)})`));
    lines.push(pad(3, "return true"));
    lines.push(pad(2, "end)"));
  } else if (reward?.kind === "booster") {
    const pack = luaString(runtimeKey(mod.prefix, "booster", reward.pack));
    lines.push(pad(2, "tag:yep('+', G.C.PURPLE, function()"));
    lines.push(pad(3, `local card = SMODS.create_card({ key = ${pack} })`));
    lines.push(pad(3, "if card then"));
    lines.push(pad(4, "card.cost = 0"));
    lines.push(pad(4, "card.from_tag = true"));
    lines.push(pad(4, "card:open()"));
    lines.push(pad(3, "end"));
    lines.push(pad(3, "return true"));
    lines.push(pad(2, "end)"));
  } else if (reward?.kind === "free_reroll") {
    lines.push(pad(2, "tag:yep('+', G.C.GREEN, function()"));
    lines.push(pad(3, `SMODS.change_free_rerolls(${luaNumber(reward.count)})`));
    lines.push(pad(3, "return true"));
    lines.push(pad(2, "end)"));
  } else if (reward?.kind === "create") {
    const set = luaString(reward.set);
    lines.push(pad(2, "tag:yep('+', G.C.FILTER, function()"));
    if (reward.item) {
      const key = luaString(runtimeKey(mod.prefix, reward.set === "Joker" ? "joker" : "consumable", reward.item));
      lines.push(pad(3, `SMODS.add_card({ key = ${key}, set = ${set} })`));
    } else if (reward.rarity !== undefined) {
      lines.push(pad(3, `SMODS.add_card({ set = ${set}, rarity = ${rarityLua(mod, reward.rarity)} })`));
    } else {
      lines.push(pad(3, `SMODS.add_card({ set = ${set} })`));
    }
    lines.push(pad(3, "return true"));
    lines.push(pad(2, "end)"));
  }
  lines.push(pad(2, "tag.triggered = true"));
  lines.push(pad(2, "return true"));
  lines.push(pad(1, "end,"));
  lines.push("}");
  return lines;
}

function yesTable(entries: string[]): string {
  return `{ ${entries.map((entry) => `[${luaString(entry)}] = true`).join(", ")} }`;
}

function luaChallenge(mod: CreatorMod, challenge: Challenge): string[] {
  const custom = challenge.rules.map((rule) => `{ id = ${luaString(rule.id)} }`).join(", ");
  const modifiers = (Object.keys(challenge.modifiers) as (keyof ChallengeModifiers)[])
    .filter((id) => challenge.modifiers[id] !== null)
    .map((id) => `{ id = ${luaString(id)}, value = ${luaNumber(challenge.modifiers[id] as number)} }`)
    .join(", ");
  const jokers = challenge.jokers
    .map((entry) => {
      const parts = [`id = ${luaString(runtimeKey(mod.prefix, "joker", entry.item))}`];
      if (entry.eternal) parts.push("eternal = true");
      if (entry.edition) parts.push(`edition = ${luaString(entry.edition)}`);
      return `{ ${parts.join(", ")} }`;
    })
    .join(", ");
  const consumables = challenge.consumables.map((ref) => `{ id = ${luaString(runtimeKey(mod.prefix, "consumable", ref))} }`).join(", ");
  const vouchers = challenge.vouchers.map((ref) => `{ id = ${luaString(runtimeKey(mod.prefix, "voucher", ref))} }`).join(", ");
  const bannedCards = [...challenge.banned.jokers.map((ref) => runtimeKey(mod.prefix, "joker", ref)), ...challenge.banned.consumables.map((ref) => runtimeKey(mod.prefix, "consumable", ref)), ...challenge.banned.vouchers.map((ref) => runtimeKey(mod.prefix, "voucher", ref))];
  const bannedTags = challenge.banned.tags.map((ref) => runtimeKey(mod.prefix, "tag", ref));
  const bannedBlinds = challenge.banned.blinds.map((ref) => runtimeKey(mod.prefix, "blind", ref));
  const deckParts = [`type = ${luaString("Challenge Deck")}`];
  if (challenge.suits?.length) deckParts.push(`yes_suits = ${yesTable(challenge.suits.map((suit) => suitYesKey(mod, suit)))}`);
  if (challenge.ranks?.length) deckParts.push(`yes_ranks = ${yesTable(orderedPool(challenge.ranks).map((rank) => rankYesKey(mod, rank)))}`);
  const lines = [
    "SMODS.Challenge {",
    pad(1, `key = ${luaString(challenge.key)},`),
    pad(1, "loc_txt = {"),
    pad(2, `name = ${luaString(challenge.name)},`),
    pad(1, "},"),
    pad(1, "unlocked = function(self) return true end,"),
    pad(1, "rules = {"),
    pad(2, `custom = { ${custom} },`),
    pad(2, `modifiers = { ${modifiers} },`),
    pad(1, "},"),
    pad(1, `jokers = { ${jokers} },`),
    pad(1, `consumeables = { ${consumables} },`),
    pad(1, `vouchers = { ${vouchers} },`),
    pad(1, "restrictions = {"),
    pad(2, `banned_cards = { ${bannedCards.map((id) => `{ id = ${luaString(id)} }`).join(", ")} },`),
    pad(2, `banned_tags = { ${bannedTags.map((id) => `{ id = ${luaString(id)} }`).join(", ")} },`),
    pad(2, `banned_other = { ${bannedBlinds.map((id) => `{ id = ${luaString(id)}, type = 'blind' }`).join(", ")} },`),
    pad(1, "},"),
    pad(1, `deck = { ${deckParts.join(", ")} },`),
    pad(1, "apply = function(self)"),
    pad(2, `local center = G.P_CENTERS[${luaString(runtimeKey(mod.prefix, "deck", challenge.deck))}]`),
    pad(2, "if not center then return end"),
    pad(2, "local cfg = center.config or {}"),
    pad(2, "if cfg.dollars then G.GAME.starting_params.dollars = G.GAME.starting_params.dollars + cfg.dollars end"),
    pad(2, "if cfg.hands then G.GAME.starting_params.hands = G.GAME.starting_params.hands + cfg.hands end"),
    pad(2, "if cfg.discards then G.GAME.starting_params.discards = G.GAME.starting_params.discards + cfg.discards end"),
    pad(2, "if cfg.hand_size then G.GAME.starting_params.hand_size = G.GAME.starting_params.hand_size + cfg.hand_size end"),
    pad(2, "if cfg.joker_slot then G.GAME.starting_params.joker_slots = G.GAME.starting_params.joker_slots + cfg.joker_slot end"),
    pad(2, "if cfg.consumable_slot then G.GAME.starting_params.consumable_slots = G.GAME.starting_params.consumable_slots + cfg.consumable_slot end"),
    pad(2, "if center.apply then center:apply(G.GAME.selected_back) end"),
    pad(1, "end,"),
    "}",
  ];
  return lines;
}

export function runWarnings(mod: CreatorMod): string[] {
  const warnings: string[] = [];
  for (const voucher of mod.vouchers ?? []) {
    if (!voucher?.effects?.length) warnings.push(`${voucher?.name || "A voucher"} has no effects.`);
  }
  return warnings;
}

export function emitRunSetup(mod: CreatorMod): string[] {
  const lines: string[] = [];
  for (const deck of mod.decks ?? []) {
    lines.push(...luaDeck(mod, deck));
    lines.push("");
  }
  for (const voucher of mod.vouchers ?? []) {
    lines.push(...luaVoucher(mod, voucher));
    lines.push("");
  }
  for (const tag of mod.tags ?? []) {
    lines.push(...luaTag(mod, tag));
    lines.push("");
  }
  for (const challenge of mod.challenges ?? []) {
    lines.push(...luaChallenge(mod, challenge));
    lines.push("");
  }
  return lines;
}
