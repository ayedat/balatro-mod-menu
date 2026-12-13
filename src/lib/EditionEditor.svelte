<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel } from "./creatorLabels";
  import DescriptionField from "./DescriptionField.svelte";
  import EditionCard from "./EditionCard.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import { EDITION_LOOKS, describeEdition, type FieldError } from "./creator";
  import type { Edition, EditionLook } from "./types";

  interface Props {
    index: number;
    edition: Edition;
    fieldError: FieldError | null;
    ondirty: () => void;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { index, edition, fieldError, ondirty, onrename, onremove, onback }: Props = $props();
  const lines = $derived(describeEdition(edition));

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `editions[${index}].${suffix}` || fieldError.field.startsWith(`editions[${index}].${suffix}`) ? fieldError.message : null;
  }

  function touch() {
    if (edition.description_auto) edition.description = describeEdition(edition);
    ondirty();
  }
</script>

<EditorFrame title={edition.name || t("cr.kind.edition")} backLabel={t("cr.creatorMod.editions")} {onback} {onremove}>
  {#snippet preview()}
    <EditionCard {edition} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <p class="hint">{t("cr.edition.editionsDonTHaveTheir")}</p>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={edition.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { edition.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={edition.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== edition.key) onrename(edition.key, next);
            edition.key = next;
            ondirty();
          }}
        />
        <span class="hint">{t("cr.blind.uniqueAcrossThisModS")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.edition.look")}</span>
        <select value={edition.look} onchange={(e) => { edition.look = e.currentTarget.value as EditionLook; touch(); }}>
          {#each EDITION_LOOKS as look (look.id)}
            <option value={look.id}>{listLabel("editionLook", look)}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span class="field-label">{t("cr.edition.extraCost0To20")}</span>
        <input type="number" min="0" max="20" step="1" value={edition.extra_cost} oninput={(e) => { edition.extra_cost = Math.round(Number(e.currentTarget.value) || 0); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.edition.weight0To100")}</span>
        <input type="number" min="0" max="100" step="0.1" value={edition.weight} oninput={(e) => { edition.weight = Number(e.currentTarget.value) || 0; touch(); }} />
      </label>
      <label class="check">
        <input type="checkbox" checked={edition.in_shop} onchange={(e) => { edition.in_shop = e.currentTarget.checked; touch(); }} />
        {t("cr.edition.canAppearInTheShop")}
      </label>
      <label class="check">
        <input type="checkbox" checked={edition.extra_slot} onchange={(e) => { edition.extra_slot = e.currentTarget.checked; touch(); }} />
        {t("cr.edition.1JokerOrConsumableSlot")}
      </label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.edition.whenTheCardScores")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.edition.chips")}</span>
        <input type="number" step="1" value={edition.chips} oninput={(e) => { edition.chips = Math.round(Number(e.currentTarget.value) || 0); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.edition.mult")}</span>
        <input type="number" step="1" value={edition.mult} oninput={(e) => { edition.mult = Math.round(Number(e.currentTarget.value) || 0); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.edition.xMult")}</span>
        <input type="number" min="0.1" step="0.1" value={edition.xmult} oninput={(e) => { edition.xmult = Number(e.currentTarget.value) || 1; touch(); }} />
        <span class="hint">{t("cr.edition.1MeansNoXMult")}</span>
      </label>
    </div>
  </section>

  <DescriptionField
    auto={edition.description_auto}
    {lines}
    description={edition.description}
    error={err("description")}
    emptyHint={t("cr.edition.setALookOrA")}
    onauto={(on) => {
      edition.description_auto = on;
      if (on) edition.description = describeEdition(edition);
      ondirty();
    }}
    ontext={(next) => { edition.description = next; ondirty(); }}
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

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
  }
</style>
