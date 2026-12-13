<script lang="ts">
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { t } from "./i18n/index.svelte";

  let showLog = $state(false);
  let disabling = $state(false);
  let copied = $state(false);

  const c = $derived(app.crash);
  const titleOf = (folder: string) => {
    const m = app.installed.find((i) => i.folder === folder);
    return m?.marker?.title ?? folder;
  };

  async function disableSuspect(folder: string) {
    if (disabling || app.busy[folder]) return;
    disabling = true;
    try {
      const ok = await app.setEnabled(folder, false);
      if (ok) {
        app.toast(t("crash.turnedOff", { name: titleOf(folder) }), "ok");
        app.dismissCrash();
      }
    } finally {
      disabling = false;
    }
  }

  async function copyExcerpt(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      app.toast(t("crash.copied"), "ok");
      setTimeout(() => (copied = false), 2000);
    } catch {
      app.toast(t("crash.copyFailed"), "err");
    }
  }
</script>

{#if c}
  <div class="banner err crash" role="alert">
    <div class="top">
      <span class="glyph" aria-hidden="true">
        <Icon name="shield-alert" size={18} />
      </span>

      <div class="body">
        <strong>{t("crash.title")}</strong>
        {#if c.suspects.length}
          {@const parts = t("crash.causedBy").split("{mod}")}
          <p>
            {parts[0]}<span class="suspect">{titleOf(c.suspects[0])}</span>{#if c.suspects.length > 1}
              <span class="also"> {t("crash.alsoInvolved", { names: c.suspects.slice(1).map(titleOf).join(", ") })}</span>
            {/if}{parts[1] ?? ""}
          </p>
        {:else}
          <p>{t("crash.noSuspect")}</p>
        {/if}
      </div>

      <button
        type="button"
        class="dismiss"
        aria-label={t("crash.dismiss")}
        title={t("common.dismiss")}
        onclick={() => app.dismissCrash()}
      >
        <Icon name="x" size={16} />
      </button>
    </div>

    <div class="row">
      {#if c.suspects.length}
        <button
          type="button"
          class="btn red sm"
          class:loading={disabling}
          disabled={disabling || !!app.busy[c.suspects[0]]}
          onclick={() => disableSuspect(c.suspects[0])}
        >
          {#if disabling}
            <span class="spinner" aria-hidden="true"></span>
            <span>{t("bulk.disabling")}</span>
          {:else}
            <Icon name="minus" size={14} />
            <span>{t("crash.turnOff", { name: titleOf(c.suspects[0]) })}</span>
          {/if}
        </button>
      {/if}

      <button
        type="button"
        class="btn ghost sm toggle-log"
        class:open={showLog}
        aria-expanded={showLog}
        onclick={() => (showLog = !showLog)}
      >
        <span>{showLog ? t("crash.hideLog") : t("crash.showLog")}</span>
        <Icon name="chevron-down" size={14} />
      </button>
    </div>

    {#if showLog}
      <div class="log-box">
        <div class="log-head">
          <span class="section-title">{t("crash.excerpt")}</span>
          <button
            type="button"
            class="btn ghost sm"
            onclick={() => copyExcerpt(c.excerpt)}
          >
            <Icon name={copied ? "check" : "copy"} size={14} />
            <span>{copied ? t("common.copied") : t("crash.copyError")}</span>
          </button>
        </div>
        <pre class="mono">{c.excerpt}</pre>
      </div>
    {/if}
  </div>
{/if}

<style>
  .crash {
    margin: 14px 20px 0;
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    padding: 14px 16px;
    box-shadow: var(--shadow-card);
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  .glyph {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    background: var(--red-soft);
    border: 1px solid var(--red-border);
    color: var(--red-text);
    display: grid;
    place-items: center;
    flex: none;
    margin-top: 1px;
  }

  .body {
    flex: 1;
    min-width: 0;
  }

  .body strong {
    display: block;
    color: var(--text);
    font-size: 0.94rem;
  }

  .body p {
    margin: 3px 0 0;
    color: var(--text-2);
    font-size: 0.87rem;
    line-height: 1.45;
  }

  .suspect {
    font-weight: 700;
    color: var(--red-text);
  }

  .also {
    color: var(--muted);
  }

  .dismiss {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    margin: -4px -4px 0 0;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .dismiss:hover {
    background: rgb(255 255 255 / 0.08);
    color: var(--text);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-left: 46px;
  }

  .toggle-log :global(.bmm-icon) {
    transition: transform var(--dur-fast) var(--ease-out);
  }

  .toggle-log.open :global(.bmm-icon) {
    transform: rotate(180deg);
  }

  .log-box {
    margin-left: 46px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }

  .log-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 12px;
    background: var(--bg-2);
    border-bottom: 1px solid var(--line);
  }

  pre {
    margin: 0;
    padding: 12px;
    max-height: 260px;
    overflow: auto;
    font-size: 0.78rem;
    line-height: 1.5;
    color: var(--text-2);
    white-space: pre-wrap;
    word-break: break-word;
  }

  @media (max-width: 960px) {
    .crash {
      margin-left: 14px;
      margin-right: 14px;
    }
  }

  @media (max-width: 620px) {
    .row,
    .log-box {
      padding-left: 0;
      margin-left: 0;
    }
  }
</style>
