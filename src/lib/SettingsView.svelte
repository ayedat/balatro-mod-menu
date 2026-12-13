<script lang="ts">
  import { api } from "./api";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import LovelyCard from "./LovelyCard.svelte";
  import PerformanceSection from "./PerformanceSection.svelte";
  import SetupBackupSection from "./SetupBackupSection.svelte";
  import { app, timeAgo } from "./state.svelte";
  import type { Backup, Settings } from "./types";
  import { updater } from "./updater.svelte";
  import { i18n, LOCALES, SYSTEM, t } from "./i18n/index.svelte";
  import { ui } from "./ui.svelte";

  let loaded = $state<Settings | null>(null);
  let gameDir = $state("");
  let modsDir = $state("");
  let useThunderstore = $state(true);
  let indexUrl = $state("");
  let bmiRepo = $state("");
  let autoUpdate = $state(false);

  let saving = $state(false);
  let autoSaveState = $state<"idle" | "saving" | "saved">("idle");
  let autoSaveTimer: ReturnType<typeof setTimeout> | null = null;

  let backups = $state<Backup[]>([]);
  let backingUp = $state(false);
  let confirmingRestore = $state<string | null>(null);
  let restoringFile = $state<string | null>(null);
  let showAllBackups = $state(false);

  const st = $derived(app.status);

  function syncForm(v: Settings) {
    loaded = v;
    gameDir = v.game_dir ?? "";
    modsDir = v.mods_dir ?? "";
    useThunderstore = v.use_thunderstore;
    indexUrl = v.index_url;
    bmiRepo = v.bmi_repo;
    autoUpdate = v.auto_update_mods;
  }

  const loadBackups = () =>
    api
      .backupsList()
      .then((b) => (backups = b))
      .catch(() => {});

  async function onSetupRestored() {
    await loadBackups();
    try {
      syncForm(await api.getSettings());
    } catch (e) {
      app.toastError(e, t("settings.reloadFailed"));
    }
  }

  $effect(() => {
    let cancelled = false;
    api
      .backupsList()
      .then((b) => {
        if (!cancelled) backups = b;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    let cancelled = false;
    api
      .getSettings()
      .then((v) => {
        if (!cancelled) syncForm(v);
      })
      .catch((e) => {
        if (!cancelled) app.toastError(e, t("settings.loadFailed"));
      });
    return () => {
      cancelled = true;
    };
  });

  const isDirty = $derived.by(() => {
    if (!loaded) return false;
    return (
      (gameDir.trim() || null) !== (loaded.game_dir?.trim() || null) ||
      (modsDir.trim() || null) !== (loaded.mods_dir?.trim() || null) ||
      useThunderstore !== loaded.use_thunderstore ||
      indexUrl.trim() !== loaded.index_url.trim() ||
      bmiRepo.trim() !== loaded.bmi_repo.trim()
    );
  });

  const hasCustomPaths = $derived(gameDir.trim().length > 0 || modsDir.trim().length > 0);

  function resetPathsToAuto() {
    gameDir = "";
    modsDir = "";
  }

  function discardChanges() {
    if (!loaded) return;
    gameDir = loaded.game_dir ?? "";
    modsDir = loaded.mods_dir ?? "";
    useThunderstore = loaded.use_thunderstore;
    indexUrl = loaded.index_url;
    bmiRepo = loaded.bmi_repo;
  }

  async function save(e?: SubmitEvent) {
    e?.preventDefault();
    if (!loaded || saving) return;
    saving = true;
    try {
      const base = app.settings ? $state.snapshot(app.settings) : loaded;
      const clean: Settings = {
        ...base,
        favorites: [...base.favorites],
        game_dir: gameDir.trim() || null,
        mods_dir: modsDir.trim() || null,
        use_thunderstore: useThunderstore,
        index_url: indexUrl.trim(),
        bmi_repo: bmiRepo.trim(),
        auto_update_mods: autoUpdate,
      };
      await app.saveSettings(clean);
      syncForm(clean);
      app.toast(t("settings.saved"), "ok");
      await Promise.all([app.refreshStatus(), app.refreshInstalled(), app.loadIndex(true)]);
    } catch (e) {
      app.toastError(e, t("settings.saveFailed"));
    } finally {
      saving = false;
    }
  }

  async function toggleAutoUpdate(on: boolean) {
    if (!loaded || autoSaveState === "saving") return;
    const prev = autoUpdate;
    autoUpdate = on;
    autoSaveState = "saving";
    if (autoSaveTimer) clearTimeout(autoSaveTimer);
    try {
      const base = app.settings ? $state.snapshot(app.settings) : loaded;
      const next: Settings = { ...base, favorites: [...base.favorites], auto_update_mods: on };
      await app.saveSettings(next);
      loaded = { ...loaded, auto_update_mods: on };
      autoSaveState = "saved";
      autoSaveTimer = setTimeout(() => {
        autoSaveState = "idle";
        autoSaveTimer = null;
      }, 2200);
    } catch (e) {
      autoUpdate = prev;
      autoSaveState = "idle";
      app.toastError(e, t("settings.prefFailed"));
    }
  }

  async function backupNow() {
    if (backingUp || restoringFile) return;
    backingUp = true;
    try {
      await api.backupNow();
      app.toast(t("settings.backedUp"), "ok");
      await loadBackups();
    } catch (e) {
      app.toastError(e, t("settings.backupFailed"));
    } finally {
      backingUp = false;
    }
  }

  async function restore(b: Backup) {
    if (restoringFile || backingUp) return;
    restoringFile = b.file;
    try {
      await api.backupRestore(b.file);
      app.toast(t("settings.restored"), {
        tone: "ok",
        detail: t("settings.restoredDetail"),
      });
      confirmingRestore = null;
      await loadBackups();
    } catch (e) {
      app.toastError(e, t("settings.restoreFailed"));
    } finally {
      restoringFile = null;
    }
  }

  function formatBackupDate(unix: number): string {
    if (!unix) return "";
    try {
      return new Intl.DateTimeFormat(i18n.locale, {
        month: "short",
        day: "numeric",
        year: "numeric",
        hour: "numeric",
        minute: "2-digit",
      }).format(new Date(unix * 1000));
    } catch {
      return "";
    }
  }

  function formatSize(bytes: number): string {
    if (bytes >= 1024 * 1024) return `${i18n.number(bytes / (1024 * 1024), { maximumFractionDigits: 1, minimumFractionDigits: 1 })} MB`;
    return `${i18n.number(Math.max(1, Math.round(bytes / 1024)))} KB`;
  }

  const lovelyPill = $derived.by(() => {
    if (app.lovely === "ok") return { tone: "ok", icon: "check-circle" as const, text: t("common.installed") };
    if (app.lovely === "update") return { tone: "warn", icon: "arrow-up-right" as const, text: t("detail.updateAvailable") };
    if (app.lovely === "missing") return { tone: "err", icon: "alert-circle" as const, text: t("settings.missing") };
    return { tone: "warn", icon: "alert-triangle" as const, text: t("settings.gameNotFound") };
  });
</script>

<div class="settings-wrap">
  <section class="section-card" aria-labelledby="sec-lang">
    <div class="sec-head">
      <h2 id="sec-lang" class="section-title">
        <Icon name="globe" size={14} />{t("settings.language")}
      </h2>
    </div>
    <div class="lang-row">
      <div class="toggle-copy">
        <strong>{t("settings.languageLabel")}</strong>
        <small class="muted">{t("settings.languageHint")}</small>
      </div>
      <select
        class="lang-select"
        aria-label={t("settings.languageLabel")}
        value={i18n.choice}
        onchange={(e) => i18n.set(e.currentTarget.value)}
      >
        <option value={SYSTEM}>{t("settings.languageSystem")}</option>
        {#each LOCALES as l (l.code)}
          <option value={l.code}>{l.name}{l.english !== l.name ? ` (${l.english})` : ""}</option>
        {/each}
      </select>
    </div>
  </section>
  <section class="plain-section" aria-labelledby="sec-lovely">
    <div class="sec-head">
      <h2 id="sec-lovely" class="section-title">
        <Icon name="zap" size={14} />{t("lovely.injector")}
      </h2>
      <span class="pill {lovelyPill.tone}">
        <Icon name={lovelyPill.icon} size={12} />{lovelyPill.text}
      </span>
    </div>
    <LovelyCard full />
  </section>

  <section class="section-card" aria-labelledby="sec-game">
    <div class="sec-head">
      <h2 id="sec-game" class="section-title">
        <Icon name="folder" size={14} />{t("settings.detected")}
      </h2>
      {#if st?.paths.platform}
        <span class="pill">{st.paths.platform}{st.paths.proton ? " · Proton" : ""}</span>
      {/if}
    </div>

    <div class="status-list">
      <div class="status-row">
        <div class="status-icon" class:ok={st?.game_found} class:err={!st?.game_found} aria-hidden="true">
          <Icon name={st?.game_found ? "check-circle" : "alert-circle"} size={17} />
        </div>
        <div class="status-copy">
          <div class="status-title-row">
            <strong>{t("settings.gameFolder")}</strong>
            <span class="pill" class:ok={st?.game_found} class:err={!st?.game_found}>
              <Icon name={st?.game_found ? "check" : "x"} size={11} />{st?.game_found ? t("settings.found") : t("settings.notFound")}
            </span>
          </div>
          <small class="mono path">{st?.paths.game_dir ?? t("settings.setGameBelow")}</small>
        </div>
      </div>

      <div class="status-row">
        <div class="status-icon" class:ok={!!st?.paths.mods_dir} class:err={!st?.paths.mods_dir} aria-hidden="true">
          <Icon name={st?.paths.mods_dir ? "check-circle" : "alert-circle"} size={17} />
        </div>
        <div class="status-copy">
          <div class="status-title-row">
            <strong>{t("folders.mods")}</strong>
            <span class="pill" class:ok={!!st?.paths.mods_dir} class:err={!st?.paths.mods_dir}>
              <Icon name={st?.paths.mods_dir ? "check" : "x"} size={11} />{st?.paths.mods_dir ? t("settings.found") : t("settings.notFound")}
            </span>
          </div>
          <small class="mono path">{st?.paths.mods_dir ?? t("settings.setModsBelow")}</small>
        </div>
      </div>
    </div>
  </section>

  <PerformanceSection />

  {#if loaded}
    <form class="section-card prefs-form" onsubmit={save} aria-labelledby="sec-prefs">
      <div class="sec-head">
        <h2 id="sec-prefs" class="section-title">
          <Icon name="sliders" size={14} />{t("settings.prefs")}
        </h2>
        {#if isDirty}
          <span class="pill warn"><Icon name="alert-circle" size={12} />{t("settings.unsaved")}</span>
        {:else}
          <span class="pill ok"><Icon name="check" size={11} />{t("settings.savedPill")}</span>
        {/if}
      </div>

      <div class="sub-group">
        <div class="sub-group-head">
          <h3>{t("settings.pathOverrides")}</h3>
          <button
            type="button"
            class="btn ghost sm"
            disabled={!hasCustomPaths || saving}
            onclick={resetPathsToAuto}
          >
            <Icon name="rotate-ccw" size={13} />{t("settings.resetAuto")}
          </button>
        </div>

        <label class="field">
          <span class="field-label">{t("folders.game")} <small class="muted">{t("settings.autoHint")}</small></span>
          <input
            type="text"
            class="mono"
            bind:value={gameDir}
            placeholder={st?.paths.game_dir ?? "…/steamapps/common/Balatro"}
          />
        </label>

        <label class="field">
          <span class="field-label">{t("folders.mods")} <small class="muted">{t("settings.autoHint")}</small></span>
          <input
            type="text"
            class="mono"
            bind:value={modsDir}
            placeholder={st?.paths.mods_dir ?? "…/Balatro/Mods"}
          />
        </label>
      </div>

      <div class="divider"></div>

      <div class="sub-group">
        <h3>{t("settings.sources")}</h3>
        <div class="toggle-row">
          <label class="switch">
            <input
              type="checkbox"
              role="switch"
              aria-checked={useThunderstore}
              aria-label={t("settings.thunderstore")}
              bind:checked={useThunderstore}
            />
            <span></span>
          </label>
          <div class="toggle-copy">
            <strong>{t("settings.thunderstore")}</strong>
            <small class="muted">{t("settings.thunderstoreBody")}</small>
          </div>
        </div>

        <details class="advanced">
          <summary>
            <Icon name="globe" size={14} />{t("settings.advanced")}
          </summary>
          <div class="advanced-fields">
            <label class="field">
              <span class="field-label">{t("settings.indexUrl")}</span>
              <input type="text" class="mono" bind:value={indexUrl} />
            </label>
            <label class="field">
              <span class="field-label">{t("settings.bmiRepo")}</span>
              <input type="text" class="mono" bind:value={bmiRepo} />
            </label>
          </div>
        </details>
      </div>

      <div class="save-bar" class:dirty={isDirty}>
        <div class="save-status" role="status" aria-live="polite">
          {#if isDirty}
            <Icon name="alert-triangle" size={15} />
            <span>{t("settings.unsavedBody")}</span>
          {:else}
            <Icon name="check-circle" size={15} />
            <span>{t("settings.upToDate")}</span>
          {/if}
        </div>
        <div class="save-actions">
          {#if isDirty}
            <button type="button" class="btn ghost sm" disabled={saving} onclick={discardChanges}>
              {t("settings.discard")}
            </button>
          {/if}
          <button type="submit" class="btn red sm" disabled={saving || !isDirty} aria-busy={saving}>
            {#if saving}
              <span class="spinner" aria-hidden="true"></span>{t("common.saving")}
            {:else}
              <Icon name="save" size={14} />{t("settings.saveChanges")}
            {/if}
          </button>
        </div>
      </div>
    </form>
  {/if}

  <section class="section-card" aria-labelledby="sec-updates">
    <div class="sec-head">
      <h2 id="sec-updates" class="section-title">
        <Icon name="refresh" size={14} />{t("installed.updates")}
      </h2>
      {#if updater.update}
        <span class="pill warn"><Icon name="sparkles" size={12} />{t("settings.versionReady", { version: updater.update.version })}</span>
      {:else if st?.version}
        <span class="pill mono">v{st.version}</span>
      {/if}
    </div>

    <div class="update-row">
      <div class="update-copy">
        <strong>Balatro Mod Menu {st?.version ? `v${st.version}` : ""}</strong>
        <small class="muted">
          {updater.update
            ? t("settings.updateReady", { version: updater.update.version })
            : t("settings.autoCheck")}
        </small>
      </div>
      {#if updater.update}
        <button
          type="button"
          class="btn gold sm"
          disabled={updater.installing}
          aria-busy={updater.installing}
          onclick={() => updater.install()}
        >
          {#if updater.installing}
            <span class="spinner" aria-hidden="true"></span>{t("common.updating")}
          {:else}
            <Icon name="download" size={14} />{t("appUpdate.install")}
          {/if}
        </button>
      {:else}
        <button
          type="button"
          class="btn ghost sm"
          disabled={updater.checking}
          aria-busy={updater.checking}
          onclick={() => updater.check(true)}
        >
          {#if updater.checking}
            <span class="spinner" aria-hidden="true"></span>{t("settings.checking")}
          {:else}
            <Icon name="refresh" size={14} />{t("settings.checkNow")}
          {/if}
        </button>
      {/if}
    </div>

    {#if updater.installing}
      <div
        class="progress-track"
        role="progressbar"
        aria-label={t("appUpdate.progress")}
        aria-valuemin="0"
        aria-valuemax="100"
        aria-valuenow={Math.round(updater.progress * 100)}
      >
        <div
          class="progress-fill gold"
          class:indeterminate={updater.progress <= 0}
          style={updater.progress > 0 ? `width: ${Math.round(updater.progress * 100)}%` : undefined}
        ></div>
      </div>
    {/if}

    {#if loaded}
      <div class="divider"></div>
      <div class="toggle-row instant">
        <label class="switch">
          <input
            type="checkbox"
            role="switch"
            aria-checked={autoUpdate}
            aria-label={t("settings.autoUpdate")}
            checked={autoUpdate}
            disabled={autoSaveState === "saving"}
            onchange={(e) => toggleAutoUpdate(e.currentTarget.checked)}
          />
          <span></span>
        </label>
        <div class="toggle-copy">
          <div class="instant-title">
            <strong>{t("settings.autoUpdate")}</strong>
            <span class="instant-status" role="status" aria-live="polite">
              {#if autoSaveState === "saving"}
                <span class="pill info"><span class="spinner" aria-hidden="true"></span>{t("common.saving")}</span>
              {:else if autoSaveState === "saved"}
                <span class="pill ok"><Icon name="check" size={11} />{t("settings.savedPill")}</span>
              {:else}
                <span class="muted instant-hint">{t("settings.savesInstantly")}</span>
              {/if}
            </span>
          </div>
          <small class="muted">{t("settings.autoUpdateBody")}</small>
        </div>
      </div>
    {/if}
  </section>

  <section class="section-card" aria-labelledby="sec-backups">
    <div class="sec-head">
      <h2 id="sec-backups" class="section-title">
        <Icon name="save" size={14} />{t("settings.backups")}
      </h2>
      <button
        type="button"
        class="btn ghost sm"
        disabled={!st?.paths.mods_dir || backingUp || restoringFile !== null}
        aria-busy={backingUp}
        onclick={backupNow}
      >
        {#if backingUp}
          <span class="spinner" aria-hidden="true"></span>{t("settings.backingUp")}
        {:else}
          <Icon name="plus" size={14} />{t("settings.backUpNow")}
        {/if}
      </button>
    </div>

    <p class="muted small">
      {t("settings.backupsBody")}
    </p>

    {#if backups.length === 0}
      <EmptyState
        compact
        icon="save"
        title={t("settings.noBackups")}
        description={t("settings.noBackupsBody")}
      />
    {:else}
      <ul class="backups">
        {#each showAllBackups ? backups : backups.slice(0, 5) as b (b.file)}
          {@const isRestoring = restoringFile === b.file}
          <li>
            <div class="backup-info">
              <span class="backup-label">{b.label || t("settings.manualBackup")}</span>
              <small class="backup-meta">
                <Icon name="clock" size={12} />
                <span>{formatBackupDate(b.created_at)}</span>
                <span class="sep">·</span>
                <span>{timeAgo(b.created_at)}</span>
                <span class="sep">·</span>
                <span class="mono">{formatSize(b.size)}</span>
              </small>
            </div>
            <div class="backup-acts">
              {#if confirmingRestore === b.file}
                <div class="restore-confirm" role="alertdialog" aria-label={t("settings.confirmRestore", { name: b.label || t("settings.manualBackup") })}>
                  <button
                    class="btn danger sm"
                    disabled={isRestoring}
                    aria-busy={isRestoring}
                    onclick={() => restore(b)}
                  >
                    {#if isRestoring}
                      <span class="spinner" aria-hidden="true"></span>{t("settings.restoring")}
                    {:else}
                      <Icon name="rotate-ccw" size={13} />{t("settings.replaceSaves")}
                    {/if}
                  </button>
                  <button class="btn ghost sm" disabled={isRestoring} onclick={() => (confirmingRestore = null)}>
                    {t("common.cancel")}
                  </button>
                </div>
              {:else}
                <button
                  class="btn ghost sm"
                  disabled={restoringFile !== null || backingUp}
                  onclick={() => (confirmingRestore = b.file)}
                >
                  <Icon name="rotate-ccw" size={13} />{t("settings.restore")}
                </button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
      {#if backups.length > 5}
        <button class="linkish" onclick={() => (showAllBackups = !showAllBackups)}>
          {showAllBackups ? t("settings.fewerBackups") : t("settings.allBackups", { count: backups.length })}
        </button>
      {/if}
    {/if}
  </section>

  <SetupBackupSection onrestored={onSetupRestored} />

  <section class="section-card" aria-labelledby="sec-help">
    <div class="sec-head">
      <h2 id="sec-help" class="section-title">
        <Icon name="info" size={14} />{t("help.title")}
      </h2>
    </div>
    <div class="update-row">
      <div class="update-copy">
        <strong>{t("help.welcome")}</strong>
        <small class="muted">{t("help.welcomeBody")}</small>
      </div>
      <button type="button" class="btn ghost sm" onclick={() => ui.openWelcome()}>
        <Icon name="sparkles" size={13} />{t("help.welcomeOpen")}
      </button>
    </div>
    <div class="update-row">
      <div class="update-copy">
        <strong>{t("help.keys")}</strong>
        <small class="muted">{t("help.keysBody")}</small>
      </div>
      <button type="button" class="btn ghost sm" onclick={() => ui.toggleShortcuts(true)}>
        <Icon name="zap" size={13} />{t("help.keysOpen")}
      </button>
    </div>
  </section>

  <p class="muted foot">
    Balatro Mod Menu {st?.version ? `v${st.version}` : ""} · {t("settings.footer")}
  </p>
</div>

<style>
  .lang-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px 18px;
    flex-wrap: wrap;
  }
  .lang-select {
    min-width: 220px;
  }
  .settings-wrap {
    max-width: 820px;
    margin-inline: auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .plain-section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .section-card {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .sec-head :global(.section-title) {
    display: inline-flex;
    align-items: center;
    gap: 7px;
  }

  /* Detected status rows */
  .status-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .status-row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-3);
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--bg-2);
    border: 1px solid var(--line);
  }
  .status-icon {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    display: grid;
    place-items: center;
    flex: none;
  }
  .status-icon.ok {
    background: var(--green-soft);
    color: var(--green-text);
    border: 1px solid var(--green-border);
  }
  .status-icon.err {
    background: var(--red-soft);
    color: var(--red-text);
    border: 1px solid var(--red-border);
  }
  .status-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .status-title-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }
  .status-title-row strong {
    font-size: 0.92rem;
  }
  .path {
    color: var(--muted);
    font-size: 0.8rem;
    overflow-wrap: anywhere;
  }

  /* Preferences form */
  .sub-group {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .sub-group-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
  }
  .sub-group h3 {
    margin: 0;
    font-size: 0.92rem;
    font-weight: 700;
    color: var(--text);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .field-label {
    font-size: 0.84rem;
    font-weight: 600;
    color: var(--text-2);
  }
  .field-label small {
    font-weight: 400;
  }
  .field input {
    width: 100%;
    font-size: 0.86rem;
  }

  .divider {
    height: 1px;
    background: var(--line);
    margin: 2px 0;
  }

  .toggle-row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-3);
  }
  .toggle-copy {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .toggle-copy strong {
    font-size: 0.92rem;
  }
  .toggle-copy small {
    font-size: 0.82rem;
  }

  .advanced {
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: 8px 12px;
  }
  .advanced summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    font-size: 0.84rem;
    font-weight: 600;
    color: var(--text-2);
    user-select: none;
  }
  .advanced summary:hover {
    color: var(--text);
  }
  .advanced-fields {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    margin-top: var(--space-3);
    padding-top: var(--space-3);
    border-top: 1px solid var(--line-subtle);
  }

  .save-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
    padding: 10px 14px;
    margin-top: 2px;
    border-radius: var(--radius-md);
    background: var(--bg-2);
    border: 1px solid var(--line);
    transition:
      border-color var(--dur-fast) var(--ease-out),
      background-color var(--dur-fast) var(--ease-out);
  }
  .save-bar.dirty {
    background: var(--gold-soft);
    border-color: var(--gold-border);
  }
  .save-status {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 0.84rem;
    color: var(--muted);
  }
  .save-bar.dirty .save-status {
    color: var(--gold-text);
    font-weight: 600;
  }
  .save-actions {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  /* Updates section */
  .update-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }
  .update-copy {
    flex: 1;
    min-width: 200px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .update-copy strong {
    font-size: 0.94rem;
  }
  .update-copy small {
    font-size: 0.82rem;
  }

  .instant-title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
  }
  .instant-hint {
    font-size: 0.74rem;
  }

  /* Backups section */
  .small {
    font-size: 0.84rem;
    margin: 0;
  }
  .backups {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .backups li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: 10px 12px;
    flex-wrap: wrap;
  }
  .backup-info {
    flex: 1 1 220px;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .backup-label {
    font-weight: 600;
    font-size: 0.9rem;
    overflow-wrap: anywhere;
  }
  .backup-meta {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    flex-wrap: wrap;
    color: var(--muted);
    font-size: 0.78rem;
  }
  .backup-meta .sep {
    opacity: 0.55;
  }
  .backup-acts,
  .restore-confirm {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }

  .linkish {
    background: none;
    border: none;
    color: var(--blue-text);
    cursor: pointer;
    font: inherit;
    font-size: 0.84rem;
    font-weight: 600;
    text-align: left;
    padding: 2px 0;
    align-self: flex-start;
  }
  .linkish:hover {
    text-decoration: underline;
  }

  .foot {
    margin: var(--space-2) 0 0;
    font-size: 0.78rem;
    text-align: center;
  }

  @media (max-width: 760px) {
    .save-bar {
      flex-direction: column;
      align-items: stretch;
    }
    .save-actions {
      justify-content: flex-end;
    }
    .backups li {
      align-items: flex-start;
    }
    .backup-acts {
      width: 100%;
      justify-content: flex-end;
    }
  }
</style>
