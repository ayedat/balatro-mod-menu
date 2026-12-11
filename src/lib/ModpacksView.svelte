<script lang="ts">
  import { api, errText } from "./api";
  import { app } from "./state.svelte";
  import type { Modpack, PackMod } from "./types";

  let packs = $state<Modpack[]>([]);
  let mode = $state<"list" | "edit" | "import">("list");
  let draft = $state<Modpack | null>(null);
  let skipped = $state<string[]>([]);
  let search = $state("");
  let importText = $state("");
  let preview = $state<Modpack | null>(null);
  let exclusive = $state(true);
  let busy = $state<string | null>(null);
  let saving = $state(false);
  let copied = $state<string | null>(null);
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;
  let parseReq = 0;

  async function refresh() {
    try {
      packs = await api.packsList();
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }
  $effect(() => {
    let cancelled = false;
    api
      .packsList()
      .then((list) => {
        if (!cancelled) packs = list;
      })
      .catch((e) => {
        if (!cancelled) app.toast(errText(e), "err");
      });
    return () => {
      cancelled = true;
      if (copiedTimer) clearTimeout(copiedTimer);
    };
  });

  async function newPack() {
    try {
      const r = await api.packFromInstalled("", true);
      draft = r.pack;
      skipped = r.skipped;
      mode = "edit";
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }

  function editPack(p: Modpack) {
    draft = structuredClone($state.snapshot(p));
    skipped = [];
    mode = "edit";
  }

  async function save() {
    if (!draft || saving) return;
    saving = true;
    try {
      await api.packSave($state.snapshot(draft));
      app.toast(`saved ${draft.name}`);
      mode = "list";
      await refresh();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      saving = false;
    }
  }

  async function savePreview() {
    if (!preview || saving) return;
    saving = true;
    try {
      await api.packSave($state.snapshot(preview));
      await refresh();
      app.toast("saved to your modpacks");
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      saving = false;
    }
  }

  function addMod(id: string) {
    const m = app.byId.get(id);
    if (!draft || !m || draft.mods.some((x) => x.id === id)) return;
    draft.mods.push({ id, title: m.title, version: m.version });
    search = "";
  }

  const results = $derived.by(() => {
    const q = search.trim().toLowerCase();
    if (!q || !app.index) return [];
    return app.index.mods.filter((m) => m.title.toLowerCase().includes(q) && !draft?.mods.some((x) => x.id === m.id)).slice(0, 8);
  });

  async function share(p: Modpack) {
    try {
      const code = await api.packCode($state.snapshot(p));
      await navigator.clipboard.writeText(code);
      copied = p.name;
      if (copiedTimer) clearTimeout(copiedTimer);
      copiedTimer = setTimeout(() => {
        copied = null;
        copiedTimer = null;
      }, 2500);
      app.toast(`copied the share code for ${p.name}. paste it anywhere (discord, etc)`);
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }

  async function exportFile(p: Modpack) {
    try {
      const path = await api.packExportFile($state.snapshot(p));
      app.toast(`saved ${path}`);
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }

  async function install(p: Modpack) {
    if (busy !== null) return;
    busy = p.name;
    try {
      app.packReport(p.name, await api.packInstall($state.snapshot(p), exclusive));
      mode = "list";
      preview = null;
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      busy = null;
      await app.refreshInstalled();
    }
  }

  async function remove(p: Modpack) {
    await api.packDelete(p.name).catch((e) => app.toast(errText(e), "err"));
    await refresh();
  }

  async function readImport(text: string) {
    const req = ++parseReq;
    try {
      const parsed = await api.packParse(text);
      if (req === parseReq) preview = parsed;
    } catch (e) {
      if (req === parseReq) {
        preview = null;
        app.toast(errText(e), "err");
      }
    }
  }

  async function onFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = "";
    if (!f) return;
    try {
      await readImport(await f.text());
    } catch (err) {
      app.toast(errText(err), "err");
    }
  }

  const known = (m: PackMod) => app.byId.has(m.id) || m.id.startsWith("url:");
  const isInstalled = (m: PackMod) => app.installedById.has(m.id);
</script>

{#if mode === "list"}
  <div class="bar">
    <p class="muted">modpacks are a list of mods you can install in one go, or share with friends.</p>
    <div class="actions">
      <button class="btn ghost" onclick={() => { mode = "import"; preview = null; importText = ""; }}>import</button>
      <button class="btn red" disabled={!app.status?.paths.mods_dir} onclick={newPack}>+ new modpack</button>
    </div>
  </div>
  {#if packs.length === 0}
    <div class="empty">
      <p>no modpacks yet.</p>
      <p class="muted">make one from the mods you have on right now, or import one someone shared.</p>
    </div>
  {:else}
    <div class="grid">
      {#each packs as p (p.name)}
        <div class="pack">
          <h3>{p.name}</h3>
          {#if p.description}<p class="desc">{p.description}</p>{/if}
          <p class="muted small">{p.mods.length} mods · {p.mods.slice(0, 4).map((m) => m.title).join(", ")}{p.mods.length > 4 ? "…" : ""}</p>
          <div class="row">
            <button class="btn red sm" disabled={busy !== null || !app.status?.paths.mods_dir} onclick={() => install(p)}>
              {busy === p.name ? "installing..." : "install"}
            </button>
            <button class="btn blue sm" onclick={() => share(p)}>{copied === p.name ? "copied ✓" : "share code"}</button>
            <button class="btn ghost sm" onclick={() => exportFile(p)}>save file</button>
            <button class="btn ghost sm" onclick={() => editPack(p)}>edit</button>
            <button class="btn ghost sm" onclick={() => remove(p)}>delete</button>
          </div>
        </div>
      {/each}
    </div>
    <label class="check"><input type="checkbox" bind:checked={exclusive} /> when installing a pack, turn off mods that aren't in it (nothing gets deleted)</label>
  {/if}
{:else if mode === "edit" && draft}
  <div class="editor">
    <label>name <input bind:value={draft.name} placeholder="my cryptid run" /></label>
    <label>description <input bind:value={draft.description} placeholder="optional" /></label>
    <label>made by <input bind:value={draft.author} placeholder="optional" /></label>
    <h4>mods ({draft.mods.length})</h4>
    <ul>
      {#each draft.mods as m, i (m.id)}
        <li>
          <span>{m.title}</span>
          {#if !known(m)}<span class="pill warn">not in the mod list</span>{/if}
          <button class="btn ghost sm" onclick={() => draft!.mods.splice(i, 1)}>remove</button>
        </li>
      {/each}
    </ul>
    {#if skipped.length}
      <p class="muted small">left out (added by hand, so there's no download for them): {skipped.join(", ")}</p>
    {/if}
    <div class="add">
      <input placeholder="add a mod: search the mod list..." bind:value={search} />
      {#if results.length}
        <div class="results">
          {#each results as r (r.id)}
            <button onclick={() => addMod(r.id)}>{r.title} <small>by {r.author}</small></button>
          {/each}
        </div>
      {/if}
    </div>
    <div class="row end">
      <button class="btn ghost" onclick={() => (mode = "list")}>cancel</button>
      <button class="btn red" disabled={saving || !draft.name.trim() || !draft.mods.length} onclick={save}>{saving ? "saving..." : "save modpack"}</button>
    </div>
  </div>
{:else if mode === "import"}
  <div class="editor">
    <h4>import a modpack</h4>
    <textarea rows="3" placeholder="paste a share code (starts with BMM1-)" bind:value={importText}></textarea>
    <div class="row">
      <button class="btn blue" disabled={!importText.trim()} onclick={() => readImport(importText)}>read code</button>
      <span class="muted">or</span>
      <label class="file btn ghost">open a .bmmpack file<input type="file" accept=".bmmpack,.json" onchange={onFile} /></label>
    </div>
    {#if preview}
      <div class="pack">
        <h3>{preview.name}</h3>
        {#if preview.author}<p class="muted small">by {preview.author}</p>{/if}
        {#if preview.description}<p class="desc">{preview.description}</p>{/if}
        <ul>
          {#each preview.mods as m (m.id)}
            <li>
              <span>{m.title}</span>
              {#if isInstalled(m)}<span class="pill">have it</span>{:else if !known(m)}<span class="pill warn">can't find</span>{/if}
            </li>
          {/each}
        </ul>
        <label class="check"><input type="checkbox" bind:checked={exclusive} /> turn off mods that aren't in this pack</label>
        <div class="row end">
          <button class="btn ghost" disabled={saving} onclick={savePreview}>{saving ? "saving..." : "just save it"}</button>
          <button class="btn red" disabled={busy !== null || !app.status?.paths.mods_dir} onclick={() => install(preview!)}>
            {busy ? "installing..." : `install ${preview.mods.length} mods`}
          </button>
        </div>
      </div>
    {/if}
    <button class="btn ghost" onclick={() => (mode = "list")}>back</button>
  </div>
{/if}

<style>
  .bar { display: flex; justify-content: space-between; align-items: center; gap: 12px; margin-bottom: 14px; }
  .bar p { margin: 0; }
  .actions, .row { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .row.end { justify-content: flex-end; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 14px; margin-bottom: 14px; }
  .pack, .editor { background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 14px 16px; display: flex; flex-direction: column; gap: 8px; }
  .editor { max-width: 720px; }
  h3, h4 { margin: 0; }
  .desc { margin: 0; color: var(--text-2); }
  .small { font-size: 0.82rem; margin: 0; }
  ul { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 4px; max-height: 320px; overflow: auto; }
  li { display: flex; gap: 8px; align-items: center; background: var(--bg-2); border-radius: 8px; padding: 6px 10px; }
  li span:first-child { flex: 1; }
  label { display: flex; flex-direction: column; gap: 4px; font-size: 0.9rem; }
  label.check { flex-direction: row; align-items: center; gap: 8px; color: var(--text-2); }
  .add { position: relative; display: flex; flex-direction: column; }
  .results { position: absolute; top: 100%; left: 0; right: 0; background: var(--bg-2); border: 1px solid var(--line-hi); border-radius: 10px; z-index: 5; overflow: hidden; }
  .results button { display: block; width: 100%; text-align: left; background: none; border: none; color: var(--text); padding: 8px 12px; font: inherit; cursor: pointer; }
  .results button:hover { background: var(--panel); }
  .results small { color: var(--muted); }
  textarea { background: var(--bg-2); border: 1px solid var(--line); color: var(--text); border-radius: 10px; padding: 0.6rem; font: inherit; font-family: monospace; resize: vertical; }
  .file { flex-direction: row; display: inline-flex; }
  .file input { display: none; }
  .empty { text-align: center; padding: 50px 0; }
</style>
