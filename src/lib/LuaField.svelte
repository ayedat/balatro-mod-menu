<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // One setting from a mod's config. Tables nest; plain values get a control.
  import Icon from "./Icon.svelte";
  import LuaField from "./LuaField.svelte";
  import type { Lua } from "./types";

  let {
    value = $bindable(),
    label,
    depth = 0,
    path = "cfg",
  }: {
    value: Lua;
    label: string;
    depth?: number;
    path?: string;
  } = $props();

  const pretty = (s: string) => s.replace(/_/g, " ");
  const fieldId = $derived(`lua-${path.replace(/[^a-zA-Z0-9_-]/g, "_")}`);
</script>

{#if value.type === "table"}
  {#if depth === 0 && !label}
    <div class="root-fields">
      {#each value.value as entry, i (i)}
        <LuaField
          bind:value={entry.value}
          label={entry.key == null ? `#${i + 1}` : String(entry.key)}
          depth={depth + 1}
          path={`${path}.${entry.key ?? i}`}
        />
      {/each}
    </div>
  {:else if depth >= 2}
    <details class="nested-details" style="--d: {Math.min(depth, 5)}">
      <summary class="nested-summary">
        <span class="caret" aria-hidden="true"><Icon name="chevron-right" size={14} /></span>
        <span class="group-title">{pretty(label)}</span>
        <span class="pill count">{value.value.length}</span>
      </summary>
      <div class="nested-body" role="group" aria-label={pretty(label)}>
        {#if value.value.length === 0}
          <p class="empty-group muted">{t("config.emptyGroup")}</p>
        {:else}
          {#each value.value as entry, i (i)}
            <LuaField
              bind:value={entry.value}
              label={entry.key == null ? `#${i + 1}` : String(entry.key)}
              depth={depth + 1}
              path={`${path}.${entry.key ?? i}`}
            />
          {/each}
        {/if}
      </div>
    </details>
  {:else}
    <fieldset class="group" style="--d: {depth}">
      {#if label}
        <legend>
          <span>{pretty(label)}</span>
          <span class="pill count">{value.value.length}</span>
        </legend>
      {/if}
      {#if value.value.length === 0}
        <p class="empty-group muted">{t("config.emptyGroup")}</p>
      {:else}
        {#each value.value as entry, i (i)}
          <LuaField
            bind:value={entry.value}
            label={entry.key == null ? `#${i + 1}` : String(entry.key)}
            depth={depth + 1}
            path={`${path}.${entry.key ?? i}`}
          />
        {/each}
      {/if}
    </fieldset>
  {/if}
{:else if value.type === "bool"}
  <div class="field-row bool-row">
    <label class="field-label" for={fieldId}>{pretty(label)}</label>
    <label class="switch">
      <input
        id={fieldId}
        type="checkbox"
        role="switch"
        aria-checked={value.value}
        bind:checked={value.value}
      />
      <span></span>
    </label>
  </div>
{:else if value.type === "number"}
  <div class="field-row">
    <label class="field-label" for={fieldId}>{pretty(label)}</label>
    <input
      id={fieldId}
      class="field-input number-input"
      type="number"
      step="any"
      bind:value={value.value}
    />
  </div>
{:else}
  <div class="field-row">
    <label class="field-label" for={fieldId}>{pretty(label)}</label>
    <input id={fieldId} class="field-input" type="text" bind:value={value.value} />
  </div>
{/if}

<style>
  .root-fields {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .group {
    border: 1px solid var(--line);
    border-left: 3px solid var(--blue-border);
    border-radius: var(--radius-md);
    background: rgb(255 255 255 / 0.015);
    padding: 8px 12px 12px;
    margin: 6px 0 2px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .group legend {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--text-2);
    font-size: 0.78rem;
    font-weight: 700;
    letter-spacing: 0.03em;
    padding: 0 6px;
  }

  .nested-details {
    border: 1px solid var(--line);
    border-left: 3px solid var(--gold-border);
    border-radius: var(--radius-md);
    background: rgb(255 255 255 / 0.02);
    margin: 4px 0;
    overflow: hidden;
  }

  .nested-summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    cursor: pointer;
    user-select: none;
    list-style: none;
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--text-2);
    transition: background-color var(--dur-fast) var(--ease-out), color var(--dur-fast) var(--ease-out);
  }

  .nested-summary::-webkit-details-marker {
    display: none;
  }

  .nested-summary:hover {
    background: var(--surface-elevated);
    color: var(--text);
  }

  .nested-summary:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: -2px;
  }

  .caret {
    display: inline-flex;
    color: var(--muted);
    transition: transform var(--dur-fast) var(--ease-out);
  }

  .nested-details[open] > .nested-summary .caret {
    transform: rotate(90deg);
  }

  .group-title {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .count {
    font-size: 0.68rem;
    padding: 0.08rem 0.44rem;
    color: var(--muted);
  }

  .nested-body {
    border-top: 1px solid var(--line-subtle);
    padding: 8px 10px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .empty-group {
    margin: 4px 2px;
    font-size: 0.82rem;
  }

  .field-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    transition: background-color var(--dur-fast) var(--ease-out);
  }

  .field-row:hover {
    background: rgb(255 255 255 / 0.03);
  }

  .field-label {
    flex: 1;
    min-width: 0;
    font-size: 0.9rem;
    color: var(--text);
    overflow-wrap: anywhere;
    cursor: pointer;
    line-height: 1.35;
  }

  .field-input {
    width: min(230px, 52%);
    min-width: 120px;
    padding: 0.42rem 0.7rem;
    font-size: 0.88rem;
    border-radius: var(--radius-sm);
    background: var(--bg-subtle);
  }

  .number-input {
    width: min(145px, 42%);
    min-width: 100px;
    font-variant-numeric: tabular-nums;
  }

  @media (max-width: 520px) {
    .field-row:not(.bool-row) {
      flex-direction: column;
      align-items: stretch;
      gap: 6px;
    }

    .field-input,
    .number-input {
      width: 100%;
      min-width: 0;
    }
  }
</style>
