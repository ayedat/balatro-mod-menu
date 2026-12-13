<script lang="ts">
  import { i18n, t, tSplit } from "./i18n/index.svelte";
  import { weightText } from "./creatorLabels";
  import Icon from "./Icon.svelte";
  import { cssHex, jokersUsingRarity, readableInk, type FieldError } from "./creator";
  import type { CustomJoker, CustomRarity } from "./types";

  interface Props {
    index: number;
    rarity: CustomRarity;
    jokers: CustomJoker[];
    fieldError: FieldError | null;
    ondirty: () => void;
    onremove: () => void;
    onback: () => void;
  }

  let { index, rarity, jokers, fieldError, ondirty, onremove, onback }: Props = $props();

  let confirming = $state(false);
  const users = $derived(jokersUsingRarity({ jokers }, rarity.key));
  const ink = $derived(readableInk(rarity.badge_colour));

  function message(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `rarities[${index}].${suffix}` || fieldError.field === `rarities[${index}]`
      ? fieldError.message
      : null;
  }
  const keyHint = $derived(tSplit("cr.rarity.keyHint", "key"));
</script>

<div class="editor">
  <header class="sub-header">
    <button type="button" class="btn ghost sm" onclick={onback}>
      <Icon name="chevron-left" size={16} /> {t("cr.creatorMod.rarities")}
    </button>
    <h2>{rarity.name || t("cr.joker.rarity")}</h2>
  </header>

  <div class="layout">
    <div class="preview" aria-hidden="true">
      <span class="badge" style:background={cssHex(rarity.badge_colour)} style:color={ink}>{rarity.name || t("cr.joker.rarity")}</span>
    </div>
    <div class="form">
      <section class="section-card">
        <h3 class="section-title">{t("cr.joker.rarity")}</h3>
        <label class="field">
          <span class="field-label">{t("cr.blind.name")}</span>
          <input
            value={rarity.name}
            aria-invalid={message("name") ? true : undefined}
            oninput={(e) => {
              rarity.name = e.currentTarget.value;
              ondirty();
            }}
          />
          {#if message("name")}<span class="field-error" role="alert">{message("name")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">{t("cr.blind.colour")}</span>
          <span class="hex">
            <input
              type="color"
              aria-label={t("cr.rarity.rarityColour")}
              value={cssHex(rarity.badge_colour, "8A2BE2")}
              oninput={(e) => {
                rarity.badge_colour = e.currentTarget.value.slice(1).toUpperCase();
                ondirty();
              }}
            />
            <input
              value={rarity.badge_colour}
              maxlength="6"
              spellcheck="false"
              autocapitalize="characters"
              aria-label={t("cr.rarity.rarityColourHex")}
              oninput={(e) => {
                rarity.badge_colour = e.currentTarget.value.replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
                ondirty();
              }}
            />
          </span>
          {#if message("badge_colour")}<span class="field-error" role="alert">{message("badge_colour")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">{t("cr.rarity.howOftenItShows")}</span>
          <span class="slider">
            <span>{t("cr.rarity.veryRare")}</span>
            <input
              type="range"
              min="0.01"
              max="1"
              step="0.01"
              aria-valuetext={weightText(rarity.weight)}
              value={rarity.weight}
              oninput={(e) => {
                const n = Number(e.currentTarget.value);
                rarity.weight = Number.isFinite(n) ? n : 0.05;
                ondirty();
              }}
            />
            <span>{t("cr.rarity.common")}</span>
          </span>
          <span class="hint">{weightText(rarity.weight)} · {rarity.weight.toFixed(2)}</span>
          {#if message("weight")}<span class="field-error" role="alert">{message("weight")}</span>{/if}
        </label>
        <p class="hint">{keyHint[0]}<code>{rarity.key}</code>{keyHint[1]}</p>
      </section>

      {#if users.length}
        <p class="field-error" role="alert">
          {t("cr.rarity.usedBy", { names: i18n.list(users) })}
        </p>
      {:else if confirming}
        <div class="confirm" role="alertdialog" aria-label={t("cr.cardType.confirmRemovingName", { name: rarity.name })}>
          <span>{rarity.name ? t("cr.confirm.removeNamedShort", { name: rarity.name }) : t("cr.rarity.removeThisRarity")}</span>
          <div class="row">
            <button type="button" class="btn danger sm" onclick={onremove}>{t("cr.blind.remove")}</button>
            <button type="button" class="btn ghost sm" onclick={() => (confirming = false)}>{t("cr.cardType.cancel")}</button>
          </div>
        </div>
      {:else}
        <button type="button" class="btn danger" onclick={() => (confirming = true)}>
          <Icon name="trash" size={16} /> {t("cr.rarity.removeRarity")}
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
  .row,
  .hex,
  .slider {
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
    grid-template-columns: 180px minmax(0, 1fr);
    gap: var(--space-5);
    align-items: start;
  }

  .preview {
    display: flex;
    justify-content: center;
    padding-top: var(--space-4);
  }

  .badge {
    padding: 6px 12px;
    border-radius: var(--radius-pill);
    font-size: 0.84rem;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .form,
  .section-card,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .slider {
    gap: 10px;
  }

  .slider input {
    flex: 1;
  }

  .slider span,
  .hint {
    color: var(--muted);
    font-size: 0.8rem;
  }

  .hint {
    margin: 0;
  }

  .hint code {
    font-family: var(--font-mono);
    color: var(--text-2);
  }

  .field-error {
    margin: 0;
    color: var(--red-text);
    font-size: 0.8rem;
    font-weight: 700;
  }

  .hex input[type="color"] {
    width: 42px;
    height: 36px;
    padding: 2px;
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .hex input:not([type="color"]) {
    width: 8rem;
    font-family: var(--font-mono);
    text-transform: uppercase;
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

  @media (max-width: 720px) {
    .layout {
      grid-template-columns: 1fr;
    }
  }
</style>
