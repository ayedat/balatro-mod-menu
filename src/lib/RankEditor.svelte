<script lang="ts">
  import { RANKS, rankShort, type FieldError } from "./creator";
  import EditorFrame from "./EditorFrame.svelte";
  import RankCard from "./RankCard.svelte";
  import type { CreatorMod, CustomRank, PoolMode } from "./types";

  interface Props {
    mod: CreatorMod;
    index: number;
    rank: CustomRank;
    fieldError: FieldError | null;
    ondirty: () => void;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { mod, index, rank, fieldError, ondirty, onrename, onremove, onback }: Props = $props();
  const others = $derived((mod.ranks ?? []).filter((item) => item.key !== rank.key));

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `ranks[${index}].${suffix}` || fieldError.field.startsWith(`ranks[${index}].${suffix}`) ? fieldError.message : null;
  }

  function setAfter(raw: string) {
    const n = Number(raw);
    rank.after = Number.isInteger(n) && n >= 2 && n <= 14 && String(n) === raw ? n : raw;
    ondirty();
  }
</script>

<EditorFrame title={rank.name || "Rank"} backLabel="Suits & ranks" {onback} {onremove}>
  {#snippet preview()}
    <RankCard {rank} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">Basics</h3>
    <p class="hint">Straights follow the rank this one comes after. Jack can point at a new face, and that face can point at Queen.</p>
    <div class="grid">
      <label class="field">
        <span class="field-label">Name</span>
        <input value={rank.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { rank.name = e.currentTarget.value; ondirty(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Key</span>
        <input
          value={rank.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== rank.key) onrename(rank.key, next);
            rank.key = next;
            ondirty();
          }}
        />
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Shorthand</span>
        <input value={rank.shorthand} maxlength="4" aria-invalid={err("shorthand") ? true : undefined} oninput={(e) => { rank.shorthand = e.currentTarget.value; ondirty(); }} />
        <span class="hint">Shown in the corners. Up to 4 characters.</span>
        {#if err("shorthand")}<span class="field-error" role="alert">{err("shorthand")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Chips (0 to 50)</span>
        <input type="number" min="0" max="50" step="1" value={rank.nominal} oninput={(e) => { rank.nominal = Math.round(Number(e.currentTarget.value) || 0); ondirty(); }} />
        {#if err("nominal")}<span class="field-error" role="alert">{err("nominal")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Comes after</span>
        <select value={String(rank.after)} aria-invalid={err("after") ? true : undefined} onchange={(e) => setAfter(e.currentTarget.value)}>
          {#each RANKS as item (item)}
            <option value={item}>{rankShort(item)}</option>
          {/each}
          {#each others as item (item.key)}
            <option value={item.key}>{item.name || item.key}</option>
          {/each}
        </select>
        {#if err("after")}<span class="field-error" role="alert">{err("after")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">In the pool</span>
        <select value={rank.in_pool} onchange={(e) => { rank.in_pool = e.currentTarget.value as PoolMode; ondirty(); }}>
          <option value="always">Always</option>
          <option value="deck_only">Only when a deck or challenge adds it</option>
        </select>
      </label>
      <label class="check">
        <input type="checkbox" checked={rank.face} onchange={(e) => { rank.face = e.currentTarget.checked; ondirty(); }} />
        Face card
      </label>
      <label class="check">
        <input type="checkbox" checked={rank.straight_edge} onchange={(e) => { rank.straight_edge = e.currentTarget.checked; ondirty(); }} />
        Straight edge
      </label>
    </div>
  </section>
</EditorFrame>

<style>
  .section-card,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field {
    gap: 5px;
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .field-error {
    color: var(--red-text);
    font-size: 0.78rem;
    font-weight: 700;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
  }
</style>
