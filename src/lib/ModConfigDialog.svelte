<script lang="ts">
  import { api } from "./api";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import LuaField from "./LuaField.svelte";
  import { backdropClose, modal } from "./modal";
  import Skeleton from "./Skeleton.svelte";
  import { app, formatError } from "./state.svelte";
  import type { Lua, ModConfig } from "./types";

  let { folder, title, onclose }: { folder: string; title: string; onclose: () => void } = $props();

  const titleId = "mod-config-dialog-title";

  let cfg = $state<ModConfig | null>(null);
  let initialJson = $state<string | null>(null);
  let initialConfig = $state<Lua | null>(null);
  let err = $state<string | null>(null);
  let loading = $state(true);
  let saving = $state(false);
  let loadSeq = 0;

  function load() {
    const seq = ++loadSeq;
    const targetFolder = folder;
    loading = true;
    err = null;
    cfg = null;
    initialJson = null;
    initialConfig = null;

    api
      .modConfigGet(targetFolder)
      .then((c) => {
        if (seq !== loadSeq) return;
        cfg = c;
        if (c.config) {
          const snap = $state.snapshot(c.config);
          initialJson = JSON.stringify(snap);
          initialConfig = structuredClone(snap);
        }
      })
      .catch((e) => {
        if (seq !== loadSeq) return;
        err = formatError(e).message;
      })
      .finally(() => {
        if (seq === loadSeq) loading = false;
      });
  }

  $effect(() => {
    void folder;
    load();
  });

  const hasFields = $derived.by(() => {
    if (!cfg?.config) return false;
    if (cfg.config.type === "table") return cfg.config.value.length > 0;
    return true;
  });

  const isDirty = $derived.by(() => {
    if (!cfg?.config || initialJson === null) return false;
    return JSON.stringify($state.snapshot(cfg.config)) !== initialJson;
  });

  function resetChanges() {
    if (!cfg || !initialConfig) return;
    cfg.config = structuredClone($state.snapshot(initialConfig));
  }

  function findInvalidNumber(node: Lua, label = ""): string | null {
    if (node.type === "number") {
      return typeof node.value === "number" && Number.isFinite(node.value) ? null : label || "a number field";
    }
    if (node.type === "table") {
      for (let i = 0; i < node.value.length; i++) {
        const entry = node.value[i];
        const key = entry.key == null ? `#${i + 1}` : String(entry.key).replace(/_/g, " ");
        const bad = findInvalidNumber(entry.value, key);
        if (bad) return bad;
      }
    }
    return null;
  }

  async function save() {
    if (!cfg?.config || saving) return;
    const snap = $state.snapshot(cfg.config);
    const bad = findInvalidNumber(snap);
    if (bad) {
      app.toast(`Enter a valid number for ${bad}`, "err");
      return;
    }
    saving = true;
    try {
      await api.modConfigSet(cfg.mod_id, snap);
      app.toast(`Saved ${title} settings`, {
        tone: "ok",
        detail: "Changes apply next time you start Balatro.",
      });
      onclose();
    } catch (e) {
      app.toastError(e);
    } finally {
      saving = false;
    }
  }
</script>

<div
  class="modal-backdrop config-backdrop"
  role="presentation"
  use:backdropClose={{ onclose, canClose: () => !saving }}
>
  <div
    class="modal-sheet config-sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
    use:modal={{ onclose, canClose: () => !saving }}
  >
    <header class="dialog-header">
      <div class="header-icon" aria-hidden="true">
        <Icon name="sliders" size={18} />
      </div>
      <div class="header-text">
        <div class="title-row">
          <h2 id={titleId}>
            Mod settings<span class="sr-only"> — {title}</span>
          </h2>
          {#if isDirty}
            <span class="pill warn dirty-pill" role="status">
              <span class="dirty-dot" aria-hidden="true"></span>
              Unsaved changes
            </span>
          {/if}
        </div>
        <p class="subtitle truncate" {title}>{title}</p>
      </div>
      <button
        type="button"
        class="close-btn"
        aria-label="Close mod settings"
        title="Close (Esc)"
        disabled={saving}
        onclick={onclose}
      >
        <Icon name="x" size={18} />
      </button>
    </header>

    <div class="dialog-body">
      {#if loading}
        <div class="loading-wrap" aria-busy="true">
          <span class="sr-only">Loading settings for {title}...</span>
          <Skeleton variant="row" count={4} />
        </div>
      {:else if err}
        <EmptyState
          icon="alert-circle"
          tone="error"
          compact
          title="Couldn't load settings"
          description={err}
          actionLabel="Try again"
          actionTone="ghost"
          onaction={load}
        />
      {:else if !cfg || !hasFields}
        <EmptyState
          icon="sliders"
          compact
          title="No configurable settings"
          description={cfg?.error ?? "This mod doesn't expose any editable configuration options."}
        />
      {:else}
        <div class="notices">
          {#if cfg.is_default}
            <div class="banner info notice">
              <Icon name="sparkles" size={15} />
              <span>Showing this mod's default values — you haven't customized them in-game yet.</span>
            </div>
          {/if}
          <div class="banner warn notice">
            <Icon name="info" size={15} />
            <span>Close Balatro before saving, or the game may overwrite your changes.</span>
          </div>
        </div>

        <div class="fields-panel">
          <LuaField bind:value={cfg.config!} label="" path="cfg" />
        </div>
      {/if}
    </div>

    <footer class="dialog-footer">
      {#if isDirty && hasFields}
        <button
          type="button"
          class="btn ghost sm reset-btn"
          disabled={saving}
          onclick={resetChanges}
        >
          <Icon name="rotate-ccw" size={14} />
          <span>Reset</span>
        </button>
      {/if}
      <div class="footer-actions">
        <button type="button" class="btn ghost" disabled={saving} onclick={onclose}>
          {hasFields ? "Cancel" : "Close"}
        </button>
        {#if hasFields}
          <button
            type="button"
            class="btn red"
            class:loading={saving}
            disabled={saving}
            aria-busy={saving}
            onclick={save}
          >
            {#if saving}
              <span class="spinner" aria-hidden="true"></span>
              <span>Saving...</span>
            {:else}
              <Icon name="save" size={15} />
              <span>Save changes</span>
            {/if}
          </button>
        {/if}
      </div>
    </footer>
  </div>
</div>

<style>
  .config-backdrop {
    z-index: calc(var(--z-modal) + 10);
    padding: var(--space-5);
  }

  .config-sheet {
    width: min(600px, 100%);
    max-height: min(86vh, 760px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .dialog-header {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 16px 18px;
    border-bottom: 1px solid var(--line);
    background: rgb(255 255 255 / 0.015);
    flex: none;
  }

  .header-icon {
    width: 36px;
    height: 36px;
    border-radius: var(--radius-md);
    display: grid;
    place-items: center;
    background: var(--blue-soft);
    border: 1px solid var(--blue-border);
    color: var(--blue-text);
    flex: none;
  }

  .header-text {
    flex: 1;
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: 1.1rem;
    font-weight: 700;
    line-height: 1.25;
    color: var(--text);
  }

  .subtitle {
    margin: 2px 0 0;
    font-size: 0.84rem;
    color: var(--muted);
  }

  .dirty-pill {
    gap: 5px;
    font-size: 0.7rem;
  }

  .dirty-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--gold);
    flex: none;
  }

  .close-btn {
    width: 36px;
    height: 36px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: var(--radius-md);
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .close-btn:hover:not(:disabled) {
    background: var(--surface-elevated);
    border-color: var(--line-hi);
    color: var(--text);
  }

  .close-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .dialog-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .loading-wrap {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .notices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .notice {
    padding: 9px 12px;
    font-size: 0.82rem;
    line-height: 1.4;
    gap: 9px;
  }

  .fields-panel {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: 8px;
  }

  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    padding: 14px 18px;
    border-top: 1px solid var(--line);
    background: rgb(0 0 0 / 0.14);
    flex: none;
  }

  .reset-btn {
    margin-right: auto;
  }

  .footer-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  @media (max-width: 520px) {
    .config-backdrop {
      padding: var(--space-3);
    }

    .dialog-footer {
      flex-wrap: wrap;
    }

    .footer-actions {
      width: 100%;
      justify-content: flex-end;
    }

    .footer-actions .btn {
      flex: 1;
    }
  }
</style>
