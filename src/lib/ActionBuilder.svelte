<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { actionLabel, handLabel, setLabel, suitLabel } from "./creatorLabels";
  import ItemRefField from "./ItemRefField.svelte";
  import {
    ACTION_LABEL,
    POKER_HANDS,
    SUITS,
    VANILLA_SETS,
    actionNeedsSelection,
    allowedActionKinds,
    defaultAction,
    type ActionKind,
  } from "./creator";
  import type { Action, CreatorMod, CustomConsumableType } from "./types";

  interface Props {
    actions: Action[];
    selectMax: number;
    types: CustomConsumableType[];
    mod: CreatorMod;
    onchange: (actions: Action[]) => void;
  }

  let { actions, selectMax, types, mod, onchange }: Props = $props();

  const createSets = $derived([
    ...VANILLA_SETS.map((set) => ({ id: set.id, label: setLabel(set.id) })),
    { id: "Joker", label: setLabel("Joker") },
    ...types.map((type) => ({ id: type.key, label: type.name })),
  ]);

  function update(mutator: (next: Action[]) => void) {
    const next = structuredClone($state.snapshot(actions)) as Action[];
    mutator(next);
    onchange(next);
  }

  function kindsFor(action: Action): ActionKind[] {
    const allowed = allowedActionKinds(selectMax);
    return allowed.includes(action.kind) ? allowed : [action.kind, ...allowed];
  }

  function readNumber(raw: string, fallback: number): number {
    const n = Number(raw);
    return Number.isFinite(n) ? n : fallback;
  }
</script>

<div class="actions">
  {#if actions.length === 0}
    <p class="hint">{t("cr.action.addAnActionACard")}</p>
  {/if}
  {#each actions as action, index (index)}
    <article class="action">
      <div class="sentence">
        <span class="word">{index === 0 ? t("cr.action.do") : t("cr.action.then")}</span>
        <select
          aria-label={index === 0 ? t("cr.action.action") : t("cr.action.nextAction")}
          value={action.kind}
          onchange={(e) =>
            update((next) => {
              next[index] = defaultAction(e.currentTarget.value as ActionKind, selectMax);
            })}
        >
          {#each kindsFor(action) as kind (kind)}
            <option value={kind}>{actionLabel(kind)}</option>
          {/each}
        </select>

        {#if action.kind === "enhance"}
          <ItemRefField
            label={t("cr.action.enhancement")}
            kind="enhancement"
            {mod}
            value={action.enhancement}
            onchange={(value) => {
              if (!value) return;
              update((next) => {
                next[index] = { kind: "enhance", enhancement: value };
              });
            }}
          />
        {:else if action.kind === "set_suit"}
          <select
            aria-label={t("cr.action.suit")}
            value={action.suit}
            onchange={(e) =>
              update((next) => {
                next[index] = { kind: "set_suit", suit: e.currentTarget.value as typeof action.suit };
              })}
          >
            {#each SUITS as suit (suit)}
              <option value={suit}>{suitLabel(suit)}</option>
            {/each}
          </select>
        {:else if action.kind === "rank_up"}
          <span class="quiet">{t("cr.action.by")}</span>
          <input
            class="tiny"
            type="number"
            min="1"
            max="12"
            step="1"
            aria-label={t("cr.action.ranksToGain")}
            value={action.amount}
            oninput={(e) =>
              update((next) => {
                next[index] = { kind: "rank_up", amount: Math.round(readNumber(e.currentTarget.value, action.amount)) };
              })}
          />
        {:else if action.kind === "add_seal"}
          <ItemRefField
            label={t("cr.action.seal")}
            kind="seal"
            {mod}
            value={action.seal}
            onchange={(value) => {
              if (!value) return;
              update((next) => {
                next[index] = { kind: "add_seal", seal: value };
              });
            }}
          />
        {:else if action.kind === "add_edition"}
          <ItemRefField
            label={t("cr.action.edition")}
            kind="edition"
            {mod}
            value={action.edition}
            onchange={(value) => {
              if (!value) return;
              update((next) => {
                const current = next[index];
                if (current.kind !== "add_edition") return;
                next[index] = { kind: "add_edition", target: current.target, edition: value };
              });
            }}
          />
          <span class="quiet">{t("cr.action.on")}</span>
          <select
            aria-label={t("cr.action.editionTarget")}
            value={action.target}
            onchange={(e) =>
              update((next) => {
                const current = next[index];
                if (current.kind !== "add_edition") return;
                const target = e.currentTarget.value === "random_joker" ? "random_joker" : "selected";
                next[index] = { kind: "add_edition", edition: current.edition, target };
              })}
          >
            {#if selectMax >= 1 || action.target === "selected"}
              <option value="selected">{t("cr.action.selectedCards")}</option>
            {/if}
            <option value="random_joker">{t("cr.action.aRandomJoker")}</option>
          </select>
        {:else if action.kind === "copy_selected"}
          <input
            class="tiny"
            type="number"
            min="1"
            max="5"
            step="1"
            aria-label={t("cr.action.numberOfCopies")}
            value={action.copies}
            oninput={(e) =>
              update((next) => {
                next[index] = { kind: "copy_selected", copies: Math.round(readNumber(e.currentTarget.value, action.copies)) };
              })}
          />
          <span class="quiet">{action.copies === 1 ? "copy" : "copies"}</span>
        {:else if action.kind === "money"}
          <input
            class="tiny"
            type="number"
            min="-50"
            max="100"
            step="1"
            aria-label={t("cr.action.dollars")}
            value={action.amount}
            oninput={(e) =>
              update((next) => {
                next[index] = { kind: "money", amount: Math.round(readNumber(e.currentTarget.value, action.amount)) };
              })}
          />
        {:else if action.kind === "double_money"}
          <span class="quiet">{t("cr.action.upTo")}</span>
          <input
            class="tiny"
            type="number"
            min="1"
            max="100"
            step="1"
            aria-label={t("cr.action.maximumDollarsGained")}
            value={action.max}
            oninput={(e) =>
              update((next) => {
                next[index] = { kind: "double_money", max: Math.round(readNumber(e.currentTarget.value, action.max)) };
              })}
          />
        {:else if action.kind === "level_up_hand"}
          <select
            aria-label={t("cr.action.handToLevel")}
            value={action.hand}
            onchange={(e) =>
              update((next) => {
                const current = next[index];
                if (current.kind !== "level_up_hand") return;
                next[index] = { kind: "level_up_hand", levels: current.levels, hand: e.currentTarget.value as typeof action.hand };
              })}
          >
            <option value="most_played">{t("cr.action.mostPlayedHand")}</option>
            {#each POKER_HANDS as hand (hand)}
              <option value={hand}>{handLabel(hand)}</option>
            {/each}
          </select>
          <input
            class="tiny"
            type="number"
            min="1"
            max="10"
            step="1"
            aria-label={t("cr.action.levels")}
            value={action.levels}
            oninput={(e) =>
              update((next) => {
                const current = next[index];
                if (current.kind !== "level_up_hand") return;
                next[index] = {
                  kind: "level_up_hand",
                  hand: current.hand,
                  levels: Math.round(readNumber(e.currentTarget.value, current.levels)),
                };
              })}
          />
          <span class="quiet">{action.levels === 1 ? "level" : "levels"}</span>
        {:else if action.kind === "create"}
          <input
            class="tiny"
            type="number"
            min="1"
            max="5"
            step="1"
            aria-label={t("cr.action.howManyCardsToCreate")}
            value={action.count}
            oninput={(e) =>
              update((next) => {
                const current = next[index];
                if (current.kind !== "create") return;
                next[index] = { kind: "create", set: current.set, count: Math.round(readNumber(e.currentTarget.value, current.count)) };
              })}
          />
          <select
            aria-label={t("cr.action.whatToCreate")}
            value={action.set}
            onchange={(e) =>
              update((next) => {
                const current = next[index];
                if (current.kind !== "create") return;
                next[index] = { kind: "create", count: current.count, set: e.currentTarget.value };
              })}
          >
            {#each createSets as set (set.id)}
              <option value={set.id}>{set.label}</option>
            {/each}
          </select>
        {/if}
        {#if actionNeedsSelection(action) && selectMax < 1}
          <span class="needs">{t("cr.action.needsASelection")}</span>
        {/if}
      </div>
      <button type="button" class="btn danger sm" onclick={() => update((next) => next.splice(index, 1))}>
        {t("cr.action.removeAction")}
      </button>
    </article>
  {/each}
  <select
    class="adder"
    aria-label={t("cr.action.addAnAction")}
    value=""
    onchange={(e) => {
      const kind = e.currentTarget.value as ActionKind;
      e.currentTarget.value = "";
      if (!kind) return;
      onchange([...structuredClone($state.snapshot(actions)) as Action[], defaultAction(kind, selectMax)]);
    }}
  >
    <option value="">{t("cr.action.addAction")}</option>
    {#each allowedActionKinds(selectMax) as kind (kind)}
      <option value={kind}>{actionLabel(kind)}</option>
    {/each}
  </select>
</div>

<style>
  .actions {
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

  .action {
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

  .tiny {
    width: 5.2rem;
  }

  .adder {
    max-width: 14rem;
  }

  .needs {
    color: var(--red-text);
    font-size: 0.78rem;
    font-weight: 700;
  }

  select,
  input {
    font-size: 0.86rem;
  }
</style>
