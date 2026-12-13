<script lang="ts">
  import { tick } from "svelte";
  import { api } from "./api";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { t, tSplit } from "./i18n/index.svelte";
  import type { Modpack, PackMod } from "./types";

  const introParts = $derived(tSplit("packs.intro", "code"));
  let packs = $state<Modpack[]>([]);
  let mode = $state<"list" | "edit" | "import">("list");
  let isEditingExisting = $state(false);
  let draft = $state<Modpack | null>(null);
  let skipped = $state<string[]>([]);
  let search = $state("");
  let activeIdx = $state(-1);
  let importText = $state("");
  let preview = $state<Modpack | null>(null);
  let exclusive = $state(true);
  let busy = $state<string | null>(null);
  let saving = $state(false);
  let deleting = $state<string | null>(null);
  let confirmingDelete = $state<string | null>(null);
  let copied = $state<string | null>(null);
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;
  let parseReq = 0;

  const hasModsDir = $derived(!!app.status?.paths.mods_dir);

  async function refresh() {
    try {
      packs = await api.packsList();
    } catch (e) {
      app.toastError(e, t("packs.loadFailed"));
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
        if (!cancelled) app.toastError(e, t("packs.loadFailed"));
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
      search = "";
      activeIdx = -1;
      isEditingExisting = false;
      mode = "edit";
    } catch (e) {
      app.toastError(e, t("packs.createFailed"));
    }
  }

  function openImport() {
    mode = "import";
    preview = null;
    importText = "";
    confirmingDelete = null;
  }

  function editPack(p: Modpack) {
    draft = structuredClone($state.snapshot(p));
    skipped = [];
    search = "";
    activeIdx = -1;
    confirmingDelete = null;
    isEditingExisting = true;
    mode = "edit";
  }

  async function save() {
    if (!draft || saving) return;
    saving = true;
    try {
      const clean = $state.snapshot(draft);
      clean.name = clean.name.trim();
      clean.description = clean.description.trim();
      clean.author = clean.author.trim();
      await api.packSave(clean);
      app.toast(t("packs.saved", { name: clean.name }), "ok");
      mode = "list";
      draft = null;
      await refresh();
    } catch (e) {
      app.toastError(e, t("packs.saveFailed"));
    } finally {
      saving = false;
    }
  }

  function addMod(id: string) {
    const m = app.byId.get(id);
    if (!draft || !m || draft.mods.some((x) => x.id === id)) return;
    draft.mods.push({ id, title: m.title, version: m.version });
    search = "";
    activeIdx = -1;
  }

  const results = $derived.by(() => {
    const q = search.trim().toLowerCase();
    if (!q || !app.index) return [];
    return app.index.mods
      .filter(
        (m) =>
          (m.title.toLowerCase().includes(q) || m.author.toLowerCase().includes(q)) &&
          !draft?.mods.some((x) => x.id === m.id),
      )
      .slice(0, 8);
  });

  $effect(() => {
    void results.length;
    if (results.length === 0) activeIdx = -1;
    else if (activeIdx >= results.length) activeIdx = 0;
  });

  function onSearchKeydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      if (search) {
        e.preventDefault();
        search = "";
        activeIdx = -1;
      }
      return;
    }
    if (!results.length) return;
    if (e.key === "ArrowDown") {
      e.preventDefault();
      activeIdx = activeIdx < results.length - 1 ? activeIdx + 1 : 0;
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      activeIdx = activeIdx > 0 ? activeIdx - 1 : results.length - 1;
    } else if (e.key === "Enter") {
      e.preventDefault();
      const target = results[activeIdx >= 0 ? activeIdx : 0];
      if (target) addMod(target.id);
    }
  }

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
      app.toast(t("packs.copiedCode", { name: p.name }), {
        tone: "ok",
        detail: t("packs.copiedCodeDetail"),
      });
    } catch (e) {
      app.toastError(e, t("packs.copyFailed"));
    }
  }

  async function exportFile(p: Modpack) {
    try {
      const path = await api.packExportFile($state.snapshot(p));
      app.toast(t("packs.exported", { name: p.name }), { tone: "ok", detail: path });
    } catch (e) {
      app.toastError(e, t("packs.exportFailed"));
    }
  }

  function confirmFocus(node: HTMLElement) {
    const root = node.closest("article");
    node.focus();
    return {
      destroy() {
        tick().then(() => root?.querySelector<HTMLElement>("[data-confirm-return]")?.focus());
      },
    };
  }

  function onConfirmKeydown(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    confirmingDelete = null;
  }

  async function install(p: Modpack) {
    if (busy) return;
    busy = p.name;
    try {
      const report = await app.track(`pack:${p.name}`, t("link.installingName", { name: p.name }), () =>
        api.packInstall($state.snapshot(p), exclusive),
      );
      app.packReport(p.name, report);
      mode = "list";
      preview = null;
    } catch (e) {
      app.toastError(e, t("packs.installFailed", { name: p.name }));
    } finally {
      busy = null;
      await app.refreshInstalled();
    }
  }

  async function remove(p: Modpack) {
    deleting = p.name;
    confirmingDelete = null;
    try {
      await api.packDelete(p.name);
      app.toast(t("packs.deleted", { name: p.name }), "info");
      await refresh();
    } catch (e) {
      app.toastError(e, t("packs.deleteFailed"));
    } finally {
      deleting = null;
    }
  }

  async function readImport(text: string) {
    const trimmed = text.trim();
    if (!trimmed) return;
    const req = ++parseReq;
    try {
      const parsed = await api.packParse(trimmed);
      if (req === parseReq) preview = parsed;
    } catch (e) {
      if (req === parseReq) {
        preview = null;
        app.toastError(e, t("packs.readFailed"));
      }
    }
  }

  async function savePreview() {
    if (!preview || saving) return;
    saving = true;
    try {
      const snap = $state.snapshot(preview);
      await api.packSave(snap);
      await refresh();
      app.toast(t("packs.savedToPacks", { name: snap.name }), "ok");
      preview = null;
      importText = "";
      mode = "list";
    } catch (e) {
      app.toastError(e, t("packs.saveFailed"));
    } finally {
      saving = false;
    }
  }

  async function onFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    if (f) {
      try {
        await readImport(await f.text());
      } catch (err) {
        app.toastError(err, t("packs.readFailed"));
      } finally {
        input.value = "";
      }
    }
  }

  const known = (m: PackMod) => app.byId.has(m.id) || m.id.startsWith("url:");
  const isInstalled = (m: PackMod) => app.installedById.has(m.id);
  const installedCount = (p: Modpack) => p.mods.filter(isInstalled).length;
</script>

{#if mode === "list"}
  <header class="bar">
    <div class="bar-copy">
      <h2>{t("nav.modpacks")}</h2>
      <p class="muted">{introParts[0]}<span class="mono">BMM1-</span>{introParts[1]}</p>
    </div>
    <div class="actions">
      <button class="btn ghost" onclick={openImport}>
        <Icon name="upload" size={15} />{t("packs.import")}
      </button>
      <button class="btn red" disabled={!hasModsDir} onclick={newPack}>
        <Icon name="plus" size={15} />{t("packs.new")}
      </button>
    </div>
  </header>

  {#if packs.length === 0}
    <EmptyState
      icon="layers"
      title={t("packs.empty")}
      description={t("packs.emptyBody")}
    >
      <button class="btn red" disabled={!hasModsDir} onclick={newPack}>
        <Icon name="plus" size={15} />{t("packs.new")}
      </button>
      <button class="btn ghost" onclick={openImport}>
        <Icon name="upload" size={15} />{t("packs.import")}
      </button>
    </EmptyState>
  {:else}
    <div class="grid">
      {#each packs as p (p.name)}
        {@const have = installedCount(p)}
        {@const total = p.mods.length}
        {@const pct = total > 0 ? Math.round((have / total) * 100) : 0}
        {@const allIn = total > 0 && have === total}
        {@const isInstalling = busy === p.name}
        {@const isDeleting = deleting === p.name}
        <article class="pack card-surface" class:all-installed={allIn}>
          <div class="pack-head">
            <div class="pack-title-block">
              <div class="pack-title-row">
                <h3>{p.name}</h3>
                <span class="pill" class:ok={allIn}>
                  {#if allIn}<Icon name="check" size={11} />{/if}
                  {t("profiles.mods", { count: total })}
                </span>
              </div>
              {#if p.author}
                <span class="author">
                  <Icon name="user" size={12} />{t("card.by", { author: p.author })}
                </span>
              {/if}
            </div>
          </div>

          {#if p.description}
            <p class="desc">{p.description}</p>
          {/if}

          <div class="progress-block">
            <div class="progress-meta">
              <span class="muted">{t("common.installed")}</span>
              <span class="mono count" class:ok={allIn}>{have} / {total}</span>
            </div>
            <div
              class="progress-track"
              role="progressbar"
              aria-valuemin="0"
              aria-valuemax={total}
              aria-valuenow={have}
              aria-label={t("packs.haveOf", { have, total })}
            >
              <div class="progress-fill" class:green={allIn} style="width: {pct}%"></div>
            </div>
          </div>

          {#if p.mods.length > 0}
            <div class="mod-tags" aria-label={t("packs.included")}>
              {#each p.mods.slice(0, 4) as m (m.id)}
                <span class="mod-tag" class:have={isInstalled(m)}>
                  {#if isInstalled(m)}<Icon name="check" size={11} />{/if}
                  {m.title}
                </span>
              {/each}
              {#if p.mods.length > 4}
                <span class="mod-tag more">{t("installed.plusMore", { count: p.mods.length - 4 })}</span>
              {/if}
            </div>
          {/if}

          <div class="pack-footer">
            {#if confirmingDelete === p.name}
              <div class="confirm-bar" role="alertdialog" aria-label={t("packs.confirmDeleteAria", { name: p.name })} tabindex="-1" onkeydown={onConfirmKeydown}>
                <span class="confirm-q">
                  <Icon name="alert-triangle" size={14} />{t("packs.confirmDelete")}
                </span>
                <div class="confirm-btns">
                  <button type="button" class="btn danger sm" disabled={isDeleting} onclick={() => remove(p)}>
                    {#if isDeleting}<span class="spinner" aria-hidden="true"></span>{t("packs.deleting")}{:else}<Icon name="trash" size={13} />{t("packs.confirmDeleteBtn")}{/if}
                  </button>
                  <button type="button" class="btn ghost sm" use:confirmFocus onclick={() => (confirmingDelete = null)}>{t("common.cancel")}</button>
                </div>
              </div>
            {:else}
              <div class="row primary-row">
                <button
                  class="btn red sm"
                  disabled={busy !== null || isDeleting || !hasModsDir}
                  aria-busy={isInstalling}
                  onclick={() => install(p)}
                >
                  {#if isInstalling}
                    <span class="spinner" aria-hidden="true"></span>{t("common.installing")}
                  {:else}
                    <Icon name="download" size={14} />{allIn ? t("lovely.reinstall") : t("common.install")}
                  {/if}
                </button>
                <button class="btn blue sm" disabled={isDeleting} onclick={() => share(p)}>
                  {#if copied === p.name}
                    <Icon name="check" size={14} />{t("packs.copiedCodeBtn")}
                  {:else}
                    <Icon name="copy" size={14} />{t("packs.shareCode")}
                  {/if}
                </button>
                <div class="row secondary-row">
                  <button class="btn ghost sm" title={t("packs.exportTitle")} disabled={isDeleting} onclick={() => exportFile(p)}>
                    <Icon name="save" size={14} />{t("packs.export")}
                  </button>
                  <button class="btn ghost sm" disabled={isDeleting} onclick={() => editPack(p)}>
                    <Icon name="sliders" size={14} />{t("packs.edit")}
                  </button>
                  <button
                    type="button"
                    class="btn ghost sm"
                    data-confirm-return
                    disabled={isDeleting || isInstalling}
                    aria-label={t("packs.deleteAria", { name: p.name })}
                    onclick={() => (confirmingDelete = p.name)}
                  >
                    <Icon name="trash" size={14} />{t("common.delete")}
                  </button>
                </div>
              </div>
            {/if}
          </div>
        </article>
      {/each}
    </div>

    <div class="exclusive-bar">
      <label class="switch">
        <input
          type="checkbox"
          role="switch"
          aria-checked={exclusive}
          bind:checked={exclusive}
        />
        <span></span>
      </label>
      <div class="exclusive-copy">
        <strong>{t("packs.exclusive")}</strong>
        <span class="muted">{t("packs.exclusiveBody")}</span>
      </div>
    </div>
  {/if}
{:else if mode === "edit" && draft}
  <div class="editor-shell">
    <div class="sub-header">
      <button class="btn ghost sm" onclick={() => (mode = "list")}>
        <Icon name="chevron-left" size={15} />{t("common.back")}
      </button>
      <h2>{isEditingExisting ? t("packs.editTitle") : t("packs.new")}</h2>
    </div>

    <div class="editor card-surface">
      <div class="field-grid">
        <label class="field">
          <span class="field-label">{t("packs.name")} <span class="req">*</span></span>
          <input bind:value={draft.name} placeholder={t("packs.namePlaceholder")} />
        </label>
        <label class="field">
          <span class="field-label">{t("packs.author")}</span>
          <input bind:value={draft.author} placeholder={t("packs.optional")} />
        </label>
      </div>
      <label class="field">
        <span class="field-label">{t("detail.description")}</span>
        <input bind:value={draft.description} placeholder={t("packs.descPlaceholder")} />
      </label>

      <div class="section-head">
        <h3 class="section-title">{t("packs.includedN", { count: draft.mods.length })}</h3>
      </div>

      {#if draft.mods.length === 0}
        <EmptyState
          compact
          icon="package"
          title={t("packs.noMods")}
          description={t("packs.noModsBody")}
        />
      {:else}
        <ul class="mod-list">
          {#each draft.mods as m, i (m.id)}
            <li>
              <div class="mod-row-info">
                <span class="mod-row-title">{m.title}</span>
                {#if m.version}<span class="mono muted small">{m.version}</span>{/if}
                {#if !known(m)}
                  <span class="pill warn"><Icon name="alert-triangle" size={11} />{t("packs.notInIndex")}</span>
                {/if}
              </div>
              <button
                class="btn ghost sm"
                aria-label={t("packs.removeMod", { title: m.title })}
                onclick={() => draft!.mods.splice(i, 1)}
              >
                <Icon name="x" size={13} />{t("common.remove")}
              </button>
            </li>
          {/each}
        </ul>
      {/if}

      {#if skipped.length}
        <div class="banner info skipped-note">
          <Icon name="info" size={16} />
          <span>{t("packs.skipped", { names: skipped.join(", ") })}</span>
        </div>
      {/if}

      <div class="add">
        <label class="field-label" for="pack-mod-search">{t("packs.addMod")}</label>
        <div class="search-wrap">
          <Icon name="search" size={15} class="s-ico" />
          <input
            id="pack-mod-search"
            type="text"
            role="combobox"
            autocomplete="off"
            aria-autocomplete="list"
            aria-expanded={results.length > 0}
            aria-controls="pack-mod-results"
            aria-activedescendant={activeIdx >= 0 && results[activeIdx] ? `pack-opt-${results[activeIdx].id}` : undefined}
            placeholder={t("packs.searchPlaceholder")}
            bind:value={search}
            onkeydown={onSearchKeydown}
          />
          {#if search}
            <button
              type="button"
              class="clear-btn"
              aria-label={t("packs.clearSearch")}
              onclick={() => {
                search = "";
                activeIdx = -1;
              }}
            >
              <Icon name="x" size={14} />
            </button>
          {/if}
        </div>
        {#if results.length}
          <div id="pack-mod-results" class="results" role="listbox" aria-label={t("packs.matching")}>
            {#each results as r, idx (r.id)}
              <button
                type="button"
                id="pack-opt-{r.id}"
                role="option"
                aria-selected={idx === activeIdx}
                class:active={idx === activeIdx}
                onmouseenter={() => (activeIdx = idx)}
                onclick={() => addMod(r.id)}
              >
                <span class="res-title">{r.title}</span>
                <small class="res-meta">{t("card.by", { author: r.author })} · {r.version}</small>
              </button>
            {/each}
          </div>
        {:else if search.trim()}
          <p class="muted small search-hint">{t("packs.noResults")}</p>
        {/if}
      </div>

      <div class="row end editor-actions">
        <button class="btn ghost" disabled={saving} onclick={() => (mode = "list")}>{t("common.cancel")}</button>
        <button
          class="btn red"
          disabled={saving || !draft.name.trim() || !draft.mods.length}
          aria-busy={saving}
          onclick={save}
        >
          {#if saving}
            <span class="spinner" aria-hidden="true"></span>{t("common.saving")}
          {:else}
            <Icon name="save" size={15} />{t("packs.save")}
          {/if}
        </button>
      </div>
    </div>
  </div>
{:else if mode === "import"}
  <div class="editor-shell">
    <div class="sub-header">
      <button class="btn ghost sm" onclick={() => (mode = "list")}>
        <Icon name="chevron-left" size={15} />{t("common.back")}
      </button>
      <h2>{t("packs.importTitle")}</h2>
    </div>

    <div class="editor card-surface">
      <label class="field">
        <span class="field-label">{t("packs.shareCodeLabel")}</span>
        <textarea
          rows="3"
          placeholder={t("packs.codePlaceholder")}
          bind:value={importText}
        ></textarea>
      </label>

      <div class="row import-controls">
        <button class="btn blue" disabled={!importText.trim()} onclick={() => readImport(importText)}>
          <Icon name="sparkles" size={15} />{t("packs.readCode")}
        </button>
        <span class="muted small">{t("packs.or")}</span>
        <label class="file btn ghost">
          <Icon name="folder-open" size={15} />{t("packs.openFile")}
          <input class="sr-only" type="file" accept=".bmmpack,.json" onchange={onFile} />
        </label>
      </div>

      {#if preview}
        {@const prevHave = installedCount(preview)}
        {@const prevTotal = preview.mods.length}
        {@const prevPct = prevTotal > 0 ? Math.round((prevHave / prevTotal) * 100) : 0}
        <div class="preview-card">
          <div class="pack-title-row">
            <h3>{preview.name}</h3>
            <span class="pill">{t("profiles.mods", { count: prevTotal })}</span>
          </div>
          {#if preview.author}
            <span class="author"><Icon name="user" size={12} />{t("card.by", { author: preview.author })}</span>
          {/if}
          {#if preview.description}
            <p class="desc">{preview.description}</p>
          {/if}

          <div class="progress-block">
            <div class="progress-meta">
              <span class="muted">{t("packs.alreadyInstalled")}</span>
              <span class="mono count">{prevHave} / {prevTotal}</span>
            </div>
            <div class="progress-track">
              <div class="progress-fill" class:green={prevTotal > 0 && prevHave === prevTotal} style="width: {prevPct}%"></div>
            </div>
          </div>

          <ul class="mod-list">
            {#each preview.mods as m (m.id)}
              <li>
                <span class="mod-row-title">{m.title}</span>
                {#if isInstalled(m)}
                  <span class="pill ok"><Icon name="check" size={11} />{t("common.installed")}</span>
                {:else if !known(m)}
                  <span class="pill warn"><Icon name="alert-triangle" size={11} />{t("packs.cantFind")}</span>
                {:else if m.version}
                  <span class="mono muted small">{m.version}</span>
                {/if}
              </li>
            {/each}
          </ul>

          <div class="exclusive-inline">
            <label class="switch">
              <input type="checkbox" role="switch" aria-checked={exclusive} bind:checked={exclusive} />
              <span></span>
            </label>
            <span class="muted small">{t("packs.exclusiveInline")}</span>
          </div>

          <div class="row end">
            <button class="btn ghost" disabled={saving || busy !== null} aria-busy={saving} onclick={savePreview}>
              {#if saving}
                <span class="spinner" aria-hidden="true"></span>{t("common.saving")}
              {:else}
                <Icon name="save" size={14} />{t("packs.justSave")}
              {/if}
            </button>
            <button
              class="btn red"
              disabled={busy !== null || saving || !hasModsDir}
              aria-busy={busy !== null}
              onclick={() => install(preview!)}
            >
              {#if busy}
                <span class="spinner" aria-hidden="true"></span>{t("common.installing")}
              {:else}
                <Icon name="download" size={15} />{t("packs.installN", { count: preview.mods.length })}
              {/if}
            </button>
          </div>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .bar {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
    margin-bottom: var(--space-4);
  }
  .bar-copy h2 {
    margin: 0 0 2px;
    font-size: 1.2rem;
    font-weight: 800;
  }
  .bar-copy p {
    margin: 0;
    font-size: 0.88rem;
  }
  .actions,
  .row {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    flex-wrap: wrap;
  }
  .row.end {
    justify-content: flex-end;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr));
    gap: var(--space-4);
    margin-bottom: var(--space-4);
  }

  .pack {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    transition:
      border-color var(--dur-fast) var(--ease-out),
      box-shadow var(--dur-fast) var(--ease-out);
  }
  .pack:hover {
    border-color: var(--line-hi);
    box-shadow: var(--shadow-card-hover);
  }
  .pack.all-installed {
    border-color: var(--green-border);
  }

  .pack-title-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .pack-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }
  h3 {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 800;
    overflow-wrap: anywhere;
  }
  .author {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 0.8rem;
    color: var(--muted);
  }
  .desc {
    margin: 0;
    color: var(--text-2);
    font-size: 0.88rem;
    line-height: 1.45;
  }

  .progress-block {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .progress-meta {
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 0.78rem;
  }
  .progress-meta .count {
    font-weight: 700;
    color: var(--text-2);
  }
  .progress-meta .count.ok {
    color: var(--green-text);
  }

  .mod-tags {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .mod-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 0.74rem;
    padding: 2px 8px;
    border-radius: var(--radius-xs);
    background: var(--bg-2);
    border: 1px solid var(--line);
    color: var(--text-2);
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .mod-tag.have {
    border-color: var(--green-border);
    color: var(--green-text);
    background: var(--green-soft);
  }
  .mod-tag.more {
    color: var(--muted);
    border-style: dashed;
  }

  .pack-footer {
    margin-top: auto;
    padding-top: var(--space-2);
    border-top: 1px solid var(--line-subtle);
  }
  .primary-row {
    justify-content: space-between;
    gap: 6px;
  }
  .secondary-row {
    gap: 6px;
  }

  .confirm-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--red-soft);
    border: 1px solid var(--red-border);
    animation: bmm-fade-in var(--dur-fast) var(--ease-out) both;
  }
  .confirm-q {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.84rem;
    font-weight: 600;
    color: var(--red-text);
  }
  .confirm-btns {
    display: flex;
    gap: 6px;
  }

  .exclusive-bar {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-md);
    background: var(--panel);
    border: 1px solid var(--line);
  }
  .exclusive-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 0.88rem;
  }
  .exclusive-copy strong {
    font-size: 0.9rem;
  }

  /* Editor & Import views */
  .editor-shell {
    max-width: 780px;
    margin-inline: auto;
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .sub-header {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }
  .sub-header h2 {
    margin: 0;
    font-size: 1.15rem;
    font-weight: 800;
  }
  .editor {
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }
  .field-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
  }
  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }
  .req {
    color: var(--red-text);
  }
  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .mod-list {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 300px;
    overflow: auto;
  }
  .mod-list li {
    display: flex;
    gap: var(--space-2);
    align-items: center;
    justify-content: space-between;
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 7px 10px;
  }
  .mod-row-info {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    flex-wrap: wrap;
  }
  .mod-row-title {
    font-weight: 600;
    font-size: 0.9rem;
    overflow-wrap: anywhere;
  }
  .skipped-note {
    font-size: 0.84rem;
  }

  .add {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .search-wrap {
    position: relative;
  }
  .search-wrap input {
    width: 100%;
    padding-left: 2.2rem;
    padding-right: 2.2rem;
  }
  .search-wrap :global(.s-ico) {
    position: absolute;
    left: 12px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--muted);
    pointer-events: none;
  }
  .clear-btn {
    position: absolute;
    right: 6px;
    top: 50%;
    transform: translateY(-50%);
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: none;
    border-radius: var(--radius-pill);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
  }
  .clear-btn:hover {
    background: var(--surface-hover);
    color: var(--text);
  }
  .results {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    background: var(--surface-elevated);
    border: 1px solid var(--line-hi);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-md);
    z-index: var(--z-popover);
    overflow: hidden;
  }
  .results button {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
    width: 100%;
    text-align: left;
    background: none;
    border: none;
    border-bottom: 1px solid var(--line-subtle);
    color: var(--text);
    padding: 9px 12px;
    font: inherit;
    cursor: pointer;
  }
  .results button:last-child {
    border-bottom: none;
  }
  .results button:hover,
  .results button.active {
    background: var(--blue-soft);
    color: var(--text);
  }
  .res-title {
    font-weight: 600;
  }
  .res-meta {
    color: var(--muted);
    font-size: 0.78rem;
    white-space: nowrap;
  }
  .search-hint {
    margin: 2px 0 0;
  }

  .editor-actions {
    padding-top: var(--space-2);
    border-top: 1px solid var(--line-subtle);
  }

  textarea {
    font-family: var(--font-mono);
    font-size: 0.85rem;
    resize: vertical;
  }

  /* Keyboard-accessible file input label */
  .file {
    position: relative;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--blue);
    outline-offset: 2px;
  }

  .preview-card {
    background: var(--bg-subtle);
    border: 1px solid var(--line-hi);
    border-radius: var(--radius-md);
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
  .exclusive-inline {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  .small {
    font-size: 0.82rem;
    margin: 0;
  }

  @media (max-width: 760px) {
    .field-grid {
      grid-template-columns: 1fr;
    }
    .editor {
      padding: var(--space-4);
    }
    .primary-row {
      justify-content: flex-start;
    }
    .results button {
      flex-direction: column;
      gap: 2px;
    }
  }
</style>
