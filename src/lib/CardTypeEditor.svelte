<script lang="ts">
  import Icon from "./Icon.svelte";
  import { cardsUsingType, cssHex, readableInk, type FieldError } from "./creator";
  import type { CustomConsumable, CustomConsumableType } from "./types";

  interface Props {
    index: number;
    type: CustomConsumableType;
    cards: CustomConsumable[];
    fieldError: FieldError | null;
    ondirty: () => void;
    onremove: () => void;
    onback: () => void;
  }

  let { index, type, cards, fieldError, ondirty, onremove, onback }: Props = $props();

  let confirming = $state(false);
  const users = $derived(cardsUsingType({ consumables: cards }, type.key));
  const ink = $derived(readableInk(type.primary_colour));

  function message(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `consumable_types[${index}].${suffix}` || fieldError.field === `consumable_types[${index}]`
      ? fieldError.message
      : null;
  }

  function setHex(which: "primary_colour" | "secondary_colour", value: string) {
    type[which] = value.replace(/^#/, "").replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
    ondirty();
  }
</script>

<div class="editor">
  <header class="sub-header">
    <button type="button" class="btn ghost sm" onclick={onback}>
      <Icon name="chevron-left" size={16} /> Card types
    </button>
    <h2>{type.name || "Card type"}</h2>
  </header>

  <div class="layout">
    <div class="preview">
      <span
        class="badge"
        style:background={cssHex(type.primary_colour)}
        style:color={ink}
        style:box-shadow="inset 0 0 0 2px {cssHex(type.secondary_colour)}"
      >
        {type.name || "Type"}
      </span>
    </div>
    <div class="form">
      <section class="section-card">
        <h3 class="section-title">Card type</h3>
        <label class="field">
          <span class="field-label">Name</span>
          <input
            value={type.name}
            aria-invalid={message("name") ? true : undefined}
            oninput={(e) => {
              type.name = e.currentTarget.value;
              ondirty();
            }}
          />
          <span class="hint">This name is the badge on cards from the set.</span>
          {#if message("name")}<span class="field-error" role="alert">{message("name")}</span>{/if}
        </label>
        <div class="colours">
          <label class="field">
            <span class="field-label">Primary colour</span>
            <span class="hex">
              <input type="color" aria-label="Primary colour" value={cssHex(type.primary_colour)} oninput={(e) => setHex("primary_colour", e.currentTarget.value)} />
              <input
                value={type.primary_colour}
                maxlength="6"
                spellcheck="false"
                aria-label="Primary colour hex"
                oninput={(e) => setHex("primary_colour", e.currentTarget.value)}
              />
            </span>
            {#if message("primary_colour")}<span class="field-error" role="alert">{message("primary_colour")}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">Secondary colour</span>
            <span class="hex">
              <input type="color" aria-label="Secondary colour" value={cssHex(type.secondary_colour)} oninput={(e) => setHex("secondary_colour", e.currentTarget.value)} />
              <input
                value={type.secondary_colour}
                maxlength="6"
                spellcheck="false"
                aria-label="Secondary colour hex"
                oninput={(e) => setHex("secondary_colour", e.currentTarget.value)}
              />
            </span>
            {#if message("secondary_colour")}<span class="field-error" role="alert">{message("secondary_colour")}</span>{/if}
          </label>
        </div>
        <label class="field">
          <span class="field-label">Shop rate</span>
          <span class="slider">
            <input
              type="range"
              min="0"
              max="10"
              step="1"
              aria-valuetext={String(type.shop_rate)}
              value={type.shop_rate}
              oninput={(e) => {
                const n = Number(e.currentTarget.value);
                type.shop_rate = Number.isFinite(n) ? n : 0;
                ondirty();
              }}
            />
            <span>{type.shop_rate}</span>
          </span>
          <span class="hint">0 keeps it out of the shop. 4 is a typical rate.</span>
          {#if message("shop_rate")}<span class="field-error" role="alert">{message("shop_rate")}</span>{/if}
        </label>
        <p class="hint">Key <code>{type.key}</code></p>
      </section>

      {#if users.length}
        <p class="field-error" role="alert">
          Used by {users.join(", ")}. Move those cards to another set before deleting this type.
        </p>
      {:else if confirming}
        <div class="confirm" role="alertdialog" aria-label="Confirm removing {type.name}">
          <span>Remove {type.name || "this card type"}?</span>
          <div class="row">
            <button type="button" class="btn danger sm" onclick={onremove}>Remove</button>
            <button type="button" class="btn ghost sm" onclick={() => (confirming = false)}>Cancel</button>
          </div>
        </div>
      {:else}
        <button type="button" class="btn danger" onclick={() => (confirming = true)}>
          <Icon name="trash" size={16} /> Remove card type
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

  .colours {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .slider input {
    flex: 1;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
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
    .layout,
    .colours {
      grid-template-columns: 1fr;
    }
  }
</style>
