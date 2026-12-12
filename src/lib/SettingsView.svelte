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
  import { h } from "./help-strings";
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
      app.toastError(e, "Couldn't reload settings");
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
        if (!cancelled) app.toastError(e, "Couldn't load settings");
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
      app.toast("Settings saved", "ok");
      await Promise.all([app.refreshStatus(), app.refreshInstalled(), app.loadIndex(true)]);
    } catch (e) {
      app.toastError(e, "Couldn't save settings");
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
      app.toastError(e, "Couldn't update preference");
    }
  }

  async function backupNow() {
    if (backingUp || restoringFile) return;
    backingUp = true;
    try {
      await api.backupNow();
      app.toast("Saves backed up", "ok");
      await loadBackups();
    } catch (e) {
      app.toastError(e, "Backup failed");
    } finally {
      backingUp = false;
    }
  }

  async function restore(b: Backup) {
    if (restoringFile || backingUp) return;
    restoringFile = b.file;
    try {
      await api.backupRestore(b.file);
      app.toast("Saves restored", {
        tone: "ok",
        detail: "Your previous saves were backed up automatically first.",
      });
      confirmingRestore = null;
      await loadBackups();
    } catch (e) {
      app.toastError(e, "Restore failed");
    } finally {
      restoringFile = null;
    }
  }

  function formatBackupDate(unix: number): string {
    if (!unix) return "";
    try {
      return new Intl.DateTimeFormat(undefined, {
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
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  const lovelyPill = $derived.by(() => {
    if (app.lovely === "ok") return { tone: "ok", icon: "check-circle" as const, text: "Installed" };
    if (app.lovely === "update") return { tone: "warn", icon: "arrow-up-right" as const, text: "Update available" };
    if (app.lovely === "missing") return { tone: "err", icon: "alert-circle" as const, text: "Missing" };
    return { tone: "warn", icon: "alert-triangle" as const, text: "Game not found" };
  });
</script>

<div class="settings-wrap">
  <section class="plain-section" aria-labelledby="sec-lovely">
    <div class="sec-head">
      <h2 id="sec-lovely" class="section-title">
        <Icon name="zap" size={14} />Lovely injector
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
        <Icon name="folder" size={14} />Detected installation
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
            <strong>Balatro game folder</strong>
            <span class="pill" class:ok={st?.game_found} class:err={!st?.game_found}>
              <Icon name={st?.game_found ? "check" : "x"} size={11} />{st?.game_found ? "Found" : "Not found"}
            </span>
          </div>
          <small class="mono path">{st?.paths.game_dir ?? "Set the game folder in Preferences below"}</small>
        </div>
      </div>

      <div class="status-row">
        <div class="status-icon" class:ok={!!st?.paths.mods_dir} class:err={!st?.paths.mods_dir} aria-hidden="true">
          <Icon name={st?.paths.mods_dir ? "check-circle" : "alert-circle"} size={17} />
        </div>
        <div class="status-copy">
          <div class="status-title-row">
            <strong>Mods folder</strong>
            <span class="pill" class:ok={!!st?.paths.mods_dir} class:err={!st?.paths.mods_dir}>
              <Icon name={st?.paths.mods_dir ? "check" : "x"} size={11} />{st?.paths.mods_dir ? "Found" : "Not found"}
            </span>
          </div>
          <small class="mono path">{st?.paths.mods_dir ?? "Set the Mods folder in Preferences below"}</small>
        </div>
      </div>
    </div>
  </section>

  <PerformanceSection />

  {#if loaded}
    <form class="section-card prefs-form" onsubmit={save} aria-labelledby="sec-prefs">
      <div class="sec-head">
        <h2 id="sec-prefs" class="section-title">
          <Icon name="sliders" size={14} />Folders &amp; mod sources
        </h2>
        {#if isDirty}
          <span class="pill warn"><Icon name="alert-circle" size={12} />Unsaved changes</span>
        {:else}
          <span class="pill ok"><Icon name="check" size={11} />Saved</span>
        {/if}
      </div>

      <div class="sub-group">
        <div class="sub-group-head">
          <h3>Path overrides</h3>
          <button
            type="button"
            class="btn ghost sm"
            disabled={!hasCustomPaths || saving}
            onclick={resetPathsToAuto}
          >
            <Icon name="rotate-ccw" size={13} />Reset to auto-detect
          </button>
        </div>

        <label class="field">
          <span class="field-label">Game folder <small class="muted">(leave empty to auto-detect)</small></span>
          <input
            type="text"
            class="mono"
            bind:value={gameDir}
            placeholder={st?.paths.game_dir ?? "…/steamapps/common/Balatro"}
          />
        </label>

        <label class="field">
          <span class="field-label">Mods folder <small class="muted">(leave empty to auto-detect)</small></span>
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
        <h3>Mod sources</h3>
        <div class="toggle-row">
          <label class="switch">
            <input
              type="checkbox"
              role="switch"
              aria-checked={useThunderstore}
              aria-label="Include Thunderstore mods"
              bind:checked={useThunderstore}
            />
            <span></span>
          </label>
          <div class="toggle-copy">
            <strong>Include Thunderstore mods</strong>
            <small class="muted">Show community mods hosted on Thunderstore alongside the Balatro Mod Index.</small>
          </div>
        </div>

        <details class="advanced">
          <summary>
            <Icon name="globe" size={14} />Advanced index endpoints
          </summary>
          <div class="advanced-fields">
            <label class="field">
              <span class="field-label">Prebuilt index URL</span>
              <input type="text" class="mono" bind:value={indexUrl} />
            </label>
            <label class="field">
              <span class="field-label">Mod index repo (fallback)</span>
              <input type="text" class="mono" bind:value={bmiRepo} />
            </label>
          </div>
        </details>
      </div>

      <div class="save-bar" class:dirty={isDirty}>
        <div class="save-status" role="status" aria-live="polite">
          {#if isDirty}
            <Icon name="alert-triangle" size={15} />
            <span>You have unsaved folder or source changes.</span>
          {:else}
            <Icon name="check-circle" size={15} />
            <span>All folder and source settings are up to date.</span>
          {/if}
        </div>
        <div class="save-actions">
          {#if isDirty}
            <button type="button" class="btn ghost sm" disabled={saving} onclick={discardChanges}>
              Discard
            </button>
          {/if}
          <button type="submit" class="btn red sm" disabled={saving || !isDirty} aria-busy={saving}>
            {#if saving}
              <span class="spinner" aria-hidden="true"></span>Saving…
            {:else}
              <Icon name="save" size={14} />Save changes
            {/if}
          </button>
        </div>
      </div>
    </form>
  {/if}

  <section class="section-card" aria-labelledby="sec-updates">
    <div class="sec-head">
      <h2 id="sec-updates" class="section-title">
        <Icon name="refresh" size={14} />Updates
      </h2>
      {#if updater.update}
        <span class="pill warn"><Icon name="sparkles" size={12} />{updater.update.version} ready</span>
      {:else if st?.version}
        <span class="pill mono">v{st.version}</span>
      {/if}
    </div>

    <div class="update-row">
      <div class="update-copy">
        <strong>Balatro Mod Menu {st?.version ? `v${st.version}` : ""}</strong>
        <small class="muted">
          {updater.update
            ? `Version ${updater.update.version} is ready to download and install.`
            : "Checks for a new app release automatically on startup."}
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
            <span class="spinner" aria-hidden="true"></span>Updating…
          {:else}
            <Icon name="download" size={14} />Update + restart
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
            <span class="spinner" aria-hidden="true"></span>Checking…
          {:else}
            <Icon name="refresh" size={14} />Check now
          {/if}
        </button>
      {/if}
    </div>

    {#if updater.installing}
      <div
        class="progress-track"
        role="progressbar"
        aria-label="App update progress"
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
            aria-label="Automatically update mods on launch"
            checked={autoUpdate}
            disabled={autoSaveState === "saving"}
            onchange={(e) => toggleAutoUpdate(e.currentTarget.checked)}
          />
          <span></span>
        </label>
        <div class="toggle-copy">
          <div class="instant-title">
            <strong>Auto-update mods on launch</strong>
            <span class="instant-status" role="status" aria-live="polite">
              {#if autoSaveState === "saving"}
                <span class="pill info"><span class="spinner" aria-hidden="true"></span>Saving…</span>
              {:else if autoSaveState === "saved"}
                <span class="pill ok"><Icon name="check" size={11} />Saved</span>
              {:else}
                <span class="muted instant-hint">Saves instantly</span>
              {/if}
            </span>
          </div>
          <small class="muted">Automatically download newer versions of installed mods when Balatro Mod Menu opens.</small>
        </div>
      </div>
    {/if}
  </section>

  <section class="section-card" aria-labelledby="sec-backups">
    <div class="sec-head">
      <h2 id="sec-backups" class="section-title">
        <Icon name="save" size={14} />Save backups
      </h2>
      <button
        type="button"
        class="btn ghost sm"
        disabled={!st?.paths.mods_dir || backingUp || restoringFile !== null}
        aria-busy={backingUp}
        onclick={backupNow}
      >
        {#if backingUp}
          <span class="spinner" aria-hidden="true"></span>Backing up…
        {:else}
          <Icon name="plus" size={14} />Back up now
        {/if}
      </button>
    </div>

    <p class="muted small">
      Your saves are backed up automatically before installing mods or modpacks, switching profiles, and restoring. The 30 most recent backups are kept.
    </p>

    {#if backups.length === 0}
      <EmptyState
        compact
        icon="save"
        title="No save backups yet"
        description="Click 'Back up now' to create a snapshot of your Balatro saves, or install a mod to trigger an automatic backup."
      />
    {:else}
      <ul class="backups">
        {#each showAllBackups ? backups : backups.slice(0, 5) as b (b.file)}
          {@const isRestoring = restoringFile === b.file}
          <li>
            <div class="backup-info">
              <span class="backup-label">{b.label || "Manual backup"}</span>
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
                <div class="restore-confirm" role="alertdialog" aria-label="Confirm restoring backup {b.label || 'backup'}">
                  <button
                    class="btn danger sm"
                    disabled={isRestoring}
                    aria-busy={isRestoring}
                    onclick={() => restore(b)}
                  >
                    {#if isRestoring}
                      <span class="spinner" aria-hidden="true"></span>Restoring…
                    {:else}
                      <Icon name="rotate-ccw" size={13} />Replace saves
                    {/if}
                  </button>
                  <button class="btn ghost sm" disabled={isRestoring} onclick={() => (confirmingRestore = null)}>
                    Cancel
                  </button>
                </div>
              {:else}
                <button
                  class="btn ghost sm"
                  disabled={restoringFile !== null || backingUp}
                  onclick={() => (confirmingRestore = b.file)}
                >
                  <Icon name="rotate-ccw" size={13} />Restore
                </button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
      {#if backups.length > 5}
        <button class="linkish" onclick={() => (showAllBackups = !showAllBackups)}>
          {showAllBackups ? "Show fewer backups" : `Show all ${backups.length} backups`}
        </button>
      {/if}
    {/if}
  </section>

  <SetupBackupSection onrestored={onSetupRestored} />

  <section class="section-card" aria-labelledby="sec-help">
    <div class="sec-head">
      <h2 id="sec-help" class="section-title">
        <Icon name="info" size={14} />{h("help.title")}
      </h2>
    </div>
    <div class="update-row">
      <div class="update-copy">
        <strong>{h("help.welcome")}</strong>
        <small class="muted">{h("help.welcomeBody")}</small>
      </div>
      <button type="button" class="btn ghost sm" onclick={() => ui.openWelcome()}>
        <Icon name="sparkles" size={13} />{h("help.welcomeOpen")}
      </button>
    </div>
    <div class="update-row">
      <div class="update-copy">
        <strong>{h("help.keys")}</strong>
        <small class="muted">{h("help.keysBody")}</small>
      </div>
      <button type="button" class="btn ghost sm" onclick={() => ui.toggleShortcuts(true)}>
        <Icon name="zap" size={13} />{h("help.keysOpen")}
      </button>
    </div>
  </section>

  <p class="muted foot">
    Balatro Mod Menu {st?.version ? `v${st.version}` : ""} · Mod list from the community Balatro Mod Index and Thunderstore
  </p>
</div>

<style>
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
