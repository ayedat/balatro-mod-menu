<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { rarityName, statLabel } from "./creatorLabels";
  import { onMount } from "svelte";
  import ArtEditor from "./ArtEditor.svelte";
  import BalatroText from "./BalatroText.svelte";
  import Icon from "./Icon.svelte";
  import JokerCard from "./JokerCard.svelte";
  import RuleBuilder from "./RuleBuilder.svelte";
  import {
    RARITIES,
    STAT_LABEL,
    TAG_HELP,
    defaultCounter,
    describeJoker,
    isVanillaRarity,
    jokerPreviewLines,
    rarityInfo,
    statsUsedByRules,
    syncStored,
    type FieldError,
  } from "./creator";
  import type { CustomJoker, CustomRarity, Rule } from "./types";

  interface Props {
    modId: string;
    index: number;
    joker: CustomJoker;
    rarities?: CustomRarity[];
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let {
    modId,
    index,
    joker,
    rarities = [],
    artUrl,
    fieldError,
    ondirty,
    onart,
    onsave,
    onrename,
    onremove,
    onback,
  }: Props = $props();

  let confirming = $state(false);

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `jokers[${index}].${suffix}` ? fieldError.message : null;
  }

  const nameError = $derived(err("name"));
  const keyError = $derived(err("key"));
  const costError = $derived(err("cost"));
  const rarityError = $derived(err("rarity"));
  const rulesError = $derived(err("rules"));
  const descriptionError = $derived(err("description"));
  const placeholderError = $derived(err("placeholder") ?? err("placeholder.bg") ?? err("placeholder.fg") ?? err("placeholder.glyph"));
  const storedError = $derived(err("stored") ?? err("stored.chips") ?? err("stored.mult") ?? err("stored.xmult") ?? err("stored.dollars"));
  const lines = $derived(jokerPreviewLines(joker));
  const counters = $derived(statsUsedByRules(joker.rules));
  const selectedRarity = $derived(rarityInfo(joker.rarity, rarities));

  onMount(() => {
    const missing = statsUsedByRules(joker.rules).some((stat) => joker.stored?.[stat] == null);
    if (!missing) return;
    syncStored(joker);
    if (joker.description_auto) joker.description = describeJoker(joker);
    ondirty();
  });

  function rarityValue(rarity: CustomJoker["rarity"]): string {
    return isVanillaRarity(rarity) ? `vanilla:${rarity}` : `custom:${rarity}`;
  }

  function touch() {
    syncStored(joker);
    if (joker.description_auto) joker.description = describeJoker(joker);
    ondirty();
  }

  function setRules(rules: Rule[]) {
    joker.rules = rules;
    touch();
  }

  function setAuto(on: boolean) {
    if (on) {
      joker.description_auto = true;
      joker.description = describeJoker(joker);
    } else {
      if (joker.description_auto) joker.description = describeJoker(joker);
      joker.description_auto = false;
    }
    ondirty();
  }
</script>

<div class="editor">
  <header class="sub-header">
    <button type="button" class="btn ghost sm" onclick={onback}>
      <Icon name="chevron-left" size={16} /> {t("cr.challenge.jokers")}
    </button>
    <h2>{joker.name || t("cr.challenge.joker")}</h2>
  </header>

  <div class="layout">
    <div class="preview">
      <JokerCard {joker} {artUrl} {rarities} />
    </div>

    <div class="form">
      <section class="section-card" aria-labelledby="basics-{index}">
        <h3 id="basics-{index}" class="section-title">{t("cr.blind.basics")}</h3>
        <div class="grid">
          <label class="field">
            <span class="field-label">{t("cr.blind.name")}</span>
            <input
              value={joker.name}
              aria-invalid={nameError ? true : undefined}
              aria-describedby={nameError ? `joker-name-error-${index}` : undefined}
              oninput={(e) => {
                joker.name = e.currentTarget.value;
                touch();
              }}
            />
            {#if nameError}<span class="field-error" id="joker-name-error-{index}" role="alert">{nameError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">{t("cr.blind.key")}</span>
            <input
              value={joker.key}
              spellcheck="false"
              autocapitalize="off"
              aria-invalid={keyError ? true : undefined}
              aria-describedby={keyError ? `joker-key-error-${index}` : "joker-key-hint"}
              oninput={(e) => {
                const next = e.currentTarget.value.toLowerCase();
                if (next !== joker.key) onrename(joker.key, next);
                joker.key = next;
                ondirty();
              }}
            />
            <span class="hint" id="joker-key-hint">{t("cr.joker.lowercaseLettersNumbersAndUnderscores")}</span>
            {#if keyError}<span class="field-error" id="joker-key-error-{index}" role="alert">{keyError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">{t("cr.joker.rarity")}</span>
            <span class="rarity-pick">
              <span class="swatch" style:background={selectedRarity.colour} aria-hidden="true"></span>
              <select
                value={rarityValue(joker.rarity)}
                aria-invalid={rarityError ? true : undefined}
                onchange={(e) => {
                  const raw = e.currentTarget.value;
                  if (raw.startsWith("vanilla:")) {
                    const n = Number(raw.slice("vanilla:".length));
                    if (n === 1 || n === 2 || n === 3 || n === 4) joker.rarity = n;
                  } else if (raw.startsWith("custom:")) {
                    joker.rarity = raw.slice("custom:".length);
                  }
                  touch();
                }}
              >
                {#each RARITIES as rarity (rarity.id)}
                  <option value="vanilla:{rarity.id}">{rarityName(rarity.id, rarity.label)}</option>
                {/each}
                {#each rarities as rarity (rarity.key)}
                  <option value="custom:{rarity.key}">{rarity.name}</option>
                {/each}
              </select>
            </span>
            {#if rarityError}<span class="field-error" role="alert">{rarityError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">{t("cr.consumable.cost")}</span>
            <input
              type="number"
              min="1"
              max="50"
              step="1"
              value={joker.cost}
              aria-invalid={costError ? true : undefined}
              aria-describedby={costError ? `joker-cost-error-${index}` : undefined}
              oninput={(e) => {
                const raw = e.currentTarget.value;
                const n = Number(raw);
                joker.cost = raw.trim() === "" || !Number.isFinite(n) ? 0 : n;
                touch();
              }}
            />
            {#if costError}<span class="field-error" id="joker-cost-error-{index}" role="alert">{costError}</span>{/if}
          </label>
        </div>
        <fieldset class="flags">
          <legend class="field-label">{t("cr.joker.compatibility")}</legend>
          <label><input type="checkbox" checked={joker.blueprint_compat} onchange={(e) => { joker.blueprint_compat = e.currentTarget.checked; ondirty(); }} /> {t("cr.joker.blueprint")}</label>
          <label><input type="checkbox" checked={joker.eternal_compat} onchange={(e) => { joker.eternal_compat = e.currentTarget.checked; ondirty(); }} /> {t("cr.challenge.eternal")}</label>
          <label><input type="checkbox" checked={joker.perishable_compat} onchange={(e) => { joker.perishable_compat = e.currentTarget.checked; ondirty(); }} /> {t("cr.joker.perishable")}</label>
        </fieldset>
      </section>

      <section class="section-card" aria-labelledby="art-{index}">
        <h3 id="art-{index}" class="section-title">{t("cr.blind.art")}</h3>
        {#if placeholderError}<p class="field-error" role="alert">{placeholderError}</p>{/if}
        <ArtEditor {modId} item={joker} {artUrl} {onart} {ondirty} {onsave} />
      </section>

      <section class="section-card" aria-labelledby="effects-{index}">
        <h3 id="effects-{index}" class="section-title">{t("cr.enhancement.effects")}</h3>
        {#if joker.rules.length === 0}
          <p class="banner warn">{t("cr.joker.thisJokerHasNoEffects")}</p>
        {/if}
        {#if rulesError}<p class="field-error" role="alert">{rulesError}</p>{/if}
        <RuleBuilder rules={joker.rules} onchange={setRules} />
        {#if counters.length}
          <fieldset class="counters">
            <legend class="field-label">{t("cr.joker.counters")}</legend>
            <p class="hint">{t("cr.joker.startingValueForEachCounter")}</p>
            {#if storedError}<p class="field-error" role="alert">{storedError}</p>{/if}
            <div class="grid">
              {#each counters as stat (stat)}
                <label class="field">
                  <span class="field-label">{t("cr.joker.startingStat", { stat: statLabel(stat) })}</span>
                  <input
                    type="number"
                    step={stat === "xmult" ? "0.05" : "1"}
                    aria-label={t("cr.joker.startingStat", { stat: statLabel(stat) })}
                    value={joker.stored[stat] ?? defaultCounter(stat)}
                    oninput={(e) => {
                      const n = Number(e.currentTarget.value);
                      joker.stored[stat] = Number.isFinite(n) ? n : defaultCounter(stat);
                      touch();
                    }}
                  />
                </label>
              {/each}
            </div>
          </fieldset>
        {/if}
      </section>

      <section class="section-card" aria-labelledby="desc-{index}">
        <div class="section-head">
          <h3 id="desc-{index}" class="section-title">{t("cr.consumable.description")}</h3>
          <label class="auto">
            <span>{t("cr.consumable.auto")}</span>
            <span class="switch">
              <input
                type="checkbox"
                checked={joker.description_auto}
                aria-label={t("cr.joker.generateTheDescriptionFromEffects")}
                onchange={(e) => setAuto(e.currentTarget.checked)}
              />
              <span></span>
            </span>
          </label>
        </div>
        {#if joker.description_auto}
          <div class="auto-box" aria-readonly="true">
            {#if lines.length === 0}
              <p class="hint">{t("cr.joker.addAnEffectAndThe")}</p>
            {:else}
              {#each lines as line, i (i)}
                <BalatroText text={line} block />
              {/each}
            {/if}
          </div>
        {:else}
          <label class="field">
            <span class="field-label">{t("cr.consumable.customTextOneLinePer")}</span>
            <textarea
              rows="5"
              value={joker.description.join("\n")}
              aria-invalid={descriptionError ? true : undefined}
              aria-describedby={descriptionError ? `joker-desc-error-${index}` : undefined}
              oninput={(e) => {
                joker.description = e.currentTarget.value.split("\n");
                ondirty();
              }}
            ></textarea>
            {#if descriptionError}<span class="field-error" id="joker-desc-error-{index}" role="alert">{descriptionError}</span>{/if}
          </label>
          <details class="cheat">
            <summary>{t("cr.consumable.colourTags")}</summary>
            <p class="hint">{t("cr.joker.1IsTheGameS")}</p>
            <ul>
              {#each TAG_HELP as item (item.tag)}
                <li>
                  <code>{item.tag}</code>
                  <BalatroText text={item.sample} />
                </li>
              {/each}
            </ul>
          </details>
        {/if}
      </section>

      {#if confirming}
        <div class="confirm" role="alertdialog" aria-label={t("cr.cardType.confirmRemovingName", { name: joker.name })}>
          <span>{joker.name ? t("cr.confirm.removeNamed", { name: joker.name }) : t("cr.confirm.removeThis")}</span>
          <div class="row">
            <button type="button" class="btn danger sm" onclick={onremove}>{t("cr.blind.remove")}</button>
            <button type="button" class="btn ghost sm" onclick={() => (confirming = false)}>{t("cr.cardType.cancel")}</button>
          </div>
        </div>
      {:else}
        <button type="button" class="btn danger" onclick={() => (confirming = true)}>
          <Icon name="trash" size={16} /> {t("cr.joker.removeJoker")}
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .sub-header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .sub-header h2 {
    margin: 0;
    font-size: 1.2rem;
    font-weight: 800;
  }

  .layout {
    display: grid;
    grid-template-columns: 220px minmax(0, 1fr);
    gap: var(--space-5);
    align-items: start;
  }

  .preview {
    position: sticky;
    top: 12px;
    display: flex;
    justify-content: center;
  }

  .form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    min-width: 0;
  }

  .section-card {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .section-head,
  .auto,
  .row,
  .flags {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .section-head {
    justify-content: space-between;
  }

  .auto {
    font-size: 0.84rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .flags,
  .counters {
    border: none;
    padding: 0;
    margin: 0;
    flex-wrap: wrap;
  }

  .counters {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: var(--space-3);
  }

  .rarity-pick {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .rarity-pick select {
    flex: 1;
    min-width: 0;
  }

  .swatch {
    width: 14px;
    height: 14px;
    border-radius: 99px;
    border: 1px solid var(--line-hi);
    flex: none;
  }

  .flags label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.78rem;
  }

  .field-error {
    color: var(--red-text);
    font-size: 0.78rem;
    font-weight: 700;
  }

  input[aria-invalid="true"],
  select[aria-invalid="true"],
  textarea[aria-invalid="true"] {
    border-color: var(--red);
  }

  .auto-box {
    padding: var(--space-3);
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
    font-size: 0.92rem;
  }

  textarea {
    width: 100%;
    resize: vertical;
    font-family: var(--font-mono);
    font-size: 0.86rem;
  }

  .cheat {
    font-size: 0.84rem;
  }

  .cheat ul {
    list-style: none;
    padding: 0;
    margin: 8px 0 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .cheat li {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: baseline;
  }

  .cheat code {
    font-family: var(--font-mono);
    font-size: 0.78rem;
    color: var(--text-2);
  }

  .confirm {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--red-soft);
    border: 1px solid var(--red-border);
    color: var(--red-text);
    font-weight: 700;
  }

  @media (max-width: 860px) {
    .layout,
    .grid {
      grid-template-columns: 1fr;
    }

    .preview {
      position: static;
    }
  }
</style>
