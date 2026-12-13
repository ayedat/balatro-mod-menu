<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel } from "./creatorLabels";
  import ArtEditor from "./ArtEditor.svelte";
  import BoosterCard from "./BoosterCard.svelte";
  import DescriptionField from "./DescriptionField.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import { BOOSTER_SET_CHOICES, artSize, boosterPreviewLines, cssHex, describeBooster, type FieldError } from "./creator";
  import type { Booster, CreatorMod } from "./types";

  interface Props {
    mod: CreatorMod;
    modId: string;
    index: number;
    booster: Booster;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { mod, modId, index, booster, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  const size = artSize("booster");
  const lines = $derived(boosterPreviewLines(booster, mod));
  const sets = $derived([
    ...BOOSTER_SET_CHOICES.map((item) => ({ id: item.id, label: listLabel("packSet", item) })),
    ...(mod.consumable_types ?? []).map((type) => ({ id: type.key, label: type.name })),
  ]);

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `boosters[${index}].${suffix}` || fieldError.field.startsWith(`boosters[${index}].${suffix}`) ? fieldError.message : null;
  }

  function touch() {
    if (booster.description_auto) booster.description = describeBooster(booster, mod);
    ondirty();
  }

  function setHex(raw: string) {
    booster.colour = raw.replace(/^#/, "").replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
    touch();
  }
</script>

<EditorFrame title={booster.name || t("cr.kind.pack")} backLabel={t("cr.creatorMod.boosters")} {onback} {onremove}>
  {#snippet preview()}
    <BoosterCard {booster} {mod} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={booster.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { booster.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={booster.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== booster.key) onrename(booster.key, next);
            booster.key = next;
            ondirty();
          }}
        />
        <span class="hint">{t("cr.blind.uniqueAcrossThisModS")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.booster.cost0To20")}</span>
        <input type="number" min="0" max="20" step="1" value={booster.cost} oninput={(e) => { booster.cost = Math.round(Number(e.currentTarget.value) || 0); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.booster.weight0To5")}</span>
        <input type="number" min="0" max="5" step="0.1" value={booster.weight} oninput={(e) => { booster.weight = Number(e.currentTarget.value) || 0; touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.booster.cardsInThePack2")}</span>
        <input
          type="number"
          min="2"
          max="6"
          step="1"
          value={booster.size}
          oninput={(e) => {
            booster.size = Math.round(Number(e.currentTarget.value) || 2);
            if (booster.choose > booster.size) booster.choose = booster.size;
            touch();
          }}
        />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.booster.choose")}</span>
        <input type="number" min="1" max={booster.size} step="1" value={booster.choose} oninput={(e) => { booster.choose = Math.round(Number(e.currentTarget.value) || 1); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.booster.contains")}</span>
        <select
          value={booster.contents.set}
          onchange={(e) => {
            booster.contents.set = e.currentTarget.value;
            if (booster.contents.set === "Playing") booster.contents.only_mod = false;
            if (booster.contents.set === "Tarot" || booster.contents.set === "Spectral") booster.draw_hand = true;
            touch();
          }}
        >
          {#each sets as set (set.id)}
            <option value={set.id}>{set.label}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span class="field-label">{t("cr.booster.packColour")}</span>
        <span class="hex">
          <input type="color" aria-label={t("cr.booster.packColour")} value={cssHex(booster.colour, "7A4E9A")} oninput={(e) => setHex(e.currentTarget.value)} />
          <input value={booster.colour} maxlength="6" spellcheck="false" aria-label={t("cr.booster.packColourHex")} oninput={(e) => setHex(e.currentTarget.value)} />
        </span>
      </label>
      <label class="check">
        <input
          type="checkbox"
          checked={booster.contents.only_mod}
          disabled={booster.contents.set === "Playing"}
          onchange={(e) => { booster.contents.only_mod = e.currentTarget.checked; touch(); }}
        />
        {t("cr.booster.onlyThisModSCards")}
      </label>
      <label class="check">
        <input type="checkbox" checked={booster.draw_hand} onchange={(e) => { booster.draw_hand = e.currentTarget.checked; touch(); }} />
        {t("cr.booster.showTheHandWhileThe")}
      </label>
    </div>
    {#if booster.contents.set === "Playing"}
      <p class="hint">{t("cr.booster.playingCardsArenTItems")}</p>
    {/if}
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.art")}</h3>
    <p class="hint">{t("cr.booster.packSpritePxPy", { px: size.px, py: size.py })}</p>
    <ArtEditor {modId} item={booster} {artUrl} px={size.px} py={size.py} {onart} {ondirty} {onsave} />
  </section>

  <DescriptionField
    auto={booster.description_auto}
    {lines}
    description={booster.description}
    error={err("description")}
    emptyHint={t("cr.booster.thePackTextUses1")}
    onauto={(on) => {
      booster.description_auto = on;
      if (on) booster.description = describeBooster(booster, mod);
      ondirty();
    }}
    ontext={(next) => { booster.description = next; ondirty(); }}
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

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
  }
</style>
