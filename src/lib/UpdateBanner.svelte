<script lang="ts">
  import Icon from "./Icon.svelte";
  import { updater } from "./updater.svelte";
  import { t } from "./i18n/index.svelte";

  const pct = $derived(Math.round(updater.progress * 100));
  const determinate = $derived(updater.progress > 0);
</script>

{#if updater.update}
  <div class="banner warn upd" role="status" aria-live="polite">
    <span class="glyph" aria-hidden="true">
      <Icon name="sparkles" size={18} />
    </span>

    <div class="copy">
      <div class="headline">
        <strong>{t("appUpdate.available", { version: updater.update.version })}</strong>
        {#if updater.installing}
          <span class="pill warn mono">
            {determinate ? `${pct}%` : t("appUpdate.downloading")}
          </span>
        {/if}
      </div>

      {#if updater.installing}
        <p class="sub">{t("appUpdate.downloadingSub")}</p>
        <div
          class="progress-track bar"
          role="progressbar"
          aria-label={t("appUpdate.progress")}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={determinate ? pct : undefined}
        >
          {#if determinate}
            <div class="progress-fill gold" style:width="{pct}%"></div>
          {:else}
            <div class="progress-fill gold indeterminate"></div>
          {/if}
        </div>
      {/if}
    </div>

    {#if !updater.installing}
      <div class="actions">
        <button type="button" class="btn gold sm" onclick={() => updater.install()}>
          <Icon name="download" size={14} />
          <span>{t("appUpdate.install")}</span>
        </button>
        <button
          type="button"
          class="btn ghost sm"
          aria-label={t("appUpdate.dismiss")}
          onclick={() => (updater.update = null)}
        >
          {t("common.later")}
        </button>
      </div>
    {/if}
  </div>
{/if}

<style>
  .upd {
    margin: 14px 20px 0;
    flex-wrap: wrap;
    box-shadow: var(--shadow-card);
  }

  .glyph {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    background: var(--gold-soft);
    border: 1px solid var(--gold-border);
    color: var(--gold-text);
    display: grid;
    place-items: center;
    flex: none;
  }

  .copy {
    flex: 1 1 240px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .headline {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .headline strong {
    color: var(--text);
    font-size: 0.92rem;
  }

  .sub {
    margin: 0;
    font-size: 0.82rem;
    color: var(--text-2);
  }

  .bar {
    margin-top: 2px;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }

  @media (max-width: 960px) {
    .upd {
      margin-left: 14px;
      margin-right: 14px;
    }
  }
</style>
