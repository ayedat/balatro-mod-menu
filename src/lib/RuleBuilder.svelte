<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { conditionLabel, effectLabel, handLabel, statLabel, suitLabel, triggerLabel } from "./creatorLabels";
  import {
    CONDITION_LABEL,
    EFFECT_LABEL,
    POKER_HANDS,
    RANKS,
    STATS,
    STAT_LABEL,
    SUITS,
    TRIGGERS,
    coerceRule,
    defaultCondition,
    defaultEffect,
    effectStats,
    emptyRule,
    rankShort,
    triggerSpec,
    type ConditionKind,
    type EffectKind,
  } from "./creator";
  import type { Condition, Effect, Rule, Stat, Trigger } from "./types";

  interface Props {
    rules: Rule[];
    onchange: (rules: Rule[]) => void;
  }

  let { rules, onchange }: Props = $props();

  function update(mutator: (next: Rule[]) => void) {
    const next = structuredClone($state.snapshot(rules)) as Rule[];
    mutator(next);
    onchange(next);
  }

  function setTrigger(index: number, trigger: Trigger) {
    update((next) => {
      next[index] = coerceRule(next[index], trigger);
    });
  }

  function addCondition(index: number, kind: ConditionKind) {
    if (!kind) return;
    update((next) => {
      next[index].conditions = [...next[index].conditions, defaultCondition(kind)];
    });
  }

  function addEffect(index: number, kind: EffectKind) {
    if (!kind) return;
    update((next) => {
      next[index].effects = [...next[index].effects, defaultEffect(kind)];
    });
  }

  function removeCondition(ruleIndex: number, conditionIndex: number) {
    update((next) => {
      next[ruleIndex].conditions = next[ruleIndex].conditions.filter((_, i) => i !== conditionIndex);
    });
  }

  function removeEffect(ruleIndex: number, effectIndex: number) {
    update((next) => {
      next[ruleIndex].effects = next[ruleIndex].effects.filter((_, i) => i !== effectIndex);
    });
  }

  function patchCondition(ruleIndex: number, conditionIndex: number, condition: Condition) {
    update((next) => {
      next[ruleIndex].conditions[conditionIndex] = condition;
    });
  }

  function patchEffect(ruleIndex: number, effectIndex: number, effect: Effect) {
    update((next) => {
      next[ruleIndex].effects[effectIndex] = effect;
    });
  }

  function hasAmount(effect: Effect): effect is Extract<Effect, { amount: number }> {
    return effect.kind !== "reset" && effect.kind !== "give_stored";
  }

  function isCounterEffect(effect: Effect): effect is Extract<Effect, { kind: "grow" | "reset" | "give_stored" }> {
    return effect.kind === "grow" || effect.kind === "reset" || effect.kind === "give_stored";
  }

  function setEffectKind(ruleIndex: number, effectIndex: number, kind: EffectKind) {
    update((next) => {
      const trigger = next[ruleIndex].trigger;
      const current = next[ruleIndex].effects[effectIndex];
      const fresh = defaultEffect(kind, trigger);
      if (hasAmount(fresh) && hasAmount(current) && Number.isFinite(current.amount)) {
        if (fresh.kind === "repetitions") fresh.amount = Math.min(10, Math.max(1, Math.round(current.amount) || 1));
        else if (fresh.kind === "xmult") fresh.amount = current.amount > 0 ? current.amount : 2;
        else fresh.amount = current.amount;
      }
      if (isCounterEffect(fresh) && isCounterEffect(current) && effectStats(trigger, fresh.kind).includes(current.stat)) {
        fresh.stat = current.stat;
      }
      next[ruleIndex].effects[effectIndex] = fresh;
    });
  }

  function setEffectStat(ruleIndex: number, effectIndex: number, stat: Stat) {
    update((next) => {
      const effect = next[ruleIndex].effects[effectIndex];
      if (effect.kind === "grow" || effect.kind === "reset" || effect.kind === "give_stored") {
        next[ruleIndex].effects[effectIndex] = { ...effect, stat };
      }
    });
  }

  function toggleRank(ruleIndex: number, conditionIndex: number, condition: Extract<Condition, { kind: "card_rank" }>, rank: number) {
    const has = condition.ranks.includes(rank);
    const ranks = has ? condition.ranks.filter((item) => item !== rank) : [...condition.ranks, rank].sort((a, b) => a - b);
    if (ranks.length === 0) return;
    patchCondition(ruleIndex, conditionIndex, { kind: "card_rank", ranks });
  }

  function readNumber(raw: string, fallback: number): number {
    const n = Number(raw);
    return Number.isFinite(n) ? n : fallback;
  }
</script>

<div class="rules">
  {#if rules.length === 0}
    <p class="hint">{t("cr.rule.addARuleToSay")}</p>
  {/if}

  {#each rules as rule, ri (ri)}
    {@const spec = triggerSpec(rule.trigger)}
    <article class="rule">
      <div class="sentence">
        <span class="word">{t("cr.rule.when")}</span>
        <select
          aria-label={t("cr.rule.whenThisRuleHappens")}
          value={rule.trigger}
          onchange={(e) => setTrigger(ri, e.currentTarget.value as Trigger)}
        >
          {#each TRIGGERS as trigger (trigger.id)}
            <option value={trigger.id}>{triggerLabel(trigger)}</option>
          {/each}
        </select>

        <span class="word">{t("cr.rule.if")}</span>
        {#if rule.conditions.length === 0}
          <span class="quiet">{t("cr.rule.always")}</span>
        {/if}
        {#each rule.conditions as condition, ci (ci)}
          <span class="chip-row">
            {#if condition.kind === "hand_type"}
              <select
                aria-label={t("cr.rule.handMatch")}
                value={condition.mode}
                onchange={(e) =>
                  patchCondition(ri, ci, {
                    kind: "hand_type",
                    hand: condition.hand,
                    mode: e.currentTarget.value === "is" ? "is" : "contains",
                  })}
              >
                <option value="contains">{t("cr.rule.contains")}</option>
                <option value="is">{t("cr.rule.is")}</option>
              </select>
              <select
                aria-label={t("cr.rule.pokerHand")}
                value={condition.hand}
                onchange={(e) =>
                  patchCondition(ri, ci, {
                    kind: "hand_type",
                    mode: condition.mode,
                    hand: e.currentTarget.value as typeof condition.hand,
                  })}
              >
                {#each POKER_HANDS as hand (hand)}
                  <option value={hand}>{handLabel(hand)}</option>
                {/each}
              </select>
            {:else if condition.kind === "card_suit"}
              <span class="quiet">{t("cr.rule.suit")}</span>
              <select
                aria-label={t("cr.action.suit")}
                value={condition.suit}
                onchange={(e) =>
                  patchCondition(ri, ci, {
                    kind: "card_suit",
                    suit: e.currentTarget.value as typeof condition.suit,
                  })}
              >
                {#each SUITS as suit (suit)}
                  <option value={suit}>{suitLabel(suit)}</option>
                {/each}
              </select>
            {:else if condition.kind === "card_rank"}
              <span class="ranks" role="group" aria-label={t("cr.rule.ranks")}>
                {#each RANKS as rank (rank)}
                  <button
                    type="button"
                    class="rank"
                    class:on={condition.ranks.includes(rank)}
                    aria-pressed={condition.ranks.includes(rank)}
                    onclick={() => toggleRank(ri, ci, condition, rank)}
                  >
                    {rankShort(rank)}
                  </button>
                {/each}
              </span>
            {:else if condition.kind === "card_face"}
              <span class="quiet">{t("cr.rule.itIsAFaceCard")}</span>
            {:else if condition.kind === "hand_size"}
              <select
                aria-label={t("cr.rule.howManyCardsWerePlayed")}
                value={condition.op}
                onchange={(e) =>
                  patchCondition(ri, ci, {
                    kind: "hand_size",
                    op: e.currentTarget.value === "gte" ? "gte" : "lte",
                    n: condition.n,
                  })}
              >
                <option value="lte">{t("cr.rule.atMost")}</option>
                <option value="gte">{t("cr.rule.atLeast")}</option>
              </select>
              <input
                class="tiny"
                type="number"
                min="1"
                max="5"
                step="1"
                aria-label={t("cr.rule.numberOfCardsPlayed")}
                value={condition.n}
                oninput={(e) =>
                  patchCondition(ri, ci, {
                    kind: "hand_size",
                    op: condition.op,
                    n: Math.round(readNumber(e.currentTarget.value, condition.n)),
                  })}
              />
              <span class="quiet">{t("cr.rule.cardsPlayed")}</span>
            {:else if condition.kind === "no_discards_left"}
              <span class="quiet">{t("cr.rule.noDiscardsAreLeft")}</span>
            {:else if condition.kind === "chance"}
              <span class="quiet">{t("cr.rule.1In")}</span>
              <input
                class="tiny"
                type="number"
                min="2"
                max="1000"
                step="1"
                aria-label={t("cr.rule.chanceDenominator")}
                value={condition.one_in}
                oninput={(e) =>
                  patchCondition(ri, ci, {
                    kind: "chance",
                    one_in: Math.round(readNumber(e.currentTarget.value, condition.one_in)),
                  })}
              />
            {/if}
            <button
              type="button"
              class="btn ghost sm icon-only"
              aria-label={t("cr.rule.removeCondition", { name: conditionLabel(condition.kind) })}
              onclick={() => removeCondition(ri, ci)}
            >
              ×
            </button>
          </span>
        {/each}
        <select
          class="adder"
          aria-label={t("cr.rule.addACondition")}
          value=""
          onchange={(e) => {
            const kind = e.currentTarget.value as ConditionKind;
            e.currentTarget.value = "";
            addCondition(ri, kind);
          }}
        >
          <option value="">{t("cr.rule.addCondition")}</option>
          {#each spec.conditions as kind (kind)}
            <option value={kind}>{conditionLabel(kind)}</option>
          {/each}
        </select>

        <span class="word">{t("cr.effect.give")}</span>
        {#each rule.effects as effect, ei (ei)}
          <span class="chip-row">
            <select
              aria-label={t("cr.rule.effect")}
              value={effect.kind}
              onchange={(e) => setEffectKind(ri, ei, e.currentTarget.value as EffectKind)}
            >
              {#each spec.effects as kind (kind)}
                <option value={kind}>{effectLabel(kind)}</option>
              {/each}
            </select>
            {#if effect.kind === "grow" || effect.kind === "reset" || effect.kind === "give_stored"}
              {@const stats = effect.kind === "give_stored" ? effectStats(rule.trigger, effect.kind) : STATS}
              <select
                aria-label={t("cr.rule.counter")}
                value={effect.stat}
                onchange={(e) => setEffectStat(ri, ei, e.currentTarget.value as Stat)}
              >
                {#each stats as stat (stat)}
                  <option value={stat}>{statLabel(stat)}</option>
                {/each}
              </select>
            {/if}
            {#if effect.kind !== "reset" && effect.kind !== "give_stored"}
              <input
                class="tiny"
                type="number"
                aria-label={t("cr.effect.amount")}
                min={effect.kind === "repetitions" ? 1 : effect.kind === "xmult" ? 0.1 : undefined}
                max={effect.kind === "repetitions" ? 10 : undefined}
                step={effect.kind === "xmult" || effect.kind === "grow" ? 0.05 : 1}
                value={effect.amount}
                oninput={(e) =>
                  patchEffect(ri, ei, {
                    ...effect,
                    amount: readNumber(e.currentTarget.value, effect.amount),
                  })}
              />
            {/if}
            <button
              type="button"
              class="btn ghost sm icon-only"
              aria-label={t("cr.rule.removeEffect", { name: effectLabel(effect.kind) })}
              onclick={() => removeEffect(ri, ei)}
            >
              ×
            </button>
          </span>
        {/each}
        <select
          class="adder"
          aria-label={t("cr.rule.addAnEffect")}
          value=""
          onchange={(e) => {
            const kind = e.currentTarget.value as EffectKind;
            e.currentTarget.value = "";
            addEffect(ri, kind);
          }}
        >
          <option value="">{t("cr.effect.addEffect")}</option>
          {#each spec.effects as kind (kind)}
            <option value={kind}>{effectLabel(kind)}</option>
          {/each}
        </select>
      </div>
      <button type="button" class="btn danger sm" onclick={() => update((next) => next.splice(ri, 1))}>
        {t("cr.rule.removeRule")}
      </button>
    </article>
  {/each}

  <button type="button" class="btn ghost" onclick={() => onchange([...structuredClone($state.snapshot(rules)) as Rule[], emptyRule()])}>
    {t("cr.rule.addRule")}
  </button>
</div>

<style>
  .rules {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .hint,
  .quiet {
    color: var(--muted);
  }

  .hint {
    margin: 0;
    font-size: 0.88rem;
  }

  .rule {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-3);
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
  }

  .sentence {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .word {
    font-weight: 800;
    color: var(--text-2);
  }

  .chip-row {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    border-radius: var(--radius-sm);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .tiny {
    width: 5.2rem;
  }

  .adder {
    max-width: 11rem;
  }

  .ranks {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .rank {
    min-width: 1.7rem;
    height: 1.7rem;
    padding: 0 5px;
    border-radius: var(--radius-xs);
    border: 1px solid var(--line-hi);
    background: var(--bg);
    color: var(--text-2);
    font: inherit;
    font-size: 0.75rem;
    font-weight: 800;
    cursor: pointer;
  }

  .rank.on {
    background: var(--fill-blue);
    border-color: var(--fill-blue-top);
    color: #fff;
  }

  select,
  input {
    font-size: 0.86rem;
  }
</style>
