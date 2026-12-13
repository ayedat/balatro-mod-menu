// Translated names for the creator's fixed lists (triggers, effects, hands,
// template blurbs...). The lists in creator.ts / runSetup.ts / inRun.ts /
// cards.ts keep their English labels, because generated Lua and the auto
// descriptions use them. Here we only look up the matching `cr.*` key for
// the UI, and fall back to the English label for anything without one.
import { t, type TKey } from "./i18n/index.svelte";
import en from "./i18n/locales/en";
import { CONDITION_LABEL, EFFECT_LABEL, STAT_LABEL, ACTION_LABEL, weightLabel, type ConditionKind, type EffectKind, type ActionKind } from "./creator";
import type { CreatorMod, Stat } from "./types";

/** `t(key)` when the key exists, otherwise `fallback`. */
export function tl(key: string, fallback: string): string {
  return key in en ? t(key as TKey) : fallback;
}

const ident = (s: string) =>
  s
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_|_$/g, "");

/** A `{ id, label }` item from one of the fixed lists, e.g. `listLabel("debuff", kind)`. */
export function listLabel(group: string, item: { id: string | number; label: string }): string {
  return tl(`cr.${group}.${item.id}`, item.label);
}

export const handLabel = (hand: string) => tl(`cr.hand.${ident(hand)}`, hand);
export const suitLabel = (suit: string) => tl(`cr.suitName.${ident(suit)}`, suit);
export const setLabel = (set: string) => tl(`cr.set.${set}`, set);
export const triggerLabel = (spec: { id: string; when: string }) => tl(`cr.trigger.${spec.id}`, spec.when);
export const conditionLabel = (kind: ConditionKind) => tl(`cr.condition.${kind}`, CONDITION_LABEL[kind]);
export const effectLabel = (kind: EffectKind) => tl(`cr.effectKind.${kind}`, EFFECT_LABEL[kind]);
export const statLabel = (stat: Stat) => tl(`cr.stat.${stat}`, STAT_LABEL[stat]);
export const actionLabel = (kind: ActionKind) => tl(`cr.actionKind.${kind}`, ACTION_LABEL[kind]);
export const rarityName = (id: number, label: string) => tl(`cr.rarityName.${id}`, label);
/** Starter template blurb. Template ids are unique across all item kinds. */
export const blurbOf = (template: { id: string; blurb: string }) => tl(`cr.tpl.${template.id}`, template.blurb);

type Countable = Partial<
  Pick<
    CreatorMod,
    "jokers" | "consumables" | "decks" | "vouchers" | "challenges" | "tags" | "blinds" | "boosters" | "enhancements" | "seals" | "editions"
  >
>;

/** "3 jokers, 1 deck" for a mod card in the Create tab (UI twin of creator.ts `contentCountLabel`). */
export function contentCountText(mod: Countable): string {
  const parts = [t("cr.count.joker", { count: mod.jokers?.length ?? 0 })];
  const rest: [keyof Countable, TKey][] = [
    ["consumables", "cr.count.card"],
    ["decks", "cr.count.deck"],
    ["vouchers", "cr.count.voucher"],
    ["challenges", "cr.count.challenge"],
    ["tags", "cr.count.tag"],
    ["blinds", "cr.count.blind"],
    ["boosters", "cr.count.pack"],
    ["enhancements", "cr.count.enhancement"],
    ["seals", "cr.count.seal"],
    ["editions", "cr.count.edition"],
  ];
  for (const [field, key] of rest) {
    const n = mod[field]?.length ?? 0;
    if (n) parts.push(t(key, { count: n }));
  }
  return parts.join(", ");
}

/** How often a custom rarity shows, in words (UI twin of creator.ts `weightLabel`). */
export const weightText = (weight: number) => {
  const label = weightLabel(weight);
  return tl(`cr.weight.${ident(label)}`, label);
};
