<script lang="ts">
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
      .map((rule) => CHALLENGE_RULES.find((item) => item.id === rule.id)?.label ?? rule.id)
      .join(", "),
  );

  const tweaks = $derived.by(() => {
    const mods = challenge.modifiers;
    const bits: string[] = [];
    if (mods.dollars !== null) bits.push(`$${mods.dollars}`);
    if (mods.hands !== null) bits.push(`${mods.hands} hands`);
    if (mods.discards !== null) bits.push(`${mods.discards} discards`);
    if (mods.hand_size !== null) bits.push(`hand ${mods.hand_size}`);
    if (mods.joker_slots !== null) bits.push(`${mods.joker_slots} joker slots`);
    if (mods.consumable_slots !== null) bits.push(`${mods.consumable_slots} consumable slots`);
    if (mods.reroll_cost !== null) bits.push(`reroll $${mods.reroll_cost}`);
    return bits.join(" · ");
  });
</script>

<article class="card" class:compact>
  <h3 class="name">{challenge.name || "Unnamed challenge"}</h3>
  <p class="line">Deck: {itemLabel(mod, "deck", challenge.deck)}</p>
  <p class="line">{ruleText || "No special rules."}</p>
  {#if tweaks}<p class="line">{tweaks}</p>{/if}
  {#if challenge.jokers.length}<p class="line">{challenge.jokers.length} starting joker{challenge.jokers.length === 1 ? "" : "s"}</p>{/if}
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
