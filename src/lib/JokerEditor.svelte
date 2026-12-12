<script lang="ts">
  import ArtEditor from "./ArtEditor.svelte";
  import BalatroText from "./BalatroText.svelte";
  import Icon from "./Icon.svelte";
  import JokerCard from "./JokerCard.svelte";
  import RuleBuilder from "./RuleBuilder.svelte";
  import { RARITIES, TAG_HELP, describeJoker, type FieldError } from "./creator";
  import type { CustomJoker, Rule } from "./types";

  interface Props {
    modId: string;
    index: number;
    joker: CustomJoker;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let {
    modId,
    index,
    joker,
    artUrl,
    fieldError,
    ondirty,
    onart,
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
  const lines = $derived(joker.description_auto ? describeJoker(joker) : joker.description);

  function touch() {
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
      <Icon name="chevron-left" size={16} /> Jokers
    </button>
    <h2>{joker.name || "Joker"}</h2>
  </header>

  <div class="layout">
    <div class="preview">
      <JokerCard {joker} {artUrl} />
    </div>

    <div class="form">
      <section class="section-card" aria-labelledby="basics-{index}">
        <h3 id="basics-{index}" class="section-title">Basics</h3>
        <div class="grid">
          <label class="field">
            <span class="field-label">Name</span>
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
            <span class="field-label">Key</span>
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
            <span class="hint" id="joker-key-hint">Lowercase letters, numbers, and underscores. Set when the joker is created.</span>
            {#if keyError}<span class="field-error" id="joker-key-error-{index}" role="alert">{keyError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">Rarity</span>
            <select
              value={joker.rarity}
              aria-invalid={rarityError ? true : undefined}
              onchange={(e) => {
                const n = Number(e.currentTarget.value);
                if (n === 1 || n === 2 || n === 3 || n === 4) joker.rarity = n;
                touch();
              }}
            >
              {#each RARITIES as rarity (rarity.id)}
                <option value={rarity.id}>{rarity.label}</option>
              {/each}
            </select>
            {#if rarityError}<span class="field-error" role="alert">{rarityError}</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">Cost</span>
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
          <legend class="field-label">Compatibility</legend>
          <label><input type="checkbox" checked={joker.blueprint_compat} onchange={(e) => { joker.blueprint_compat = e.currentTarget.checked; ondirty(); }} /> Blueprint</label>
          <label><input type="checkbox" checked={joker.eternal_compat} onchange={(e) => { joker.eternal_compat = e.currentTarget.checked; ondirty(); }} /> Eternal</label>
          <label><input type="checkbox" checked={joker.perishable_compat} onchange={(e) => { joker.perishable_compat = e.currentTarget.checked; ondirty(); }} /> Perishable</label>
        </fieldset>
      </section>

      <section class="section-card" aria-labelledby="art-{index}">
        <h3 id="art-{index}" class="section-title">Art</h3>
        {#if placeholderError}<p class="field-error" role="alert">{placeholderError}</p>{/if}
        <ArtEditor {modId} {joker} {artUrl} {onart} {ondirty} />
      </section>

      <section class="section-card" aria-labelledby="effects-{index}">
        <h3 id="effects-{index}" class="section-title">Effects</h3>
        {#if joker.rules.length === 0}
          <p class="banner warn">This joker has no effects, so it won't do anything in a run.</p>
        {/if}
        {#if rulesError}<p class="field-error" role="alert">{rulesError}</p>{/if}
        <RuleBuilder rules={joker.rules} onchange={setRules} />
      </section>

      <section class="section-card" aria-labelledby="desc-{index}">
        <div class="section-head">
          <h3 id="desc-{index}" class="section-title">Description</h3>
          <label class="auto">
            <span>Auto</span>
            <span class="switch">
              <input
                type="checkbox"
                checked={joker.description_auto}
                aria-label="Generate the description from effects"
                onchange={(e) => setAuto(e.currentTarget.checked)}
              />
              <span></span>
            </span>
          </label>
        </div>
        {#if joker.description_auto}
          <div class="auto-box" aria-readonly="true">
            {#if lines.length === 0}
              <p class="hint">Add an effect and the description will show up here.</p>
            {:else}
              {#each lines as line, i (i)}
                <BalatroText text={line} block />
              {/each}
            {/if}
          </div>
        {:else}
          <label class="field">
            <span class="field-label">Custom text, one line per line</span>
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
            <summary>Colour tags</summary>
            <p class="hint">#1# is the game's probability. #2#, #3#, and so on are the odds of each chance, in order.</p>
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
        <div class="confirm" role="alertdialog" aria-label="Confirm removing {joker.name}">
          <span>Remove {joker.name || "this joker"} from the mod?</span>
          <div class="row">
            <button type="button" class="btn danger sm" onclick={onremove}>Remove</button>
            <button type="button" class="btn ghost sm" onclick={() => (confirming = false)}>Cancel</button>
          </div>
        </div>
      {:else}
        <button type="button" class="btn danger" onclick={() => (confirming = true)}>
          <Icon name="trash" size={16} /> Remove joker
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

  .flags {
    border: none;
    padding: 0;
    margin: 0;
    flex-wrap: wrap;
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
