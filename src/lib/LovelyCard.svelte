<script lang="ts">
  // Lovely setup card. `full` adds update/reinstall/remove (settings page);
  // the compact one sits on the home screen until lovely is ready to go.
  import Icon, { type IconName } from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { t } from "./i18n/index.svelte";

  let { full = false }: { full?: boolean } = $props();

  const st = $derived(app.status?.lovely);
  let confirmRemove = $state(false);
  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => () => {
    if (copiedTimer) clearTimeout(copiedTimer);
  });

  const tone = $derived<"nogame" | "missing" | "update" | "ok">(app.lovely);

  const iconName = $derived<IconName>(
    tone === "nogame" ? "alert-triangle" : tone === "ok" ? "check-circle" : "zap",
  );

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      if (copiedTimer) clearTimeout(copiedTimer);
      copiedTimer = setTimeout(() => {
        copied = false;
        copiedTimer = null;
      }, 2000);
    } catch {
      app.toast(t("lovely.copyFailed"), "err");
    }
  }
</script>

<div class="card {tone}" class:embedded={full}>
  <div class="head">
    <div class="medallion" aria-hidden="true">
      <Icon name={iconName} size={22} />
    </div>
    <div class="text">
      {#if tone === "nogame"}
        <div class="title-row">
          <strong>{t("lovely.injector")}</strong>
          <span class="pill warn">{t("lovely.gameNeeded")}</span>
        </div>
        <p>{t("lovely.gameNeededBody")}</p>
      {:else if tone === "missing"}
        <div class="title-row">
          <strong>{t("lovely.missingTitle")}</strong>
          <span class="pill err">{t("lovely.required")}</span>
        </div>
        <p>{t("lovely.missingBody")}</p>
      {:else}
        <div class="title-row">
          <strong>{t("lovely.installedTitle")}</strong>
          {#if st?.version}
            <span class="pill ok mono">{st.version}</span>
          {/if}
          {#if tone === "update" && app.lovelyLatest}
            <span class="pill warn">{t("lovely.updatePill", { version: app.lovelyLatest })}</span>
          {/if}
        </div>
        <p>
          {#if tone === "update"}
            {t("lovely.newer", { version: app.lovelyLatest ?? "" })}
          {:else if !st?.version}
            {t("lovely.unknownVersion")}
          {:else}
            {t("lovely.upToDate")}
          {/if}
        </p>
      {/if}
    </div>

    <div class="actions">
      {#if tone === "missing"}
        <button
          type="button"
          class="btn red"
          class:loading={app.lovelyBusy}
          disabled={app.lovelyBusy}
          aria-busy={app.lovelyBusy}
          onclick={() => app.installLovely()}
        >
          {#if app.lovelyBusy}
            <span class="spinner" aria-hidden="true"></span>
            <span>{t("common.installing")}</span>
          {:else}
            <Icon name="download" size={15} />
            <span>{t("lovelyBtn.install")}</span>
          {/if}
        </button>
      {:else if tone === "update"}
        <button
          type="button"
          class="btn gold"
          class:loading={app.lovelyBusy}
          disabled={app.lovelyBusy}
          aria-busy={app.lovelyBusy}
          onclick={() => app.installLovely()}
        >
          {#if app.lovelyBusy}
            <span class="spinner" aria-hidden="true"></span>
            <span>{t("common.updating")}</span>
          {:else}
            <Icon name="refresh" size={15} />
            <span>{t("lovely.updateTo", { version: app.lovelyLatest ?? "" })}</span>
          {/if}
        </button>
      {:else if tone === "ok" && full}
        <button
          type="button"
          class="btn ghost sm"
          class:loading={app.lovelyBusy}
          disabled={app.lovelyBusy}
          aria-busy={app.lovelyBusy}
          onclick={() => app.installLovely()}
        >
          {#if app.lovelyBusy}
            <span class="spinner" aria-hidden="true"></span>
            <span>{t("common.installing")}</span>
          {:else}
            <Icon name="rotate-ccw" size={14} />
            <span>{t("lovely.reinstall")}</span>
          {/if}
        </button>
      {/if}

      {#if full && st?.installed}
        {#if confirmRemove}
          <button
            type="button"
            class="btn red sm"
            disabled={app.lovelyBusy}
            onclick={() => {
              confirmRemove = false;
              app.uninstallLovely();
            }}
          >
            {t("bulk.confirmRemove")}
          </button>
          <button type="button" class="btn ghost sm" onclick={() => (confirmRemove = false)}>
            {t("common.cancel")}
          </button>
        {:else}
          <button
            type="button"
            class="btn danger sm"
            disabled={app.lovelyBusy}
            onclick={() => (confirmRemove = true)}
          >
            <Icon name="trash" size={14} />
            <span>{t("common.remove")}</span>
          </button>
        {/if}
      {/if}
    </div>
  </div>

  {#if st?.installed && (st.launch_option || st.note)}
    <div class="step">
      {#if st.note}<p>{st.note}</p>{/if}
      {#if st.launch_option}
        <div class="copy">
          <code class="mono">{st.launch_option}</code>
          <button type="button" class="btn blue sm" onclick={() => copy(st.launch_option!)}>
            <Icon name={copied ? "check" : "copy"} size={14} />
            <span>{copied ? t("common.copied") : t("common.copy")}</span>
          </button>
        </div>
        <small>{t("lovely.steamPath")}</small>
      {/if}
    </div>
  {/if}
</div>

<style>
  .card {
    --lc-accent: var(--green);
    --lc-soft: var(--green-soft);
    --lc-border: var(--green-border);
    --lc-ink: var(--green-text);

    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: 15px 18px;
    box-shadow: var(--shadow-card);
  }

  .card.embedded {
    background: var(--bg-2);
    border-radius: var(--radius-md);
    box-shadow: none;
  }

  .card.missing {
    --lc-accent: var(--red);
    --lc-soft: var(--red-soft);
    --lc-border: var(--red-border);
    --lc-ink: var(--red-text);
    background: linear-gradient(120deg, rgb(229 72 77 / 0.16), var(--panel) 68%);
    border-color: var(--red-border);
  }

  .card.update,
  .card.nogame {
    --lc-accent: var(--gold);
    --lc-soft: var(--gold-soft);
    --lc-border: var(--gold-border);
    --lc-ink: var(--gold-text);
    background: linear-gradient(120deg, rgb(242 185 59 / 0.13), var(--panel) 68%);
    border-color: var(--gold-border);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }

  .medallion {
    width: 44px;
    height: 44px;
    border-radius: var(--radius-md);
    background: var(--lc-soft);
    border: 1px solid var(--lc-border);
    color: var(--lc-ink);
    display: grid;
    place-items: center;
    flex: none;
  }

  .text {
    flex: 1 1 240px;
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .title-row strong {
    font-size: 0.96rem;
    font-weight: 700;
    color: var(--text);
  }

  .text p {
    margin: 3px 0 0;
    color: var(--text-2);
    font-size: 0.87rem;
    line-height: 1.45;
  }

  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
  }

  .step {
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    font-size: 0.87rem;
  }

  .step p {
    margin: 0 0 8px;
    color: var(--text-2);
  }

  .copy {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  code {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 0.45rem 0.7rem;
    font-size: 0.84rem;
    color: var(--text);
    overflow-x: auto;
    white-space: nowrap;
  }

  small {
    color: var(--muted);
    display: block;
    margin-top: 6px;
    font-size: 0.78rem;
  }
</style>
