<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import ArtEditor from "./ArtEditor.svelte";
  import DescriptionField from "./DescriptionField.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import EffectList from "./EffectList.svelte";
  import EnhancementCard from "./EnhancementCard.svelte";
  import { artSize, describeEnhancement, enhancementPreviewLines, type FieldError } from "./creator";
  import type { Enhancement } from "./types";

  interface Props {
    modId: string;
    index: number;
    card: Enhancement;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { modId, index, card, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  const size = artSize("enhancement");
  const lines = $derived(enhancementPreviewLines(card));

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `enhancements[${index}].${suffix}` || fieldError.field.startsWith(`enhancements[${index}].${suffix}`) ? fieldError.message : null;
  }

  function touch() {
    if (card.description_auto) card.description = describeEnhancement(card);
    ondirty();
  }
</script>

<EditorFrame title={card.name || t("cr.kind.enhancement")} backLabel={t("cr.creatorMod.enhancements")} {onback} {onremove}>
  {#snippet preview()}
    <EnhancementCard {card} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={card.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { card.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={card.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== card.key) onrename(card.key, next);
            card.key = next;
            ondirty();
          }}
        />
        <span class="hint">{t("cr.blind.uniqueAcrossThisModS")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.enhancement.shopWeight0To10")}</span>
        <input type="number" min="0" max="10" step="0.1" value={card.weight} oninput={(e) => { card.weight = Number(e.currentTarget.value) || 0; touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.enhancement.destroyed1InNBlank")}</span>
        <input
          type="number"
          min="2"
          max="1000"
          step="1"
          placeholder={t("cr.enhancement.never")}
          value={card.destroy_chance ?? ""}
          oninput={(e) => {
            const raw = e.currentTarget.value.trim();
            card.destroy_chance = raw === "" ? null : Math.round(Number(raw) || 0);
            touch();
          }}
        />
      </label>
    </div>
    <div class="checks">
      <label><input type="checkbox" checked={card.replace_base} onchange={(e) => { card.replace_base = e.currentTarget.checked; touch(); }} /> {t("cr.enhancement.replaceTheBaseCard")}</label>
      <label><input type="checkbox" checked={card.no_rank} onchange={(e) => { card.no_rank = e.currentTarget.checked; touch(); }} /> {t("cr.enhancement.noRank")}</label>
      <label><input type="checkbox" checked={card.no_suit} onchange={(e) => { card.no_suit = e.currentTarget.checked; touch(); }} /> {t("cr.enhancement.noSuit")}</label>
      <label><input type="checkbox" checked={card.always_scores} onchange={(e) => { card.always_scores = e.currentTarget.checked; touch(); }} /> {t("cr.enhancement.alwaysScores")}</label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.art")}</h3>
    <p class="hint">{t("cr.enhancement.drawnOverThePlayingCard", { px: size.px, py: size.py })}</p>
    <ArtEditor {modId} item={card} {artUrl} px={size.px} py={size.py} {onart} {ondirty} {onsave} />
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.enhancement.effects")}</h3>
    <EffectList label={t("cr.enhancement.whenThisCardScores")} effects={card.scored} allowed={["chips", "mult", "xmult", "dollars"]} onchange={(effects) => { card.scored = effects; touch(); }} />
    <EffectList label={t("cr.enhancement.whileHeldInHand")} effects={card.held} allowed={["mult", "xmult", "dollars"]} onchange={(effects) => { card.held = effects; touch(); }} />
    <p class="hint">{t("cr.enhancement.heldDollarsArePaidAt")}</p>
  </section>

  <DescriptionField
    auto={card.description_auto}
    {lines}
    description={card.description}
    error={err("description")}
    emptyHint={t("cr.joker.addAnEffectAndThe")}
    onauto={(on) => {
      card.description_auto = on;
      if (on) card.description = describeEnhancement(card);
      ondirty();
    }}
    ontext={(next) => { card.description = next; ondirty(); }}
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

  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
  }

  .checks label {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 700;
  }
</style>
