<script lang="ts">
  // Always-visible lovely status in the top bar. One click installs or updates.
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { t } from "./i18n/index.svelte";

  interface Props {
    onmanage: () => void;
    /** When true, LovelyCard is already on screen so keep the header pill calm instead of shouting red twice */
    quiet?: boolean;
  }

  let { onmanage, quiet = false }: Props = $props();
  const v = $derived(app.status?.lovely?.version);
</script>

{#if app.lovely === "missing"}
  <button
    type="button"
    class="btn sm {quiet ? 'ghost missing-quiet' : 'danger'}"
    class:loading={app.lovelyBusy}
    disabled={app.lovelyBusy}
    aria-busy={app.lovelyBusy}
    onclick={() => app.installLovely()}
    title={t("lovelyBtn.installTitle")}
  >
    {#if app.lovelyBusy}
      <span class="spinner" aria-hidden="true"></span>
      <span>{t("common.installing")}</span>
    {:else}
      <Icon name="zap" size={14} />
      <span>{quiet ? t("lovelyBtn.needed") : t("lovelyBtn.install")}</span>
    {/if}
  </button>
{:else if app.lovely === "update"}
  <button
    type="button"
    class="btn gold sm"
    class:loading={app.lovelyBusy}
    disabled={app.lovelyBusy}
    aria-busy={app.lovelyBusy}
    onclick={() => app.installLovely()}
    title={t("lovelyBtn.updateTitle", { from: v ?? "?", to: app.lovelyLatest ?? "?" })}
  >
    {#if app.lovelyBusy}
      <span class="spinner" aria-hidden="true"></span>
      <span>{t("common.updating")}</span>
    {:else}
      <Icon name="zap" size={14} />
      <span>{t("lovelyBtn.update")}</span>
    {/if}
  </button>
{:else if app.lovely === "ok"}
  <button
    type="button"
    class="btn ghost sm ok"
    onclick={onmanage}
    aria-label={t("lovelyBtn.okAria", { version: v ?? "" })}
    title={t("lovelyBtn.okTitle", { version: v ?? "" })}
  >
    <Icon name="check-circle" size={14} />
    <span>Lovely</span>
    {#if v}<span class="ver">{v}</span>{/if}
  </button>
{/if}

<style>
  .ok {
    color: var(--green-text);
    border-color: var(--green-border);
    background: color-mix(in srgb, var(--surface-elevated) 84%, var(--green) 16%);
  }

  .ok:hover:not(:disabled) {
    border-color: var(--green);
    background: color-mix(in srgb, var(--surface-hover) 78%, var(--green) 22%);
  }

  .ver {
    /* --muted only reaches 3.9:1 on the green tint; this one passes AA */
    color: var(--text-2);
    font-weight: 600;
    font-size: 0.78rem;
  }

  .missing-quiet {
    color: var(--gold-text);
    border-color: var(--gold-border);
    background: color-mix(in srgb, var(--surface-elevated) 88%, var(--gold) 12%);
  }

  .missing-quiet:hover:not(:disabled) {
    border-color: var(--gold);
    background: color-mix(in srgb, var(--surface-hover) 80%, var(--gold) 20%);
  }

  @media (max-width: 780px) {
    .ver {
      display: none;
    }
  }
</style>
