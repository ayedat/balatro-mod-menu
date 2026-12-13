<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    title: string;
    backLabel: string;
    onback: () => void;
    onremove: () => void;
    preview: Snippet;
    children: Snippet;
  }

  let { title, backLabel, onback, onremove, preview, children }: Props = $props();
  let confirming = $state(false);
</script>

<div class="editor">
  <header class="sub-header">
    <button type="button" class="btn ghost sm" onclick={onback}>
      <Icon name="chevron-left" size={16} />
      {backLabel}
    </button>
    <h2>{title || backLabel}</h2>
  </header>
  <div class="layout">
    <div class="preview">
      {@render preview()}
    </div>
    <div class="form">
      {@render children()}
      {#if confirming}
        <div class="confirm" role="alertdialog" aria-label={t("cr.editor.confirmRemovingTitle", { title })}>
          <span>{title ? t("cr.confirm.removeNamed", { name: title }) : t("cr.confirm.removeThis")}</span>
          <div class="row">
            <button type="button" class="btn danger sm" onclick={onremove}>{t("cr.blind.remove")}</button>
            <button type="button" class="btn ghost sm" onclick={() => (confirming = false)}>{t("cr.cardType.cancel")}</button>
          </div>
        </div>
      {:else}
        <button type="button" class="btn danger" onclick={() => (confirming = true)}>
          <Icon name="trash" size={16} /> {t("cr.blind.remove")}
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
  .row {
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
    grid-template-columns: 240px minmax(0, 1fr);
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
    .layout {
      grid-template-columns: 1fr;
    }

    .preview {
      position: static;
    }
  }
</style>
