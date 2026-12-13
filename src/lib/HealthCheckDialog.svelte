<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { untrack } from "svelte";
  import { api, errText } from "./api";
  import Icon from "./Icon.svelte";
  import { backdropClose, modal } from "./modal";
  import { app } from "./state.svelte";
  import type { DiagnosticFixAction, DiagnosticIssue, DiagnosticReport, DiagnosticSeverity } from "./types";

  let { onclose }: { onclose: () => void } = $props();

  let report = $state<DiagnosticReport | null>(null);
  let loading = $state(true);
  let scanError = $state<string | null>(null);
  let fixingId = $state<string | null>(null);
  let scanSeq = 0;

  const groups = $derived.by(() => {
    const issues = report?.issues ?? [];
    const sections: { severity: DiagnosticSeverity; label: string; items: DiagnosticIssue[] }[] = [
      { severity: "error", label: t("health.errorsH"), items: issues.filter((i) => i.severity === "error") },
      { severity: "warning", label: t("health.warningsH"), items: issues.filter((i) => i.severity === "warning") },
      { severity: "info", label: t("health.infoH"), items: issues.filter((i) => i.severity === "info") },
    ];
    return sections.filter((s) => s.items.length > 0);
  });

  async function scan() {
    const seq = ++scanSeq;
    loading = true;
    scanError = null;
    try {
      const next = await api.runDiagnostics(app.lovelyLatest);
      if (seq === scanSeq) report = next;
    } catch (e) {
      if (seq === scanSeq) scanError = errText(e);
    } finally {
      if (seq === scanSeq) loading = false;
    }
  }

  // Re-scan when the known Lovely version arrives. `untrack` keeps writes inside
  // `scan` (loading, report) from retriggering this effect.
  $effect(() => {
    void app.lovelyLatest;
    untrack(() => {
      void scan();
    });
  });

  function fixLabel(issue: DiagnosticIssue, fix: DiagnosticFixAction): string {
    switch (fix.kind) {
      case "install_lovely":
        return issue.kind === "lovely_outdated" ? t("lovelyBtn.update") : t("lovelyBtn.install");
      case "clean_lovely_dll":
        return t("health.removeDll");
      case "install_mod":
        return issue.kind === "outdated_mod" ? t("health.updateMod", { name: fix.title }) : t("health.installMod", { name: fix.title });
      case "enable_mod":
        return t("health.enableMod", { name: fix.title });
      case "disable_mod":
        return t("health.disableMod", { name: fix.title });
      case "open_folder":
        return t("health.openFolder");
    }
  }

  function fixBtnClass(issue: DiagnosticIssue, fix: DiagnosticFixAction): string {
    if (fix.kind === "open_folder") return "btn ghost sm";
    if (issue.kind === "outdated_mod" || issue.kind === "lovely_outdated") return "btn gold sm";
    if (issue.severity === "error") return "btn red sm";
    return "btn blue sm";
  }

  async function applyFix(issue: DiagnosticIssue) {
    const fix = issue.fix;
    if (!fix || fixingId) return;
    fixingId = issue.id;
    try {
      switch (fix.kind) {
        case "install_lovely": {
          await app.installLovely();
          await app.refreshStatus();
          break;
        }
        case "clean_lovely_dll": {
          const s = await api.cleanDuplicateLovely();
          if (app.status) app.status.lovely = s;
          await app.refreshStatus();
          app.toast(t("health.removedDll"));
          break;
        }
        case "install_mod": {
          await app.install(fix.id);
          await app.refreshInstalled();
          break;
        }
        case "enable_mod": {
          await app.setEnabled(fix.folder, true);
          app.toast(t("health.enabled", { name: fix.title }));
          break;
        }
        case "disable_mod": {
          await app.setEnabled(fix.folder, false);
          app.toast(t("health.disabled", { name: fix.title }));
          break;
        }
        case "open_folder": {
          await api.openFolder({ kind: "mod", folder: fix.folder });
          break;
        }
      }
      if (fix.kind !== "open_folder") {
        await scan();
      }
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      fixingId = null;
    }
  }
</script>

<div
  class="modal-backdrop"
  role="presentation"
  use:backdropClose={{ onclose, canClose: () => !fixingId }}
>
  <div
    class="modal-sheet sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby="health-title"
    tabindex="-1"
    use:modal={{ onclose, canClose: () => !fixingId }}
  >
    <div class="head">
      <div class="title-block">
        <h2 id="health-title">{t("health.title")}</h2>
        {#if report}
          <div class="summary">
            {#if report.issues.length === 0}
              <span class="pill ok"><Icon name="check" size={11} />{t("health.allClear")}</span>
            {:else}
              {#if report.summary.errors > 0}
                <span class="pill err">{t("health.nErrors", { count: report.summary.errors })}</span>
              {/if}
              {#if report.summary.warnings > 0}
                <span class="pill warn">{t("health.nWarnings", { count: report.summary.warnings })}</span>
              {/if}
              {#if report.summary.info > 0}
                <span class="pill info">{t("health.nInfo", { count: report.summary.info })}</span>
              {/if}
            {/if}
            <span class="muted meta">
              {t("health.checked", { count: report.summary.mods_checked })} · {t("health.nOn", { count: report.summary.enabled_count })}
            </span>
          </div>
        {/if}
      </div>
      <div class="head-actions">
        <button type="button" class="btn ghost sm" disabled={loading || !!fixingId} onclick={scan}>
          {#if loading}<span class="spinner" aria-hidden="true"></span>{t("health.scanning")}{:else}<Icon name="refresh" size={14} />{t("health.rescan")}{/if}
        </button>
        <button type="button" class="btn ghost sm icon-only" onclick={onclose} aria-label={t("common.close")} data-autofocus>
          <Icon name="x" size={16} />
        </button>
      </div>
    </div>

    <div class="body">
      {#if scanError}
        <div class="state-box err-box">
          <p>{t("health.failed", { error: scanError })}</p>
        </div>
      {:else if loading && !report}
        <div class="state-box">
          <p class="muted">{t("health.checking")}</p>
        </div>
      {:else if report && report.issues.length === 0}
        <div class="state-box ok-box">
          <strong>{t("health.healthy")}</strong>
          <p class="muted">{t("health.healthyBody")}</p>
        </div>
      {:else if report}
        {#each groups as group (group.severity)}
          <section class="group">
            <h3 class="group-title {group.severity}">{group.label} ({group.items.length})</h3>
            <ul class="issues">
              {#each group.items as issue (issue.id)}
                <li class="issue {issue.severity}">
                  <div class="issue-main">
                    <div class="issue-top">
                      <span class="pill {issue.severity === 'error' ? 'err' : issue.severity === 'warning' ? 'warn' : 'info'}">
                        {issue.severity === "error" ? t("health.sevError") : issue.severity === "warning" ? t("health.sevWarning") : t("health.sevInfo")}
                      </span>
                      <strong class="issue-title">{issue.title}</strong>
                      {#if issue.mod_title || issue.mod_folder}
                        <span class="pill">{issue.mod_title ?? issue.mod_folder}</span>
                      {/if}
                    </div>
                    <p class="issue-detail">{issue.detail}</p>
                  </div>
                  {#if issue.fix}
                    <div class="issue-action">
                      <button
                        type="button"
                        class={fixBtnClass(issue, issue.fix)}
                        disabled={!!fixingId || loading}
                        onclick={() => applyFix(issue)}
                      >
                        {#if fixingId === issue.id}
                          <span class="spinner" aria-hidden="true"></span>
                          {t("health.fixing")}
                        {:else}
                          {fixLabel(issue, issue.fix)}
                        {/if}
                      </button>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          </section>
        {/each}
      {/if}
    </div>

    <div class="foot">
      <button type="button" class="btn ghost" onclick={onclose}>{t("common.close")}</button>
    </div>
  </div>
</div>

<style>
  .sheet {
    width: min(720px, 100%);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-5);
    overflow: hidden;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }
  .title-block {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: 1.25rem;
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .meta {
    font-size: 0.8rem;
  }
  .head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .close {
    background: none;
    border: none;
    color: var(--muted);
    font-size: 1.15rem;
    cursor: pointer;
    padding: 2px 6px;
  }
  .close:hover {
    color: var(--text);
  }
  .body {
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-height: 80px;
  }
  .state-box {
    background: var(--bg-subtle);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: var(--space-5) var(--space-4);
    text-align: center;
  }
  .state-box p {
    margin: 6px 0 0;
    font-size: 0.9rem;
  }
  .ok-box {
    border-color: var(--green-border);
    background: var(--green-soft);
  }
  .ok-box strong {
    color: var(--green-text);
  }
  .err-box {
    border-color: var(--red-border);
    background: var(--red-soft);
    color: var(--red-text);
  }
  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .group-title {
    margin: 0;
    font-size: 0.82rem;
    text-transform: lowercase;
    letter-spacing: 0.02em;
    color: var(--muted);
  }
  .group-title.error {
    color: var(--red-text);
  }
  .group-title.warning {
    color: var(--gold-text);
  }
  .group-title.info {
    color: var(--blue-text);
  }
  .issues {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .issue {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-left: 3px solid var(--line-hi);
    border-radius: var(--radius-md);
    padding: 12px 14px;
  }
  .issue.error {
    border-left-color: var(--red);
  }
  .issue.warning {
    border-left-color: var(--gold);
  }
  .issue.info {
    border-left-color: var(--blue);
  }
  .issue-main {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
    flex: 1;
  }
  .issue-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .issue-title {
    font-size: 0.95rem;
    color: var(--text);
  }
  .issue-detail {
    margin: 0;
    font-size: 0.84rem;
    line-height: 1.45;
    color: var(--text-2);
  }
  .issue-action {
    flex: none;
  }
  .issue-action button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  @media (max-width: 600px) {
    .issue {
      flex-direction: column;
      align-items: flex-start;
    }
  }
</style>
