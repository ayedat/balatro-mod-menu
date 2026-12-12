// Helpers for the joker creator. The Rust core owns real builds; this file
// covers ids, the effects table, auto descriptions, safe tag parsing, and the
// in-browser mock's preview of main.lua.
import type {
  Condition,
  CreatorBuild,
  CreatorMod,
  CustomJoker,
  Effect,
  InstalledMod,
  PokerHand,
  Rule,
  Trigger,
} from "./types";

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
}

export const TRIGGERS: TriggerSpec[] = [
  {
    id: "hand_scored",
    when: "a hand is scored",
    conditions: ["hand_type", "hand_size", "no_discards_left", "chance"],
    effects: ["chips", "mult", "xmult", "dollars"],
  },
  {
    id: "card_scored",
    when: "a card is scored",
    conditions: ["card_suit", "card_rank", "card_face", "hand_type", "chance"],
    effects: ["chips", "mult", "xmult", "dollars"],
  },
  {
    id: "card_held",
    when: "a card is held in hand",
    conditions: ["card_suit", "card_rank", "card_face", "chance"],
    effects: ["chips", "mult", "xmult"],
  },
  {
    id: "retrigger_scored",
    when: "scoring cards can retrigger",
    conditions: ["card_suit", "card_rank", "card_face", "hand_type"],
    effects: ["repetitions"],
  },
  {
    id: "card_discarded",
    when: "a card is discarded",
    conditions: ["card_suit", "card_rank", "card_face", "chance"],
    effects: ["dollars"],
  },
  {
    id: "blind_selected",
    when: "a blind is selected",
    conditions: ["chance"],
    effects: ["dollars"],
  },
  {
    id: "end_of_round",
    when: "the round ends",
    conditions: ["no_discards_left"],
    effects: ["dollars"],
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
};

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

export function rarityLabel(rarity: number): string {
  return RARITIES.find((r) => r.id === rarity)?.label ?? "Common";
}

export function jokerCountLabel(n: number): string {
  return `${n} joker${n === 1 ? "" : "s"}`;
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
  return /^[0-9a-fA-F]{6}$/.test(value) ? `#${value}` : `#${fallback}`;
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
    author: "",
    description: "",
    version: "1.0.0",
    prefix: uniquePrefix(trimmed, prefixes),
    badge_colour: "E5484D",
    jokers: [],
    created_at: now,
    updated_at: now,
  };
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

export function defaultEffect(kind: EffectKind): Effect {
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
  }
}

export function emptyRule(trigger: Trigger = "hand_scored"): Rule {
  const spec = triggerSpec(trigger);
  return { trigger, conditions: [], effects: [defaultEffect(spec.effects[0])] };
}

export function coerceRule(rule: Rule, trigger: Trigger): Rule {
  const spec = triggerSpec(trigger);
  const conditions = rule.conditions.filter((c) => spec.conditions.includes(c.kind));
  let effects = rule.effects.filter((e) => spec.effects.includes(e.kind));
  if (effects.length === 0) effects = [defaultEffect(spec.effects[0])];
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
];

export function templateChoices(): { id: string; name: string; blurb: string }[] {
  return TEMPLATE_DEFS.map(({ id, name, blurb }) => ({ id, name, blurb }));
}

function finishJoker(joker: CustomJoker): CustomJoker {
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
  });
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
  }
}

function chanceMarkup(counter: { n: number }): string {
  const slot = counter.n;
  counter.n += 1;
  // #1# is the game's probability. Each chance condition takes the next #N#.
  return `{C:green}#1# in #${slot}#{}`;
}

function describeRule(rule: Rule, counter: { n: number }): string {
  const chances = rule.conditions.filter((c) => c.kind === "chance");
  const chanceText = chances.length
    ? `${joinAnd(chances.map(() => chanceMarkup(counter)))} chance`
    : "";
  const hands = handPhrases(rule.conditions);
  const handTail = hands.length ? ` if ${joinAnd(hands)}` : "";

  if (rule.trigger === "retrigger_scored") {
    const extra = rule.effects.reduce((sum, e) => sum + (e.kind === "repetitions" ? e.amount : 0), 0);
    const noun = wrapCard(cardNoun(rule.conditions));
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

  if (rule.trigger === "card_discarded" || rule.trigger === "blind_selected" || rule.trigger === "end_of_round") {
    const money = joinAnd(rule.effects.filter((e) => e.kind === "dollars").map((e) => effectPhrase(e, "plain")));
    const payout = money || "nothing";
    if (rule.trigger === "card_discarded") {
      const noun = wrapCard(cardNoun(rule.conditions));
      const core = `earn ${payout} for each discarded ${noun}`;
      return chanceText ? `${chanceText} to ${core}` : `Earn ${payout} for each discarded ${noun}`;
    }
    if (rule.trigger === "blind_selected") {
      return chanceText
        ? `${chanceText} to earn ${payout} when a blind is selected`
        : `Earn ${payout} when a blind is selected`;
    }
    const core = `Earn ${payout} at end of round${handTail}`;
    return chanceText ? `${chanceText} to earn ${payout} at end of round${handTail}` : core;
  }

  const gains = joinAnd(rule.effects.map((e) => effectPhrase(e, "signed"))) || "nothing";
  if (rule.trigger === "card_scored" || rule.trigger === "card_held") {
    const noun = wrapCard(cardNoun(rule.conditions));
    const where = rule.trigger === "card_scored" ? "scored" : "held in hand";
    const held = rule.trigger === "card_held" ? ` for each ${noun} held in hand` : ` for each scored ${noun}`;
    if (chanceText) return `${chanceText} for ${gains}${held}${handTail}`.replace("  ", " ");
    if (rule.trigger === "card_held") return `${gains} for each ${noun} ${where}${handTail}`;
    return `${gains}${held}${handTail}`;
  }

  if (chanceText) return `${chanceText} for ${gains}${handTail}`;
  return `${gains}${handTail}`;
}

export function describeJoker(joker: CustomJoker): string[] {
  if (!joker.rules?.length) return [];
  const counter = { n: 2 };
  return joker.rules.map((rule) => describeRule(rule, counter));
}

export type TextStyle = "plain" | "mult" | "chips" | "money" | "attention" | "green" | "xmult";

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
    if (typeof e.amount !== "number" || !Number.isFinite(e.amount)) fail(field, "effect amount must be a finite number");
    if (e.kind === "xmult" && !(e.amount > 0)) fail(field, "xmult must be greater than 0");
    if (e.kind === "repetitions" && (!Number.isInteger(e.amount) || e.amount < 1 || e.amount > 10)) {
      fail(field, "retriggers must be a whole number from 1 to 10");
    }
  });
}

export function normaliseCreatorMod(input: CreatorMod, others: readonly CreatorMod[]): CreatorMod {
  if (!input || typeof input !== "object") fail("mod", "expected a mod");
  const mod = structuredClone(input);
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
  if (!Array.isArray(mod.jokers)) fail("jokers", "expected a list of jokers");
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
    if (joker.rarity !== 1 && joker.rarity !== 2 && joker.rarity !== 3 && joker.rarity !== 4) {
      fail(`${base}.rarity`, "rarity must be 1, 2, 3, or 4");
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
    if (!Array.isArray(joker.description)) fail(`${base}.description`, "description must be a list of lines");
    joker.description = joker.description.map((line) => String(line));
    joker.description_auto = Boolean(joker.description_auto);
    if (joker.description_auto) joker.description = describeJoker(joker);
    joker.has_art = Boolean(joker.has_art);
  });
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
      return `pseudorandom(${luaString(`${seed}_${slot}`)}) < (G.GAME.probabilities.normal or 1) / card.ability.extra.odds_${slot}`;
  }
}

function effectLine(effect: Effect): string {
  if (effect.kind === "xmult") return `ret.xmult = (ret.xmult or 1) * ${luaNumber(effect.amount)}`;
  return `ret.${effect.kind} = (ret.${effect.kind} or 0) + ${luaNumber(effect.amount)}`;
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
  "hand_scored",
  "card_scored",
  "card_held",
  "retrigger_scored",
  "card_discarded",
  "blind_selected",
];

function contextHeader(trigger: Trigger): string | null {
  switch (trigger) {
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

function emitCalculate(prepared: PreparedRule[]): string[] {
  const lines: string[] = [pad(1, "calculate = function(self, card, context)")];
  let wrote = false;
  for (const trigger of CALC_ORDER) {
    const mine = prepared.filter((p) => p.rule.trigger === trigger && p.rule.effects.length > 0);
    const header = contextHeader(trigger);
    if (!mine.length || !header) continue;
    wrote = true;
    lines.push(pad(2, `if ${header} then`));
    if (needsCard(trigger)) lines.push(pad(3, "local c = context.other_card"));
    lines.push(pad(3, "local ret = {}"));
    for (const item of mine) {
      const effects = item.rule.effects.map(effectLine);
      if (item.conds.length === 0) {
        for (const line of effects) lines.push(pad(3, line));
      } else {
        lines.push(pad(3, `if ${item.conds.join(" and ")} then`));
        for (const line of effects) lines.push(pad(4, line));
        lines.push(pad(3, "end"));
      }
    }
    lines.push(pad(3, "if next(ret) then return ret end"));
    lines.push(pad(2, "end"));
  }
  if (!wrote) return [];
  lines.push(pad(1, "end,"));
  return lines;
}

function emitDollars(prepared: PreparedRule[]): string[] {
  const mine = prepared.filter(
    (p) => p.rule.trigger === "end_of_round" && p.rule.effects.some((e) => e.kind === "dollars"),
  );
  if (!mine.length) return [];
  const lines = [pad(1, "calc_dollar_bonus = function(self, card)"), pad(2, "local d = 0")];
  for (const item of mine) {
    const adds = item.rule.effects
      .filter((e) => e.kind === "dollars")
      .map((e) => `d = d + ${luaNumber(e.amount)}`);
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

function jokerLua(mod: CreatorMod, joker: CustomJoker): string[] {
  const seed = `${mod.prefix}_${joker.key}`;
  const { prepared, odds } = prepareRules(joker, seed);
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
    pad(1, `rarity = ${luaNumber(joker.rarity)},`),
    pad(1, `cost = ${luaNumber(joker.cost)},`),
    pad(1, `atlas = ${luaString(`j_${joker.key}`)},`),
    pad(1, "pos = { x = 0, y = 0 },"),
    pad(1, `blueprint_compat = ${luaBool(joker.blueprint_compat)},`),
    pad(1, `eternal_compat = ${luaBool(joker.eternal_compat)},`),
    pad(1, `perishable_compat = ${luaBool(joker.perishable_compat)},`),
    pad(1, "unlocked = true,"),
    pad(1, "discovered = true,"),
  ];
  if (odds.length) {
    const extras = odds.map((n, i) => `odds_${i + 1} = ${luaNumber(n)}`).join(", ");
    const vars = ["G.GAME.probabilities.normal or 1", ...odds.map((_, i) => `card.ability.extra.odds_${i + 1}`)].join(", ");
    lines.push(pad(1, `config = { extra = { ${extras} } },`));
    lines.push(pad(1, "loc_vars = function(self, info_queue, card)"));
    lines.push(pad(2, `return { vars = { ${vars} } }`));
    lines.push(pad(1, "end,"));
  }
  lines.push(...emitCalculate(prepared));
  lines.push(...emitDollars(prepared));
  lines.push("}");
  return lines;
}

export function previewBuild(mod: CreatorMod): CreatorBuild {
  const jokers = Array.isArray(mod?.jokers) ? mod.jokers : [];
  const warnings: string[] = [];
  if (jokers.length === 0) warnings.push("This mod has no jokers.");
  for (const joker of jokers) {
    const label = joker?.name || joker?.key || "A joker";
    if (!joker?.rules?.length) warnings.push(`${label} has no effects.`);
    else if (joker.rules.some((rule) => !rule.effects?.length)) warnings.push(`${label} has a rule that gives nothing.`);
  }
  const manifest = {
    id: `bmm_${mod?.id ?? "mod"}`,
    name: mod?.name ?? "",
    author: [mod?.author ?? ""],
    description: mod?.description ?? "",
    prefix: mod?.prefix ?? "",
    main_file: "main.lua",
    version: mod?.version ?? "1.0.0",
    badge_colour: mod?.badge_colour ?? "E5484D",
    dependencies: ["Steamodded (>=1.0.0~BETA)"],
  };
  const body = ["-- made with Balatro Mod Menu's joker creator", ""];
  for (const joker of jokers) {
    body.push(...jokerLua(mod, joker));
    body.push("");
  }
  return {
    main_lua: body.join("\n").replace(/\n$/, "") + "\n",
    manifest_json: JSON.stringify(manifest, null, 2),
    warnings,
  };
}
