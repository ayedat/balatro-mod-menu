<script lang="ts">
  import { t, tOr } from "./i18n/index.svelte";
  import { onMount } from "svelte";
  import { api, errText } from "./api";
  import Icon from "./Icon.svelte";
  import { CRYPTID_ID, HANDY_ID, STOPGAP_ID, heavyEnabled } from "./perf";
  import { app } from "./state.svelte";
  import type { PerfStatus } from "./types";

  let perf = $state<PerfStatus | null>(null);
  let loadError = $state<string | null>(null);
  let picked = $state<Set<string>>(new Set());
  let busy = $state<"apply" | "undo" | "amulet" | null>(null);

  const tweaks = $derived(perf?.tweaks.filter((tw) => tw.available) ?? []);
  const toApply = $derived(tweaks.filter((tw) => picked.has(tw.id) && !tw.done).map((tw) => tw.id));
  const allDone = $derived(tweaks.length > 0 && tweaks.every((tw) => tw.done || !tw.recommended));
  const heavy = $derived(heavyEnabled(app.installed, app.byId));

  const handy = $derived(app.byId.get(HANDY_ID));
  const stopgap = $derived(app.byId.get(STOPGAP_ID));
  const hasCryptid = $derived(app.installedById.has(CRYPTID_ID) || app.installed.some((i) => /^cryptid$/i.test(i.folder)));

  function pickDefaults(p: PerfStatus) {
    picked = new Set(p.tweaks.filter((tw) => tw.available && (tw.recommended || tw.done)).map((tw) => tw.id));
  }

  async function load() {
    try {
      const p = await api.perfStatus();
      if (!perf) pickDefaults(p);
      perf = p;
      loadError = null;
    } catch (e) {
      loadError = errText(e);
    }
  }

  onMount(load);

  function toggle(id: string, on: boolean) {
    const next = new Set(picked);
    if (on) next.add(id);
    else next.delete(id);
    picked = next;
  }

  async function apply() {
    if (!toApply.length) return;
    busy = "apply";
    try {
      const n = toApply.length;
      perf = await api.perfApply(toApply);
      app.toast(t("perf.changed", { count: n }), {
        tone: "ok",
        detail: t("perf.changedDetail"),
      });
    } catch (e) {
      app.toastError(e);
      await load();
    } finally {
      busy = null;
    }
  }

  async function undo() {
    busy = "undo";
    try {
      perf = await api.perfUndo();
      pickDefaults(perf);
      app.toast(t("perf.undone"), "ok");
    } catch (e) {
      app.toastError(e);
      await load();
    } finally {
      busy = null;
    }
  }

  async function setAmulet(on: boolean) {
    busy = "amulet";
    try {
      perf = await api.perfSetAmuletAnims(on);
    } catch (e) {
      app.toastError(e);
      await load();
    } finally {
      busy = null;
    }
  }
</script>

<section id="sec-perf" class="section-card perf" aria-labelledby="sec-perf-title">
  <div class="sec-head">
    <h2 id="sec-perf-title" class="section-title">
      <Icon name="trending-up" size={14} />{t("perf.title")}
    </h2>
    <button type="button" class="btn ghost sm" onclick={load} aria-label={t("perf.checkAgain")}>
      <Icon name="refresh" size={13} />{t("perf.checkAgain")}
    </button>
  </div>
  <p class="muted small">
    {t("perf.intro")}
  </p>

  {#if heavy.length}
    <div class="banner warn heavy-note">
      <Icon name="flame" size={16} />
      <span>
        <strong>{t("perf.heavyOn")}</strong> {t("perf.heavyOnBody", { names: heavy.join(", ") })}
      </span>
    </div>
  {/if}

  {#if perf?.game_running}
    <div class="banner info" role="status">
      <Icon name="info" size={16} />
      <span>{t("perf.closeGame")}</span>
    </div>
  {/if}

  <div class="subcard">
    <div class="subhead">
      <strong>{t("perf.options")}</strong>
      <small>{t("perf.optionsBody")}</small>
    </div>

    {#if loadError}
      <p class="small err-text">{loadError}</p>
    {:else if !perf}
      <p class="small muted"><span class="spinner" aria-hidden="true"></span> {t("perf.reading")}</p>
    {:else if !perf.settings_found}
      <p class="small muted">{t("perf.startOnce")}</p>
    {:else if perf.error}
      <p class="small err-text">{t("perf.readFailed", { error: perf.error })}</p>
    {:else}
      <ul class="tweaks">
        {#each tweaks as tw (tw.id)}
          <li>
            <label class="tweak" class:done={tw.done}>
              <input
                type="checkbox"
                checked={tw.done || picked.has(tw.id)}
                disabled={tw.done || busy !== null}
                onchange={(e) => toggle(tw.id, e.currentTarget.checked)}
              />
              <span class="tweak-copy">
                <span class="tweak-title">
                  {tOr(`perfTweak.${tw.id}`, tw.label)}
                  {#if tw.done}<span class="pill ok"><Icon name="check" size={10} />{t("common.on")}</span>{/if}
                </span>
                <small class="muted">{tOr(`perfTweak.${tw.id}.detail`, tw.detail)}</small>
              </span>
            </label>
          </li>
        {/each}
      </ul>
      <div class="row-actions">
        {#if perf.can_undo}
          <button type="button" class="btn ghost sm" disabled={busy !== null || perf.game_running} onclick={undo}>
            {#if busy === "undo"}<span class="spinner" aria-hidden="true"></span>{:else}<Icon name="rotate-ccw" size={13} />{/if}
            {t("perf.undo")}
          </button>
        {/if}
        <button
          type="button"
          class="btn gold sm"
          disabled={!toApply.length || busy !== null || perf.game_running}
          aria-busy={busy === "apply"}
          onclick={apply}
        >
          {#if busy === "apply"}
            <span class="spinner" aria-hidden="true"></span>{t("perf.applying")}
          {:else if allDone && !toApply.length}
            <Icon name="check" size={13} />{t("perf.allSet")}
          {:else}
            <Icon name="zap" size={13} />{toApply.length ? t("perf.applyN", { count: toApply.length }) : t("perf.apply")}
          {/if}
        </button>
      </div>
    {/if}
  </div>

  <div class="subcard">
    <div class="subhead">
      <strong>{t("perf.speedMods")}</strong>
      <small>{t("perf.speedModsBody")}</small>
    </div>

    <div class="mod-row">
      <div class="mod-copy">
        <strong>Handy</strong>
        <small class="muted">{t("perf.handy")}</small>
      </div>
      {#if !handy}
        <span class="pill">{t("perf.notInList")}</span>
      {:else if app.installedById.has(HANDY_ID)}
        <span class="pill ok"><Icon name="check" size={11} />{t("common.installed")}</span>
      {:else}
        <button type="button" class="btn blue sm" disabled={!!app.busy[HANDY_ID]} onclick={() => app.install(HANDY_ID)}>
          {#if app.busy[HANDY_ID]}<span class="spinner" aria-hidden="true"></span>{:else}<Icon name="download" size={13} />{/if}
          {t("common.install")}
        </button>
      {/if}
    </div>

    {#if perf?.amulet_skip_anims != null}
      <div class="mod-row">
        <div class="mod-copy">
          <strong>{t("perf.skipAnims")}</strong>
          <small class="muted">{t("perf.skipAnimsBody")}</small>
        </div>
        <label class="switch">
          <input
            type="checkbox"
            role="switch"
            aria-label={t("perf.skipAnims")}
            checked={perf.amulet_skip_anims}
            disabled={busy !== null || perf.game_running}
            onchange={(e) => setAmulet(e.currentTarget.checked)}
          />
          <span></span>
        </label>
      </div>
    {/if}

    {#if hasCryptid && stopgap}
      <div class="mod-row">
        <div class="mod-copy">
          <strong>Stopgap</strong>
          <small class="muted">{t("perf.stopgap")}</small>
        </div>
        {#if app.installedById.has(STOPGAP_ID)}
          <span class="pill ok"><Icon name="check" size={11} />{t("common.installed")}</span>
        {:else}
          <button type="button" class="btn blue sm" disabled={!!app.busy[STOPGAP_ID]} onclick={() => app.install(STOPGAP_ID)}>
            {#if app.busy[STOPGAP_ID]}<span class="spinner" aria-hidden="true"></span>{:else}<Icon name="download" size={13} />{/if}
            {t("common.install")}
          </button>
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  .perf {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    scroll-margin-top: var(--space-4);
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
  .small {
    font-size: 0.85rem;
    margin: 0;
  }
  .err-text {
    color: var(--red-text);
  }
  .heavy-note {
    font-size: 0.85rem;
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
  .tweaks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .tweak {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .tweak:hover {
    background: var(--bg-2);
  }
  .tweak.done {
    cursor: default;
  }
  .tweak input {
    margin-top: 3px;
    accent-color: var(--gold, #f2b93b);
    flex: none;
  }
  .tweak-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .tweak-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }
  .row-actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
  .mod-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }
  .mod-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  @media (max-width: 560px) {
    .mod-row {
      flex-direction: column;
      align-items: flex-start;
    }
  }
</style>
