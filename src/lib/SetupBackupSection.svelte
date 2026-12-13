<script lang="ts">
  import { api, errText } from "./api";
  import Icon from "./Icon.svelte";
  import { app, timeAgo } from "./state.svelte";
  import { i18n, t, tSplit } from "./i18n/index.svelte";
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
  const introParts = $derived(tSplit("setup.intro", "file"));
  const chooseParts = $derived(tSplit("setup.chooseBody", "file"));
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
    if (bytes < 1024) return `${i18n.number(bytes)} B`;
    if (bytes < 1024 * 1024) return `${i18n.number(Math.max(1, Math.round(bytes / 1024)))} KB`;
    return `${i18n.number(bytes / (1024 * 1024), { maximumFractionDigits: 1, minimumFractionDigits: 1 })} MB`;
  }

  function formatDate(unix: number): string {
    if (!unix) return t("setup.unknownDate");
    return i18n.date(unix * 1000, { dateStyle: "medium", timeStyle: "short" });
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
      app.toast(t("setup.exported", { name: res.filename }));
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
        app.toast(t("setup.restoredSomeFailed", { count: res.mods_failed.length }), "err");
      } else {
        app.toast(t("setup.restored"));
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
    <Icon name="layers" size={14} />{t("setup.title")}
  </h2>
  <p class="muted small">
    {introParts[0]}<code>.bmmbackup</code>{introParts[1]}
  </p>

  <div class="subcard">
    <div class="subhead">
      <strong>{t("setup.export")}</strong>
      <small>{t("setup.exportBody")}</small>
    </div>
    <label class="check">
      <input type="checkbox" bind:checked={includeSaves} />
      {t("setup.includeSaves")}
    </label>
    <div class="actions">
      <button
        type="button"
        class="btn blue sm"
        disabled={exporting || !st?.paths.mods_dir}
        onclick={exportBackup}
      >
        {#if exporting}<span class="spinner" aria-hidden="true"></span>{t("setup.exporting")}{:else}{t("setup.exportBtn")}{/if}
      </button>
    </div>
    {#if lastExport}
      <div class="notice ok">
        <div>
          <strong>{lastExport.filename}</strong>
          <small>
            {[
              formatBytes(lastExport.size_bytes),
              t("setup.nMods", { count: lastExport.mod_count }),
              t("setup.nConfigs", { count: lastExport.config_count }),
              t("setup.nModpacks", { count: lastExport.modpack_count }),
              t("setup.nProfiles", { count: lastExport.profile_count }),
              ...(lastExport.includes_saves ? [t("setup.savesIncluded")] : []),
            ].join(" · ")}
          </small>
          <small class="path">{lastExport.path}</small>
        </div>
      </div>
    {/if}
  </div>

  <div class="subcard">
    <div class="subhead">
      <strong>{t("setup.import")}</strong>
      <small>{chooseParts[0]}<code>.bmmbackup</code>{chooseParts[1]}</small>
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
        {inspecting ? t("setup.reading") : t("setup.choose")}
      </button>
      {#if preview || inspectError || report}
        <button type="button" class="btn ghost sm" disabled={restoring} onclick={clearImport}>{t("bulk.clear")}</button>
      {/if}
    </div>

    {#if inspectError}
      <p class="err-text">{inspectError}</p>
    {/if}

    {#if preview}
      <div class="preview">
        <div class="preview-head">
          <div>
            <strong>{selectedFilename ?? t("setup.title")}</strong>
            <small>
              {t("setup.created", { date: formatDate(preview.created_at), ago: timeAgo(preview.created_at) })} · {formatBytes(
                preview.archive_bytes,
              )}
              {#if preview.active_profile}
                · {t("setup.activeProfile", { name: preview.active_profile })}
              {/if}
            </small>
          </div>
          <span class="pill" class:warn={!preview.has_saves}>
            {preview.has_saves ? t("setup.hasSaves") : t("setup.noSaves")}
          </span>
        </div>

        <div class="stats">
          <div class="stat">
            <span class="k">{t("setup.mods")}</span>
            <span class="v">
              {t("setup.modsTotal", { total: preview.total_mods, on: preview.enabled_mods })} · {t("setup.modsInstalled", { count: preview.already_installed_mods })}
              {#if preview.missing_installable_mods.length}
                · {t("setup.toInstall", { count: preview.missing_installable_mods.length })}
              {/if}
            </span>
          </div>
          <div class="stat">
            <span class="k">{t("setup.extras")}</span>
            <span class="v">
              {[
                t("setup.nConfigs", { count: preview.config_count }),
                t("setup.nProfiles", { count: preview.profile_count }),
                t("setup.nModpacks", { count: preview.modpack_count }),
                t("setup.nFavorites", { count: preview.favorites_count }),
              ].join(" · ")}
            </span>
          </div>
        </div>

        {#if preview.missing_installable_mods.length}
          <div class="pill-list">
            <small class="muted">{t("setup.willInstall")}</small>
            {#each preview.missing_installable_mods as m (m)}
              <span class="pill ts">{m}</span>
            {/each}
          </div>
        {/if}

        {#if preview.unlisted_mods.length}
          <div class="pill-list">
            <small class="muted">{t("setup.unlisted")}</small>
            {#each preview.unlisted_mods as m (m)}
              <span class="pill warn">{m}</span>
            {/each}
          </div>
        {/if}

        <div class="checks">
          <label class="check">
            <input type="checkbox" bind:checked={options.restore_settings} />
            {t("setup.optSettings", { count: preview.favorites_count })}
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_configs}
              disabled={preview.config_count === 0}
            />
            {t("setup.optConfigs", { count: preview.config_count })}
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_modpacks}
              disabled={preview.modpack_count === 0}
            />
            {t("setup.optModpacks", { count: preview.modpack_count })}
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_profiles}
              disabled={preview.profile_count === 0}
            />
            {t("setup.optProfiles", { count: preview.profile_count })}
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.install_missing_mods}
              disabled={preview.missing_installable_mods.length === 0}
            />
            {t("setup.optMissing", { count: preview.missing_installable_mods.length })}
          </label>
          <label class="check">
            <input
              type="checkbox"
              bind:checked={options.restore_enabled_states}
              disabled={preview.total_mods === 0}
            />
            {t("setup.optStates", { count: preview.total_mods })}
          </label>
          <label class="check" class:disabled={!preview.has_saves}>
            <input
              type="checkbox"
              bind:checked={options.restore_saves}
              disabled={!preview.has_saves}
            />
            {t("setup.optSaves")}
          </label>
          {#if preview.has_saves && options.restore_saves}
            <small class="safety-note">
              {t("setup.safety")}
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
            {#if restoring}<span class="spinner" aria-hidden="true"></span>{t("settings.restoring")}{:else}{t("setup.restoreSelected")}{/if}
          </button>
        </div>
      </div>
    {/if}

    {#if report}
      <div class="notice" class:ok={report.mods_failed.length === 0} class:warnbox={report.mods_failed.length > 0}>
        <strong>{t("setup.complete")}</strong>
        <ul class="summary">
          {#if report.mods_installed.length}
            <li>{t("setup.rInstalled", { count: report.mods_installed.length, names: report.mods_installed.join(", ") })}</li>
          {/if}
          {#if report.mods_failed.length}
            <li>{t("setup.rFailed", { names: report.mods_failed.join(", ") })}</li>
          {/if}
          {#if report.states_applied}
            <li>{t("setup.rStates", { count: report.states_applied })}</li>
          {/if}
          {#if report.configs_restored}
            <li>{t("setup.rConfigs", { count: report.configs_restored })}</li>
          {/if}
          {#if report.modpacks_restored}
            <li>{t("setup.rModpacks", { count: report.modpacks_restored })}</li>
          {/if}
          {#if report.profiles_restored}
            <li>{t("setup.rProfiles", { count: report.profiles_restored })}</li>
          {/if}
          {#if report.settings_restored}
            <li>{t("setup.rSettings")}</li>
          {/if}
          {#if report.saves_restored}
            <li>
              {report.safety_backup_created ? t("setup.rSavesSafety") : t("setup.rSaves")}
            </li>
          {/if}
        </ul>
        {#if report.warnings.length}
          <div class="warnings">
            <small class="muted">{t("setup.notes")}</small>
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
