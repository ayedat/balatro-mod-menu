<script lang="ts">
  import { api, errText } from "./api";
  import Icon from "./Icon.svelte";
  import { app, timeAgo } from "./state.svelte";
  import type {
    RestoreOptions,
    RestoreReport,
    SnapshotExportResult,
    SnapshotPreview,
  } from "./types";

  let { onrestored }: { onrestored?: () => void } = $props();

  let includeSaves = $state(true);
  let exporting = $state(false);
  let lastExport = $state<SnapshotExportResult | null>(null);

  let fileInput = $state<HTMLInputElement | null>(null);
  let inspecting = $state(false);
  let selectedFilename = $state<string | null>(null);
  let archiveB64 = $state<string | null>(null);
  let preview = $state<SnapshotPreview | null>(null);
  let inspectError = $state<string | null>(null);

  let options = $state<RestoreOptions>({
    restore_settings: true,
    restore_configs: true,
    restore_modpacks: true,
    restore_profiles: true,
    restore_enabled_states: true,
    install_missing_mods: true,
    restore_saves: true,
  });

  let restoring = $state(false);
  let report = $state<RestoreReport | null>(null);

  const st = $derived(app.status);
  const anyOptionSelected = $derived(
    options.restore_settings ||
      options.restore_configs ||
      options.restore_modpacks ||
      options.restore_profiles ||
      options.restore_enabled_states ||
      options.install_missing_mods ||
      (options.restore_saves && Boolean(preview?.has_saves)),
  );

  function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${Math.max(1, Math.round(bytes / 1024))} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  function formatDate(unix: number): string {
    if (!unix) return "unknown date";
    return new Date(unix * 1000).toLocaleString();
  }

  function bytesToBase64(bytes: Uint8Array): string {
    const chunk = 0x8000;
    const parts: string[] = [];
    for (let i = 0; i < bytes.length; i += chunk) {
      parts.push(String.fromCharCode(...bytes.subarray(i, i + chunk)));
    }
    return btoa(parts.join(""));
  }

  async function exportBackup() {
    exporting = true;
    try {
      const res = await api.setupBackupExport(includeSaves);
      lastExport = res;
      app.toast(`exported ${res.filename}`);
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      exporting = false;
    }
  }

  function triggerFilePicker() {
    fileInput?.click();
  }

  async function onFilePicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;

    inspecting = true;
    inspectError = null;
    preview = null;
    report = null;
    selectedFilename = file.name;

    try {
      const buf = await file.arrayBuffer();
      const b64 = bytesToBase64(new Uint8Array(buf));
      const p = await api.setupBackupInspect(b64);
      archiveB64 = b64;
      preview = p;
      options = {
        restore_settings: true,
        restore_configs: p.config_count > 0,
        restore_modpacks: p.modpack_count > 0,
        restore_profiles: p.profile_count > 0,
        restore_enabled_states: p.total_mods > 0,
        install_missing_mods: p.missing_installable_mods.length > 0,
        restore_saves: p.has_saves,
      };
    } catch (err) {
      archiveB64 = null;
      inspectError = errText(err);
      app.toast(inspectError, "err");
    } finally {
      inspecting = false;
    }
  }

  function clearImport() {
    selectedFilename = null;
    archiveB64 = null;
    preview = null;
    inspectError = null;
    report = null;
  }

  async function restoreSelected() {
    if (!archiveB64 || !preview) return;
    restoring = true;
    report = null;
    try {
      const snap = $state.snapshot(options);
      if (!preview.has_saves) snap.restore_saves = false;
      const res = await api.setupBackupRestore(archiveB64, snap);
      report = res;
      await Promise.all([
        app.refreshStatus(),
        app.refreshInstalled(),
        app.refreshProfiles(),
        api
          .getSettings()
          .then((s) => (app.settings = s))
          .catch(() => {}),
      ]);
      onrestored?.();
      if (res.mods_failed.length) {
        app.toast(
          `backup restored, but ${res.mods_failed.length} mod${res.mods_failed.length === 1 ? "" : "s"} couldn't be installed`,
          "err",
        );
      } else {
        app.toast("setup backup restored");
      }
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      restoring = false;
    }
  }
</script>

<section class="section-card" aria-labelledby="sec-setup-backup">
  <h2 id="sec-setup-backup" class="section-title">
    <Icon name="layers" size={14} />Setup backup
  </h2>
  <p class="muted small">
    Pack your mod list, which mods are on, mod configs, modpacks, profiles, and favorites into one
    <code>.bmmbackup</code> file. Game and Mods folder paths stay on this machine.
  </p>

  <div class="subcard">
    <div class="subhead">
      <strong>Export full setup</strong>
      <small>Machine-specific game and Mods folders are left out so a backup can move to another computer</small>
    </div>
    <label class="check">
      <input type="checkbox" bind:checked={includeSaves} />
      include Balatro save files
    </label>
    <div class="actions">
      <button
        type="button"
        class="btn blue sm"
        disabled={exporting || !st?.paths.mods_dir}
        onclick={exportBackup}
      >
        {#if exporting}<span class="spinner" aria-hidden="true"></span>Exporting…{:else}Export setup backup{/if}
      </button>
    </div>
    {#if lastExport}
      <div class="notice ok">
        <div>
          <strong>{lastExport.filename}</strong>
          <small>
            {formatBytes(lastExport.size_bytes)} · {lastExport.mod_count} mods · {lastExport.config_count}
            configs · {lastExport.modpack_count} modpacks · {lastExport.profile_count} profiles{lastExport.includes_saves
              ? " · saves included"
              : ""}
          </small>
          <small class="path">{lastExport.path}</small>
        </div>
      </div>
    {/if}
  </div>

  <div class="subcard">
    <div class="subhead">
      <strong>Import setup backup</strong>
      <small>Choose a <code>.bmmbackup</code> file to preview it before restoring</small>
    </div>

    <input
      bind:this={fileInput}
      type="file"
      accept=".bmmbackup,.zip"
      class="sr-file"
      onchange={onFilePicked}
    />

    <div class="actions">
      <button
        type="button"
        class="btn ghost sm"
        disabled={inspecting || restoring}
        onclick={triggerFilePicker}
      >
        {inspecting ? "Reading backup…" : "Choose .bmmbackup file"}
      </button>
      {#if preview || inspectError || report}
        <button type="button" class="btn ghost sm" disabled={restoring} onclick={clearImport}>Clear</button>
      {/if}
    </div>

    {#if inspectError}
      <p class="err-text">{inspectError}</p>
    {/if}

    {#if preview}
      <div class="preview">
        <div class="preview-head">
          <div>
            <strong>{selectedFilename ?? "setup backup"}</strong>
            <small>
              created {formatDate(preview.created_at)} ({timeAgo(preview.created_at)}) · {formatBytes(
                preview.archive_bytes,
              )}
              {#if preview.active_profile}
                · active profile: {preview.active_profile}
              {/if}
            </small>
          </div>
          <span class="pill" class:warn={!preview.has_saves}>
            {preview.has_saves ? "includes saves" : "no saves"}
          </span>
        </div>

        <div class="stats">
          <div class="stat">
            <span class="k">mods</span>
            <span class="v">
              {preview.total_mods} total ({preview.enabled_mods} on) · {preview.already_installed_mods}
              installed
              {#if preview.missing_installable_mods.length}
                · {preview.missing_installable_mods.length} to install
              {/if}
            </span>
          </div>
          <div class="stat">
            <span class="k">extras</span>
            <span class="v">
              {preview.config_count} configs · {preview.profile_count} profiles · {preview.modpack_count}
              modpacks · {preview.favorites_count} favorites
            </span>
          </div>
        </div>

        {#if preview.missing_installable_mods.length}
          <div class="pill-list">
            <small class="muted">will install:</small>
            {#each preview.missing_installable_mods as m (m)}
              <span class="pill ts">{m}</span>
            {/each}
          </div>
        {/if}

        {#if preview.unlisted_mods.length}
          <div class="pill-list">
            <small class="muted">unlisted (install manually):</small>
            {#each preview.unlisted_mods as m (m)}
              <span class="pill warn">{m}</span>
            {/each}
          </div>
        {/if}

        <div class="checks">
          <label class="check">
            <input type="checkbox" bind:checked={options.restore_settings} />
            restore portable settings &amp; favorites ({preview.favorites_count})
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_configs}
              disabled={preview.config_count === 0}
            />
            restore mod configs ({preview.config_count})
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_modpacks}
              disabled={preview.modpack_count === 0}
            />
            restore saved modpacks ({preview.modpack_count})
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_profiles}
              disabled={preview.profile_count === 0}
            />
            restore profiles ({preview.profile_count})
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.install_missing_mods}
              disabled={preview.missing_installable_mods.length === 0}
            />
            install missing mods ({preview.missing_installable_mods.length})
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_enabled_states}
              disabled={preview.total_mods === 0}
            />
            restore enabled/disabled mod states ({preview.total_mods})
          </label>
          <label class="check" class:disabled={!preview.has_saves}>
            <input
              type="checkbox"
              bind:checked={options.restore_saves}
              disabled={!preview.has_saves}
            />
            restore Balatro save files
          </label>
          {#if preview.has_saves && options.restore_saves}
            <small class="safety-note">
              your current saves will be backed up automatically first, so you can undo anytime.
            </small>
          {/if}
        </div>

        <div class="actions">
          <button
            type="button"
            class="btn red sm"
            disabled={restoring || !anyOptionSelected || !st?.paths.mods_dir}
            onclick={restoreSelected}
          >
            {#if restoring}<span class="spinner" aria-hidden="true"></span>Restoring…{:else}Restore selected{/if}
          </button>
        </div>
      </div>
    {/if}

    {#if report}
      <div class="notice" class:ok={report.mods_failed.length === 0} class:warnbox={report.mods_failed.length > 0}>
        <strong>restore complete</strong>
        <ul class="summary">
          {#if report.mods_installed.length}
            <li>installed {report.mods_installed.length} mod{report.mods_installed.length === 1 ? "" : "s"} ({report.mods_installed.join(", ")})</li>
          {/if}
          {#if report.mods_failed.length}
            <li>failed to install: {report.mods_failed.join(", ")}</li>
          {/if}
          {#if report.states_applied}
            <li>applied enabled state to {report.states_applied} mod{report.states_applied === 1 ? "" : "s"}</li>
          {/if}
          {#if report.configs_restored}
            <li>restored {report.configs_restored} mod config{report.configs_restored === 1 ? "" : "s"}</li>
          {/if}
          {#if report.modpacks_restored}
            <li>restored {report.modpacks_restored} modpack{report.modpacks_restored === 1 ? "" : "s"}</li>
          {/if}
          {#if report.profiles_restored}
            <li>restored {report.profiles_restored} profile{report.profiles_restored === 1 ? "" : "s"}</li>
          {/if}
          {#if report.settings_restored}
            <li>restored portable settings &amp; favorites (local folder paths kept)</li>
          {/if}
          {#if report.saves_restored}
            <li>
              restored Balatro save files{report.safety_backup_created
                ? " (safety backup created first)"
                : ""}
            </li>
          {/if}
        </ul>
        {#if report.warnings.length}
          <div class="warnings">
            <small class="muted">notes:</small>
            <ul>
              {#each report.warnings as w, idx (idx)}
                <li>{w}</li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  h2 {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .small {
    font-size: 0.85rem;
    margin: 0;
  }
  code {
    background: var(--bg-subtle);
    padding: 0.08rem 0.35rem;
    border-radius: var(--radius-xs);
    font-size: 0.82rem;
    font-family: var(--font-mono);
    color: var(--text-2);
  }
  .subcard {
    background: var(--bg-subtle);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: var(--space-3) var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .subhead {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .subhead small {
    color: var(--muted);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .sr-file {
    display: none;
  }
  label.check {
    display: flex;
    flex-direction: row;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
    cursor: pointer;
  }
  label.check.disabled {
    opacity: 0.55;
    cursor: default;
  }
  .preview {
    border-top: 1px solid var(--line);
    padding-top: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .preview-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }
  .preview-head div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .preview-head small {
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .stats {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.85rem;
  }
  .stat {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .stat .k {
    color: var(--muted);
    min-width: 52px;
  }
  .stat .v {
    color: var(--text-2);
  }
  .pill-list {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .checks {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: var(--space-2) var(--space-3);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }
  .safety-note {
    color: var(--gold-text);
    font-size: 0.8rem;
    padding-left: 24px;
  }
  .notice {
    border-radius: var(--radius-sm);
    padding: var(--space-3);
    background: var(--panel);
    border: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 0.85rem;
  }
  .notice.ok {
    border-color: var(--green-border);
    background: var(--green-soft);
  }
  .notice.warnbox {
    border-color: var(--gold-border);
    background: var(--gold-soft);
  }
  .notice div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .notice small {
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .notice .path {
    font-family: var(--font-mono);
    font-size: 0.78rem;
  }
  .summary {
    margin: 0;
    padding-left: 18px;
    color: var(--text-2);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .warnings {
    border-top: 1px solid var(--line);
    padding-top: 6px;
  }
  .warnings ul {
    margin: 4px 0 0;
    padding-left: 18px;
    color: var(--gold-text);
    font-size: 0.82rem;
  }
  .err-text {
    margin: 0;
    color: var(--red-text);
    font-size: 0.85rem;
  }
</style>
