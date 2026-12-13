<script lang="ts">
  import ArtEditor from "./ArtEditor.svelte";
  import DescriptionField from "./DescriptionField.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import EffectList from "./EffectList.svelte";
  import SealCard from "./SealCard.svelte";
  import { artSize, cssHex, describeSeal, type FieldError } from "./creator";
  import type { Seal } from "./types";

  interface Props {
    modId: string;
    index: number;
    seal: Seal;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { modId, index, seal, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  const size = artSize("seal");
  const lines = $derived(describeSeal(seal));

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `seals[${index}].${suffix}` || fieldError.field.startsWith(`seals[${index}].${suffix}`) ? fieldError.message : null;
  }

  function touch() {
    if (seal.description_auto) seal.description = describeSeal(seal);
    ondirty();
  }

  function setHex(raw: string) {
    seal.badge_colour = raw.replace(/^#/, "").replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
    touch();
  }
</script>

<EditorFrame title={seal.name || "Seal"} backLabel="Seals" {onback} {onremove}>
  {#snippet preview()}
    <SealCard {seal} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">Basics</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">Name</span>
        <input value={seal.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { seal.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Key</span>
        <input
          value={seal.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== seal.key) onrename(seal.key, next);
            seal.key = next;
            ondirty();
          }}
        />
        <span class="hint">Unique across this mod's items.</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Weight (0 to 20)</span>
        <input type="number" min="0" max="20" step="0.1" value={seal.weight} oninput={(e) => { seal.weight = Number(e.currentTarget.value) || 0; touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">Badge colour</span>
        <span class="hex">
          <input type="color" aria-label="Badge colour" value={cssHex(seal.badge_colour, "5B8DEF")} oninput={(e) => setHex(e.currentTarget.value)} />
          <input value={seal.badge_colour} maxlength="6" spellcheck="false" aria-label="Badge colour hex" oninput={(e) => setHex(e.currentTarget.value)} />
        </span>
      </label>
      <label class="field">
        <span class="field-label">When discarded, create</span>
        <select
          value={seal.on_discard.create ?? ""}
          onchange={(e) => {
            const raw = e.currentTarget.value;
            seal.on_discard.create = raw === "Tarot" || raw === "Planet" || raw === "Spectral" ? raw : null;
            touch();
          }}
        >
          <option value="">Nothing</option>
          <option value="Tarot">A Tarot card</option>
          <option value="Planet">A Planet card</option>
          <option value="Spectral">A Spectral card</option>
        </select>
      </label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">Art</h3>
    <p class="hint">Seal sprite, {size.px}×{size.py}.</p>
    <ArtEditor {modId} item={seal} {artUrl} px={size.px} py={size.py} {onart} {ondirty} {onsave} />
  </section>

  <section class="section-card">
    <h3 class="section-title">Effects</h3>
    <EffectList label="When this card scores" effects={seal.scored} allowed={["chips", "mult", "xmult", "dollars", "repetitions"]} onchange={(effects) => { seal.scored = effects; touch(); }} />
    <EffectList label="At end of round, if held" effects={seal.end_of_round_held} allowed={["dollars"]} onchange={(effects) => { seal.end_of_round_held = effects; touch(); }} />
  </section>

  <DescriptionField
    auto={seal.description_auto}
    {lines}
    description={seal.description}
    error={err("description")}
    emptyHint="Add an effect and the description will show up here."
    onauto={(on) => {
      seal.description_auto = on;
      if (on) seal.description = describeSeal(seal);
      ondirty();
    }}
    ontext={(next) => { seal.description = next; ondirty(); }}
  />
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

  .hex {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hex input[type="color"] {
    width: 42px;
    height: 36px;
    padding: 2px;
    flex: none;
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .hex input:not([type="color"]) {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    text-transform: uppercase;
  }
</style>
