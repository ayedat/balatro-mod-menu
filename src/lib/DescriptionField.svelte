<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import BalatroText from "./BalatroText.svelte";

  interface Props {
    auto: boolean;
    lines: string[];
    description: string[];
    error?: string | null;
    emptyHint: string;
    onauto: (on: boolean) => void;
    ontext: (lines: string[]) => void;
  }

  let { auto, lines, description, error = null, emptyHint, onauto, ontext }: Props = $props();
</script>

<section class="section-card" aria-labelledby="desc-field">
  <div class="section-head">
    <h3 id="desc-field" class="section-title">{t("cr.consumable.description")}</h3>
    <label class="auto">
      <span>{t("cr.consumable.auto")}</span>
      <span class="switch">
        <input type="checkbox" checked={auto} aria-label={t("cr.description.generateTheDescription")} onchange={(e) => onauto(e.currentTarget.checked)} />
        <span></span>
      </span>
    </label>
  </div>
  {#if auto}
    <div class="auto-box">
      {#if lines.length === 0}
        <p class="hint">{emptyHint}</p>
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
        value={description.join("\n")}
        aria-invalid={error ? true : undefined}
        oninput={(e) => ontext(e.currentTarget.value.split("\n"))}
      ></textarea>
      {#if error}<span class="field-error" role="alert">{error}</span>{/if}
    </label>
  {/if}
</section>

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

  .section-head,
  .auto {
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

  .field-error {
    color: var(--red-text);
    font-size: 0.78rem;
    font-weight: 700;
  }
</style>
