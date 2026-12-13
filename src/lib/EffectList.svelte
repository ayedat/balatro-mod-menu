<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { effectLabel } from "./creatorLabels";
  import { EFFECT_LABEL, defaultEffect, type EffectKind } from "./creator";
  import type { Effect } from "./types";

  interface Props {
    label: string;
    effects: Effect[];
    allowed: EffectKind[];
    onchange: (effects: Effect[]) => void;
  }

  let { label, effects, allowed, onchange }: Props = $props();

  function update(mutator: (next: Effect[]) => void) {
    const next = structuredClone($state.snapshot(effects)) as Effect[];
    mutator(next);
    onchange(next);
  }

  function readNumber(raw: string, fallback: number): number {
    const n = Number(raw);
    return Number.isFinite(n) ? n : fallback;
  }
</script>

<div class="effects">
  <span class="field-label">{label}</span>
  {#if effects.length === 0}
    <p class="hint">{t("cr.effect.nothingHereYet")}</p>
  {/if}
  {#each effects as effect, index (index)}
    <div class="row">
      <span class="quiet">{t("cr.effect.give")}</span>
      {#if allowed.length > 1}
        <select
          aria-label={t("cr.effect.labelEffect", { label })}
          value={effect.kind}
          onchange={(e) =>
            update((next) => {
              next[index] = defaultEffect(e.currentTarget.value as EffectKind);
            })}
        >
          {#each allowed as kind (kind)}
            <option value={kind}>{effectLabel(kind)}</option>
          {/each}
        </select>
      {:else}
        <span>{effectLabel(effect.kind)}</span>
      {/if}
      {#if effect.kind === "chips" || effect.kind === "mult" || effect.kind === "dollars" || effect.kind === "repetitions" || effect.kind === "xmult"}
        <input
          class="tiny"
          type="number"
          step={effect.kind === "xmult" ? "0.1" : "1"}
          min={effect.kind === "xmult" ? "0.1" : effect.kind === "repetitions" ? "1" : undefined}
          aria-label={t("cr.effect.amount")}
          value={effect.amount}
          oninput={(e) =>
            update((next) => {
              const current = next[index];
              if (!current || current.kind === "grow" || current.kind === "reset" || current.kind === "give_stored") return;
              const amount = effect.kind === "xmult" ? readNumber(e.currentTarget.value, current.amount) : Math.round(readNumber(e.currentTarget.value, current.amount));
              next[index] = { kind: current.kind, amount };
            })}
        />
      {/if}
      <button type="button" class="btn danger sm" onclick={() => update((next) => next.splice(index, 1))}>{t("cr.blind.remove")}</button>
    </div>
  {/each}
  {#if allowed.length}
    <button type="button" class="btn ghost sm" onclick={() => onchange([...effects, defaultEffect(allowed[0])])}>{t("cr.effect.addEffect")}</button>
  {/if}
</div>

<style>
  .effects {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .hint,
  .quiet {
    margin: 0;
    color: var(--muted);
    font-size: 0.82rem;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .tiny {
    width: 5.5rem;
  }
</style>
