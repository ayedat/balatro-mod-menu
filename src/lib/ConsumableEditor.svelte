<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { setLabel } from "./creatorLabels";
  import ActionBuilder from "./ActionBuilder.svelte";
  import ArtEditor from "./ArtEditor.svelte";
  import BalatroText from "./BalatroText.svelte";
  import ConsumableCard from "./ConsumableCard.svelte";
  import Icon from "./Icon.svelte";
  import { TAG_HELP, VANILLA_SETS, actionNeedsSelection, describeConsumable, type FieldError } from "./creator";
  import type { Action, CreatorMod, CustomConsumable, CustomConsumableType } from "./types";

  interface Props {
    mod: CreatorMod;
    modId: string;
    index: number;
    card: CustomConsumable;
    types: CustomConsumableType[];
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { mod, modId, index, card, types, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();

  let confirming = $state(false);
  const lines = $derived(card.description_auto ? describeConsumable(card, mod) : card.description);

  function err(suffix: string): string | null {
    if (!fieldError?.field.startsWith(`consumables[${index}]`)) return null;
    if (suffix === "") return fieldError.message;
    return fieldError.field === `consumables[${index}].${suffix}` || fieldError.field.startsWith(`consumables[${index}].${suffix}`)
      ? fieldError.message
      : null;
  }

  const nameError = $derived(err("name"));
  const keyError = $derived(err("key"));
  const setError = $derived(err("set"));
  const costError = $derived(err("cost"));
  const selectError = $derived(err("select"));
  const actionsError = $derived(err("actions"));
  const descriptionError = $derived(err("description"));
  const placeholderError = $derived(err("placeholder"));
  const selectionBlocked = $derived(card.select.max < 1 && card.actions.some((action) => actionNeedsSelection(action)));

  function touch() {
    if (card.description_auto) card.description = describeConsumable(card, mod);
    ondirty();
  }

  function clampSelect(min: number, max: number) {
    const nextMax = Math.min(5, Math.max(0, Math.round(max)));
    const nextMin = Math.min(nextMax, Math.min(5, Math.max(0, Math.round(min))));
    card.select = { min: nextMin, max: nextMax };
  }

  function setActions(actions: Action[]) {
    card.actions = actions;
    if (actions.some((action) => actionNeedsSelection(action))) {
      if (card.select.max < 1) card.select.max = 1;
      if (card.select.min < 1) card.select.min = 1;
      if (card.select.min > card.select.max) card.select.min = card.select.max;
    }
    touch();
  }

  function setAuto(on: boolean) {
    if (on) {
      card.description_auto = true;
      card.description = describeConsumable(card, mod);
    } else {
      if (card.description_auto) card.description = describeConsumable(card, mod);
      card.description_auto = false;
    }
    ondirty();
  }
</script>

<div class="editor">
  <header class="sub-header">
    <button type="button" class="btn ghost sm" onclick={onback}>
      <Icon name="chevron-left" size={16} /> {t("cr.consumable.cards")}
    </button>
    <h2>{card.name || t("cr.kind.card")}</h2>
  </header>

  <div class="layout">
    <div class="preview">
      <ConsumableCard {card} {mod} {types} {artUrl} />
    </div>
    <div class="form">
      <section class="section-card" aria-labelledby="card-basics-{index}">
        <h3 id="card-basics-{index}" class="section-title">{t("cr.blind.basics")}</h3>
        <div class="grid">
          <label class="field">
            <span class="field-label">{t("cr.blind.name")}</span>
            <input
              value={card.name}
              aria-invalid={nameError ? true : undefined}
              oninput={(e) => {
                card.name = e.currentTarget.value;
                touch();
              }}
            />
            {#if nameError}<span class="field-error" role="alert">{nameError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">{t("cr.blind.key")}</span>
            <input
              value={card.key}
              spellcheck="false"
              autocapitalize="off"
              aria-invalid={keyError ? true : undefined}
              aria-describedby="card-key-hint"
              oninput={(e) => {
                const next = e.currentTarget.value.toLowerCase();
                if (next !== card.key) onrename(card.key, next);
                card.key = next;
                ondirty();
              }}
            />
            <span class="hint" id="card-key-hint">{t("cr.blind.uniqueAcrossThisModS")}</span>
            {#if keyError}<span class="field-error" role="alert">{keyError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">{t("cr.consumable.set")}</span>
            <select
              value={card.set}
              aria-invalid={setError ? true : undefined}
              onchange={(e) => {
                card.set = e.currentTarget.value;
                touch();
              }}
            >
              {#each VANILLA_SETS as set (set.id)}
                <option value={set.id}>{setLabel(set.id)}</option>
              {/each}
              {#each types as type (type.key)}
                <option value={type.key}>{type.name}</option>
              {/each}
            </select>
            {#if setError}<span class="field-error" role="alert">{setError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">{t("cr.consumable.cost")}</span>
            <input
              type="number"
              min="1"
              max="20"
              step="1"
              value={card.cost}
              aria-invalid={costError ? true : undefined}
              oninput={(e) => {
                const raw = e.currentTarget.value;
                const n = Number(raw);
                card.cost = raw.trim() === "" || !Number.isFinite(n) ? 0 : n;
                touch();
              }}
            />
            {#if costError}<span class="field-error" role="alert">{costError}</span>{/if}
          </label>
        </div>
      </section>

      <section class="section-card" aria-labelledby="card-art-{index}">
        <h3 id="card-art-{index}" class="section-title">{t("cr.blind.art")}</h3>
        {#if placeholderError}<p class="field-error" role="alert">{placeholderError}</p>{/if}
        <ArtEditor {modId} item={card} {artUrl} {onart} {ondirty} {onsave} />
      </section>

      <section class="section-card" aria-labelledby="card-select-{index}">
        <h3 id="card-select-{index}" class="section-title">{t("cr.consumable.selection")}</h3>
        <div class="between">
          <span class="field-label">{t("cr.consumable.selectBetween")}</span>
          <input
            class="tiny"
            type="number"
            min="0"
            max="5"
            step="1"
            aria-label={t("cr.consumable.minimumCardsToSelect")}
            value={card.select.min}
            oninput={(e) => {
              clampSelect(Number(e.currentTarget.value), card.select.max);
              touch();
            }}
          />
          <span class="field-label">{t("cr.consumable.and")}</span>
          <input
            class="tiny"
            type="number"
            min="0"
            max="5"
            step="1"
            aria-label={t("cr.consumable.maximumCardsToSelect")}
            value={card.select.max}
            oninput={(e) => {
              clampSelect(card.select.min, Number(e.currentTarget.value));
              touch();
            }}
          />
          <span class="field-label">{t("cr.consumable.cards2")}</span>
        </div>
        <p class="hint">{t("cr.consumable.0And0MeansThe")}</p>
        {#if selectError}<p class="field-error" role="alert">{selectError}</p>{/if}
        {#if selectionBlocked}<p class="field-error" role="alert">{t("cr.consumable.someActionsNeedASelection")}</p>{/if}
      </section>

      <section class="section-card" aria-labelledby="card-actions-{index}">
        <h3 id="card-actions-{index}" class="section-title">{t("cr.consumable.actions")}</h3>
        {#if actionsError}<p class="field-error" role="alert">{actionsError}</p>{/if}
        <ActionBuilder actions={card.actions} selectMax={card.select.max} {types} {mod} onchange={setActions} />
      </section>

      <section class="section-card" aria-labelledby="card-desc-{index}">
        <div class="section-head">
          <h3 id="card-desc-{index}" class="section-title">{t("cr.consumable.description")}</h3>
          <label class="auto">
            <span>{t("cr.consumable.auto")}</span>
            <span class="switch">
              <input
                type="checkbox"
                checked={card.description_auto}
                aria-label={t("cr.consumable.generateTheDescriptionFromActions")}
                onchange={(e) => setAuto(e.currentTarget.checked)}
              />
              <span></span>
            </span>
          </label>
        </div>
        {#if card.description_auto}
          <div class="auto-box">
            {#if lines.length === 0}
              <p class="hint">{t("cr.consumable.addAnActionAndThe")}</p>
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
              value={card.description.join("\n")}
              aria-invalid={descriptionError ? true : undefined}
              oninput={(e) => {
                card.description = e.currentTarget.value.split("\n");
                ondirty();
              }}
            ></textarea>
            {#if descriptionError}<span class="field-error" role="alert">{descriptionError}</span>{/if}
          </label>
          <details class="cheat">
            <summary>{t("cr.consumable.colourTags")}</summary>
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
        <div class="confirm" role="alertdialog" aria-label={t("cr.cardType.confirmRemovingName", { name: card.name })}>
          <span>{card.name ? t("cr.confirm.removeNamed", { name: card.name }) : t("cr.confirm.removeThis")}</span>
          <div class="row">
            <button type="button" class="btn danger sm" onclick={onremove}>{t("cr.blind.remove")}</button>
            <button type="button" class="btn ghost sm" onclick={() => (confirming = false)}>{t("cr.cardType.cancel")}</button>
          </div>
        </div>
      {:else}
        <button type="button" class="btn danger" onclick={() => (confirming = true)}>
          <Icon name="trash" size={16} /> {t("cr.consumable.removeCard")}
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

  .sub-header,
  .section-head,
  .auto,
  .row,
  .between {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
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

  .form,
  .section-card,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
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

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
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

  .tiny {
    width: 4.5rem;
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
