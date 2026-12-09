<script lang="ts">
  import { api, errText } from "./api";
  import { app } from "./state.svelte";
  import type { Settings } from "./types";

  let s = $state<Settings | null>(null);
  let saving = $state(false);
  let lovelyBusy = $state(false);

  $effect(() => {
    api.getSettings().then((v) => (s = v));
  });

  async function save() {
    if (!s) return;
    saving = true;
    try {
      const clean = { ...s, game_dir: s.game_dir?.trim() || null, mods_dir: s.mods_dir?.trim() || null };
      await api.saveSettings(clean);
      app.toast("saved");
      await Promise.all([app.refreshStatus(), app.refreshInstalled(), app.loadIndex(true)]);
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      saving = false;
    }
  }

  async function lovely() {
    lovelyBusy = true;
    try {
      const r = await api.installLovely();
      app.toast(r.note ? `lovely installed. ${r.note}` : "lovely installed");
      await app.refreshStatus();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      lovelyBusy = false;
    }
  }

  const st = $derived(app.status);
</script>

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
    <span class="dot" class:ok={st?.lovely?.installed}></span>
    <div>
      <strong>lovely injector {st?.lovely?.installed ? "installed" : "not installed"}</strong>
      <small>mods need this to load. {st?.lovely?.note ?? ""}</small>
    </div>
    <button class="btn {st?.lovely?.installed ? 'ghost' : 'red'} sm" disabled={!st?.game_found || lovelyBusy} onclick={lovely}>
      {lovelyBusy ? "installing..." : st?.lovely?.installed ? "reinstall" : "install"}
    </button>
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
  .foot {
    margin-top: 20px;
    font-size: 0.8rem;
  }
</style>
