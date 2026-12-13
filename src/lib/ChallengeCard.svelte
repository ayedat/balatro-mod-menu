<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel } from "./creatorLabels";
  import { CHALLENGE_RULES, itemLabel } from "./creator";
  import type { Challenge, CreatorMod } from "./types";

  interface Props {
    challenge: Challenge;
    mod: CreatorMod;
    compact?: boolean;
  }

  let { challenge, mod, compact = false }: Props = $props();

  const ruleText = $derived(
    challenge.rules
      .map((rule) => CHALLENGE_RULES.some((item) => item.id === rule.id) ? listLabel("chRule", { id: rule.id, label: CHALLENGE_RULES.find((item) => item.id === rule.id)!.label }) : rule.id)
      .join(", "),
  );

  const tweaks = $derived.by(() => {
    const mods = challenge.modifiers;
    const bits: string[] = [];
    if (mods.dollars !== null) bits.push(`$${mods.dollars}`);
    if (mods.hands !== null) bits.push(t("cr.challenge.tweak.hands", { n: mods.hands }));
    if (mods.discards !== null) bits.push(t("cr.challenge.tweak.discards", { n: mods.discards }));
    if (mods.hand_size !== null) bits.push(t("cr.challenge.tweak.handSize", { n: mods.hand_size }));
    if (mods.joker_slots !== null) bits.push(t("cr.challenge.tweak.jokerSlots", { n: mods.joker_slots }));
    if (mods.consumable_slots !== null) bits.push(t("cr.challenge.tweak.consumableSlots", { n: mods.consumable_slots }));
    if (mods.reroll_cost !== null) bits.push(t("cr.challenge.tweak.reroll", { n: mods.reroll_cost }));
    return bits.join(" · ");
  });
</script>

<article class="card" class:compact>
  <h3 class="name">{challenge.name || t("cr.unnamed.challenge")}</h3>
  <p class="line">{t("cr.challenge.deckName", { deck: itemLabel(mod, "deck", challenge.deck) })}</p>
  <p class="line">{ruleText || t("cr.challenge.noSpecialRules")}</p>
  {#if tweaks}<p class="line">{tweaks}</p>{/if}
  {#if challenge.jokers.length}<p class="line">{t("cr.challenge.startingJokers", { count: challenge.jokers.length })}</p>{/if}
</article>

<style>
  .card {
    width: 220px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 14px;
    border-radius: 16px;
    border: 2px solid var(--line-hi);
    background: linear-gradient(180deg, #2a261f, #14120f);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: left;
  }

  .compact {
    width: 180px;
  }

  .name {
    margin: 0;
    font-size: 1rem;
    font-weight: 800;
  }

  .line {
    margin: 0;
    color: var(--text-2);
    font-size: 0.8rem;
    font-weight: 700;
  }
</style>
