<script lang="ts">
  import { untrack } from "svelte";
  import { api, errText } from "./api";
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
      { severity: "error", label: "errors", items: issues.filter((i) => i.severity === "error") },
      { severity: "warning", label: "warnings", items: issues.filter((i) => i.severity === "warning") },
      { severity: "info", label: "info", items: issues.filter((i) => i.severity === "info") },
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
        return issue.kind === "lovely_outdated" ? "update lovely" : "install lovely";
      case "clean_lovely_dll":
        return "remove duplicate dll";
      case "install_mod":
        return issue.kind === "outdated_mod" ? `update ${fix.title}` : `install ${fix.title}`;
      case "enable_mod":
        return `enable ${fix.title}`;
      case "disable_mod":
        return `disable ${fix.title}`;
      case "open_folder":
        return "open folder";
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
          app.toast("removed duplicate lovely dll.");
          break;
        }
        case "install_mod": {
          await app.install(fix.id);
          await app.refreshInstalled();
          break;
        }
        case "enable_mod": {
          await app.setEnabled(fix.folder, true);
          app.toast(`enabled ${fix.title}`);
          break;
        }
        case "disable_mod": {
          await app.setEnabled(fix.folder, false);
          app.toast(`disabled ${fix.title}`);
          break;
        }
        case "open_folder": {
          // TODO(integrate): call api.openFolder({ kind: 'mod', folder: fix.folder })
          await api.openModsFolder();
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

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop" onclick={onclose} role="presentation">
  <div
    class="sheet"
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.key !== "Escape" && e.stopPropagation()}
    role="dialog"
    aria-modal="true"
    aria-label="mod health check"
    tabindex="-1"
  >
    <div class="head">
      <div class="title-block">
        <h2>mod health check</h2>
        {#if report}
          <div class="summary">
            {#if report.issues.length === 0}
              <span class="pill ok">all clear</span>
            {:else}
              {#if report.summary.errors > 0}
                <span class="pill err">{report.summary.errors} {report.summary.errors === 1 ? "error" : "errors"}</span>
              {/if}
              {#if report.summary.warnings > 0}
                <span class="pill warn">{report.summary.warnings} {report.summary.warnings === 1 ? "warning" : "warnings"}</span>
              {/if}
              {#if report.summary.info > 0}
                <span class="pill info">{report.summary.info} info</span>
              {/if}
            {/if}
            <span class="muted meta">
              {report.summary.mods_checked} {report.summary.mods_checked === 1 ? "mod" : "mods"} checked · {report.summary.enabled_count} on
            </span>
          </div>
        {/if}
      </div>
      <div class="head-actions">
        <button class="btn ghost sm" disabled={loading || !!fixingId} onclick={scan}>
          {loading ? "scanning..." : "re-scan"}
        </button>
        <button class="close" onclick={onclose} aria-label="close">✕</button>
      </div>
    </div>

    <div class="body">
      {#if scanError}
        <div class="state-box err-box">
          <p>couldn't run health check: {scanError}</p>
        </div>
      {:else if loading && !report}
        <div class="state-box">
          <p class="muted">checking your mods, dependencies, and lovely setup...</p>
        </div>
      {:else if report && report.issues.length === 0}
        <div class="state-box ok-box">
          <strong>everything looks healthy!</strong>
          <p class="muted">no missing dependencies, conflicts, or broken mod folders found.</p>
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
                        {issue.severity}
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
                        class={fixBtnClass(issue, issue.fix)}
                        disabled={!!fixingId || loading}
                        onclick={() => applyFix(issue)}
                      >
                        {#if fixingId === issue.id}
                          <span class="spinner" aria-hidden="true"></span>
                          fixing...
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
      <button class="btn ghost" onclick={onclose}>close</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.6);
    backdrop-filter: blur(3px);
    display: grid;
    place-items: center;
    z-index: 40;
    padding: 24px;
  }
  .sheet {
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-radius: 16px;
    width: min(680px, 100%);
    max-height: 100%;
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 20px;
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
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 22px 16px;
    text-align: center;
  }
  .state-box p {
    margin: 6px 0 0;
    font-size: 0.9rem;
  }
  .ok-box {
    border-color: rgb(63 191 116 / 0.4);
  }
  .ok-box strong {
    color: var(--green);
  }
  .err-box {
    border-color: rgb(229 72 77 / 0.5);
    color: #ffb3b5;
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
    color: #ff9c9f;
  }
  .group-title.warning {
    color: #ffd39a;
  }
  .group-title.info {
    color: #a9c6ff;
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
    border-radius: 12px;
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
  .pill.ok {
    background: rgb(63 191 116 / 0.2);
    color: #8bf0b3;
  }
  .pill.err {
    background: rgb(229 72 77 / 0.22);
    color: #ffb3b5;
  }
  .pill.info {
    background: rgb(75 156 245 / 0.2);
    color: #a9c6ff;
  }
  .spinner {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    border: 2px solid currentColor;
    border-top-color: transparent;
    display: inline-block;
    animation: spin 0.7s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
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
