<script lang="ts">
  import { api, errText } from "./api";
  import LovelyCard from "./LovelyCard.svelte";
  import { app, timeAgo } from "./state.svelte";
  import type { Backup, Settings } from "./types";
  import { updater } from "./updater.svelte";

  let s = $state<Settings | null>(null);
  let saving = $state(false);
  let togglingAutoUpdate = $state(false);
  let backingUp = $state(false);
  let restoringBusy = $state(false);
  let backups = $state<Backup[]>([]);
  let restoring = $state<string | null>(null);
  let showAllBackups = $state(false);

  async function loadBackups() {
    try {
      backups = await api.backupsList();
    } catch {
      /* ignore when no backups yet */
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

  async function backupNow() {
    if (backingUp || restoringBusy) return;
    backingUp = true;
    try {
      await api.backupNow();
      app.toast("saves backed up");
      await loadBackups();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      backingUp = false;
    }
  }

  async function restore(b: Backup) {
    if (restoringBusy || backingUp) return;
    restoringBusy = true;
    try {
      await api.backupRestore(b.file);
      app.toast("saves restored. your saves from before were backed up too, just in case.");
      restoring = null;
      await loadBackups();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      restoringBusy = false;
    }
  }

  async function toggleAutoUpdate(on: boolean) {
    if (!s || togglingAutoUpdate) return;
    const prev = s.auto_update_mods;
    s.auto_update_mods = on;
    togglingAutoUpdate = true;
    try {
      const base = app.settings ? $state.snapshot(app.settings) : $state.snapshot(s);
      await app.saveSettings({ ...base, auto_update_mods: on });
    } catch (e) {
      s.auto_update_mods = prev;
      app.toast(errText(e), "err");
    } finally {
      togglingAutoUpdate = false;
    }
  }

  $effect(() => {
    let cancelled = false;
    api
      .getSettings()
      .then((v) => {
        if (!cancelled) s = v;
      })
      .catch((e) => {
        if (!cancelled) app.toast(errText(e), "err");
      });
    return () => {
      cancelled = true;
    };
  });

  async function save() {
    if (!s || saving) return;
    saving = true;
    try {
      const snap = $state.snapshot(s);
      const clean: Settings = {
        ...snap,
        favorites: app.settings ? $state.snapshot(app.settings.favorites) : snap.favorites,
        game_dir: snap.game_dir?.trim() || null,
        mods_dir: snap.mods_dir?.trim() || null,
      };
      await app.saveSettings(clean);
      s = clean;
      app.toast("saved");
      await Promise.all([app.refreshStatus(), app.refreshInstalled(), app.loadIndex(true)]);
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      saving = false;
    }
  }

  const st = $derived(app.status);
</script>

<section>
  <h2>lovely</h2>
  <LovelyCard full />
</section>

<section>
  <h2>game</h2>
  <div class="row">
    <span class="dot" class:ok={st?.game_found}></span>
    <div>
      <strong>{st?.game_found ? "balatro found" : "balatro not found"}</strong>
      <small>{st?.paths.game_dir ?? "set the game folder below"}</small>
    </div>
  </div>
  <div class="row">
    <span class="dot" class:ok={!!st?.paths.mods_dir}></span>
    <div>
      <strong>mods folder</strong>
      <small>{st?.paths.mods_dir ?? "not found"}</small>
    </div>
  </div>
</section>

{#if s}
  <section>
    <h2>folders</h2>
    <label>game folder <small>(leave empty to auto-detect)</small>
      <input bind:value={s.game_dir} placeholder={st?.paths.game_dir ?? "…/steamapps/common/Balatro"} />
    </label>
    <label>mods folder <small>(leave empty to auto-detect)</small>
      <input bind:value={s.mods_dir} placeholder={st?.paths.mods_dir ?? "…/Balatro/Mods"} />
    </label>
  </section>

  <section>
    <h2>mod sources</h2>
    <label class="check"><input type="checkbox" bind:checked={s.use_thunderstore} /> include thunderstore mods</label>
    <details>
      <summary>advanced</summary>
      <label>prebuilt index url <input bind:value={s.index_url} /></label>
      <label>mod index repo (fallback) <input bind:value={s.bmi_repo} /></label>
    </details>
  </section>

  <button class="btn red" disabled={saving} onclick={save}>{saving ? "saving..." : "save"}</button>
{/if}

<section>
  <h2>updates</h2>
  <div class="row">
    <div>
      <strong>Balatro Mod Menu {st?.version}</strong>
      <small>{updater.update ? `${updater.update.version} is ready to install` : "checks for a new version every time it starts"}</small>
    </div>
    {#if updater.update}
      <button class="btn gold sm" disabled={updater.installing} onclick={() => updater.install()}>{updater.installing ? "updating..." : "update + restart"}</button>
    {:else}
      <button class="btn ghost sm" disabled={updater.checking} onclick={() => updater.check(true)}>{updater.checking ? "checking..." : "check now"}</button>
    {/if}
  </div>
  {#if s}
    <label class="check"><input type="checkbox" checked={s.auto_update_mods} disabled={togglingAutoUpdate} onchange={(e) => toggleAutoUpdate(e.currentTarget.checked)} /> update my mods automatically when the app starts</label>
  {/if}
</section>

<section>
  <h2>save backups</h2>
  <p class="muted small">your saves get backed up automatically before installing mods or modpacks, switching profiles, and restoring. the last 30 are kept.</p>
  <div><button class="btn ghost sm" disabled={!st?.paths.mods_dir || backingUp || restoringBusy} onclick={backupNow}>{backingUp ? "backing up..." : "back up now"}</button></div>
  {#if backups.length}
    <ul class="backups">
      {#each showAllBackups ? backups : backups.slice(0, 5) as b (b.file)}
        <li>
          <div><span>{b.label || "backup"}</span><small>{timeAgo(b.created_at)} · {Math.max(1, Math.round(b.size / 1024))} KB</small></div>
          {#if restoring === b.file}
            <button class="btn red sm" disabled={restoringBusy || backingUp} onclick={() => restore(b)}>{restoringBusy ? "restoring..." : "replace my saves?"}</button>
            <button class="btn ghost sm" disabled={restoringBusy} onclick={() => (restoring = null)}>cancel</button>
          {:else}
            <button class="btn ghost sm" disabled={restoringBusy || backingUp} onclick={() => (restoring = b.file)}>restore</button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if backups.length > 5}<button class="linkish" onclick={() => (showAllBackups = !showAllBackups)}>{showAllBackups ? "show fewer" : `show all ${backups.length}`}</button>{/if}
  {/if}
</section>

<p class="muted foot">version {st?.version} · mod list from the community Balatro Mod Index and Thunderstore</p>

<style>
  section {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 14px;
    padding: 14px 16px;
    margin-bottom: 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    max-width: 720px;
  }
  h2 {
    margin: 0;
    font-size: 0.85rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--muted);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .row div {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .row small,
  label small {
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--red);
    flex: none;
  }
  .dot.ok {
    background: var(--green);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.9rem;
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }
  details summary {
    cursor: pointer;
    color: var(--muted);
    margin-bottom: 8px;
  }
  details label {
    margin-bottom: 8px;
  }
  .small { font-size: 0.85rem; margin: 0; }
  .backups { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 6px; }
  .backups li { display: flex; align-items: center; gap: 8px; background: var(--bg-2); border-radius: 10px; padding: 8px 12px; }
  .backups li div { flex: 1; display: flex; flex-direction: column; }
  .backups small { color: var(--muted); }
  .linkish { background: none; border: none; color: var(--blue); cursor: pointer; font: inherit; text-align: left; padding: 0; }
  .foot {
    margin-top: 20px;
    font-size: 0.8rem;
  }
</style>
