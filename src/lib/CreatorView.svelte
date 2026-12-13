<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { contentCountText } from "./creatorLabels";
  import { api, errText } from "./api";
  import { backdropClose, modal } from "./modal";
  import { app } from "./state.svelte";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import CreatorModEditor from "./CreatorModEditor.svelte";
  import {
    STEAMODDED_MOD_ID,
    createMod,
    cssHex,
    isSteamoddedInstalled,
  } from "./creator";
  import type { CreatorMod, CreatorStatus } from "./types";
  import { OPEN_CREATOR_EVENT, takePendingCreator } from "./share";

  let mods = $state<CreatorMod[]>([]);
  let statuses = $state<Record<string, CreatorStatus>>({});
  let openId = $state<string | null>(null);
  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let creating = $state(false);
  let showCreate = $state(false);
  let createName = $state(t("cr.creator.defaultModName"));
  let createError = $state<string | null>(null);

  const openMod = $derived(mods.find((mod) => mod.id === openId) ?? null);
  const steam = $derived(app.findByModId("steamodded"));
  const steamId = $derived(steam?.id ?? STEAMODDED_MOD_ID);
  const steamMissing = $derived(!isSteamoddedInstalled(app.installed));
  const steamBusy = $derived(!!app.busy[steamId]);

  async function refreshStatuses(list: CreatorMod[]) {
    const pairs = await Promise.all(
      list.map(async (mod) => {
        try {
          return [mod.id, await api.creatorStatus(mod.id)] as const;
        } catch {
          return [mod.id, { installed: false, folder: null, outdated: false }] as const;
        }
      }),
    );
    statuses = Object.fromEntries(pairs);
  }

  // bumped when a remix lands while this view is already open
  let reloadTick = $state(0);
  $effect(() => {
    const onOpen = () => reloadTick++;
    window.addEventListener(OPEN_CREATOR_EVENT, onOpen);
    return () => window.removeEventListener(OPEN_CREATOR_EVENT, onOpen);
  });

  $effect(() => {
    void reloadTick;
    let cancelled = false;
    loading = true;
    void api
      .creatorList()
      .then(async (list) => {
        if (cancelled) return;
        mods = list;
        const want = takePendingCreator();
        if (want && list.some((m) => m.id === want)) openId = want;
        await refreshStatuses(list);
        if (!cancelled) loadError = null;
      })
      .catch((e) => {
        if (!cancelled) loadError = errText(e);
      })
      .finally(() => {
        if (!cancelled) loading = false;
      });
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    if (!app.index && !app.loadingIndex) void app.loadIndex(false, { background: true, toast: false });
  });

  async function installSteamodded() {
    if (!app.index && !app.loadingIndex) await app.loadIndex(false, { toast: false });
    const entry = app.findByModId("steamodded");
    await app.install(entry?.id ?? STEAMODDED_MOD_ID);
  }

  async function create() {
    if (creating) return;
    creating = true;
    createError = null;
    try {
      const mod = createMod(createName, mods);
      const saved = await api.creatorSave(mod);
      mods = [saved, ...mods.filter((item) => item.id !== saved.id)].sort((a, b) => b.updated_at - a.updated_at);
      statuses = { ...statuses, [saved.id]: await api.creatorStatus(saved.id) };
      showCreate = false;
      openId = saved.id;
    } catch (e) {
      createError = errText(e);
    } finally {
      creating = false;
    }
  }
</script>

<div class="create">
  {#if steamMissing}
    <div class="banner warn" role="status">
      <Icon name="alert-triangle" size={18} />
      <span class="banner-text">{t("cr.creator.steamoddedIsnTInstalledJokers")}</span>
      <button type="button" class="btn gold sm" disabled={steamBusy} onclick={() => void installSteamodded()}>
        {#if steamBusy}<span class="spinner" aria-hidden="true"></span>{/if}
        {t("cr.creator.installSteamodded")}
      </button>
    </div>
  {/if}

  {#if openMod}
    <CreatorModEditor
      mod={openMod}
      status={statuses[openMod.id] ?? null}
      onback={() => (openId = null)}
      onsaved={(saved) => {
        mods = mods
          .map((item) => (item.id === saved.id ? saved : item))
          .sort((a, b) => b.updated_at - a.updated_at);
      }}
      onstatus={(status) => {
        if (!openId) return;
        statuses = { ...statuses, [openId]: status };
      }}
      ondeleted={async () => {
        const id = openId;
        mods = mods.filter((item) => item.id !== id);
        openId = null;
        if (id) {
          const next = { ...statuses };
          delete next[id];
          statuses = next;
        }
      }}
    />
  {:else if loading}
    <p class="status" role="status">{t("cr.creator.loadingYourJokers")}</p>
  {:else if loadError}
    <EmptyState icon="alert-triangle" title={t("cr.creator.couldnTLoadJokerMods")} description={loadError} tone="error" />
  {:else if mods.length === 0}
    <EmptyState
      icon="sparkles"
      title={t("cr.creator.makeYourOwnJokers")}
      description={t("cr.creator.buildJokersWithoutWritingLua")}
      actionLabel={t("cr.creator.newMod")}
      actionTone="red"
      onaction={() => {
        createName = t("cr.creator.defaultModName");
        createError = null;
        showCreate = true;
      }}
    />
  {:else}
    <header class="bar">
      <div>
        <h2>{t("cr.creator.yourMods")}</h2>
        <p>{t("cr.creator.jokersCardsDecksBlindsPacks")}</p>
      </div>
      <button
        type="button"
        class="btn red"
        onclick={() => {
          createName = t("cr.creator.defaultModName");
          createError = null;
          showCreate = true;
        }}
      >
        <Icon name="plus" size={16} /> {t("cr.creator.newMod")}
      </button>
    </header>
    <ul class="grid">
      {#each mods as mod (mod.id)}
        {@const state = statuses[mod.id]}
        <li>
          <button type="button" class="mod-card card-surface" onclick={() => (openId = mod.id)}>
            <span class="top">
              <span class="swatch" style:background={cssHex(mod.badge_colour, "E5484D")} aria-hidden="true"></span>
              <span class="name">{mod.name}</span>
            </span>
            <span class="meta">{contentCountText(mod)} · {mod.version}</span>
            {#if mod.author}<span class="meta">{mod.author}</span>{/if}
            {#if state?.installed}
              <span class="pill {state.outdated ? 'warn' : 'ok'}">{state.outdated ? t("cr.status.needsReinstall") : t("common.installed")}</span>
            {/if}
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

{#if showCreate}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (showCreate = false), canClose: () => !creating }}>
    <div
      class="modal-sheet sheet"
      role="dialog"
      aria-modal="true"
      aria-labelledby="create-mod-title"
      use:modal={{ onclose: () => (showCreate = false), canClose: () => !creating }}
    >
      <h2 id="create-mod-title">{t("cr.creator.newMod")}</h2>
      <form
        onsubmit={(e) => {
          e.preventDefault();
          void create();
        }}
      >
        <label class="field">
          <span class="field-label">{t("cr.blind.name")}</span>
          <input data-autofocus bind:value={createName} required maxlength="64" />
        </label>
        {#if createError}<p class="field-error" role="alert">{createError}</p>{/if}
        <div class="row">
          <button type="submit" class="btn red" disabled={creating}>
            {#if creating}<span class="spinner" aria-hidden="true"></span>{/if}
            {t("cr.creator.create")}
          </button>
          <button type="button" class="btn ghost" disabled={creating} onclick={() => (showCreate = false)}>{t("cr.cardType.cancel")}</button>
        </div>
      </form>
    </div>
  </div>
{/if}

<style>
  .create {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .banner-text {
    flex: 1;
  }

  .status {
    margin: 0;
    color: var(--muted);
  }

  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .bar h2 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 800;
  }

  .bar p {
    margin: 2px 0 0;
    color: var(--muted);
    font-size: 0.88rem;
  }

  .grid {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 260px), 1fr));
    gap: var(--space-4);
  }

  .mod-card {
    width: 100%;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: var(--space-4);
    text-align: left;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  .mod-card:hover {
    border-color: var(--line-hi);
    box-shadow: var(--shadow-card-hover);
  }

  .top {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-width: 0;
  }

  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 99px;
    flex: none;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.2);
  }

  .name {
    font-size: 1.05rem;
    font-weight: 800;
    overflow-wrap: anywhere;
  }

  .meta {
    color: var(--muted);
    font-size: 0.84rem;
  }

  .sheet {
    width: min(440px, 100%);
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .sheet h2 {
    margin: 0;
    font-size: 1.2rem;
    font-weight: 800;
  }

  form,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field {
    gap: 5px;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .field-error {
    margin: 0;
    color: var(--red-text);
    font-size: 0.82rem;
    font-weight: 700;
  }

  .row {
    display: flex;
    gap: var(--space-2);
  }
</style>
