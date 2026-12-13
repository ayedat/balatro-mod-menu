<script lang="ts">
  // Handles balatro-mod-menu:// links. Never installs without asking first.
  //   balatro-mod-menu://install/<mod id>
  //   balatro-mod-menu://link/<url-encoded github or zip link>
  //   balatro-mod-menu://pack/<share code>
  import { api } from "./api";
  import { parseDeepLink } from "./deeplink";
  import { t } from "./i18n/index.svelte";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import { backdropClose, modal } from "./modal";
  import Skeleton from "./Skeleton.svelte";
  import { app, formatError } from "./state.svelte";
  import Thumb from "./Thumb.svelte";
  import type { ModEntry, Modpack } from "./types";

  let { url, queued = 0, onclose }: { url: string; queued?: number; onclose: () => void } = $props();

  const titleId = "deep-link-dialog-title";

  type Ask =
    | { kind: "mod"; mod: ModEntry }
    | { kind: "link"; link: string; host: string }
    | { kind: "pack"; pack: Modpack }
    | { kind: "bad"; why: string };

  let ask = $state<Ask | null>(null);
  let busy = $state(false);
  let parseSeq = 0;

  $effect(() => {
    const raw = url;
    const seq = ++parseSeq;
    let cancelled = false;
    ask = null;
    parse(raw)
      .then((result) => {
        if (!cancelled && seq === parseSeq) ask = result;
      })
      .catch((e) => {
        if (!cancelled && seq === parseSeq) ask = { kind: "bad", why: formatError(e).message };
      });
    return () => {
      cancelled = true;
    };
  });

  async function parse(raw: string): Promise<Ask> {
    const parsed = parseDeepLink(raw);
    if (parsed.kind === "bad") return parsed;
    if (parsed.kind === "link") return parsed;
    if (parsed.kind === "mod") {
      if (!app.index) await app.loadIndex();
      if (!app.index) {
        return {
          kind: "bad",
          why: app.indexError
            ? t("link.indexFailed", { error: app.indexError })
            : t("link.indexNotLoaded"),
        };
      }
      const m = app.byId.get(parsed.id);
      return m
        ? { kind: "mod", mod: m }
        : { kind: "bad", why: t("link.modNotFound", { id: parsed.id }) };
    }
    try {
      return { kind: "pack", pack: await api.packParse(parsed.code) };
    } catch (e) {
      return { kind: "bad", why: formatError(e).message };
    }
  }

  const ver = (v?: string | null) => (!v ? "" : /^\d/.test(v) ? `v${v}` : v);

  const modStatus = $derived(ask?.kind === "mod" ? app.state(ask.mod) : null);

  const heading = $derived.by(() => {
    if (!ask) return t("link.reading");
    if (ask.kind === "bad") return t("link.cantOpen");
    if (ask.kind === "mod") return modStatus === "update" ? t("link.updateMod") : t("link.installMod");
    if (ask.kind === "link") return t("link.installUrl");
    return t("link.installPack");
  });

  const busyLabel = $derived.by(() => {
    if (!ask) return t("link.working");
    if (ask.kind === "mod") return t("link.installingName", { name: ask.mod.title });
    if (ask.kind === "link") return t("link.downloadingUrl");
    if (ask.kind === "pack") return t("link.installingName", { name: ask.pack.name });
    return t("link.working");
  });

  const canInstall = $derived(
    Boolean(ask && ask.kind !== "bad" && !busy && app.status?.paths.mods_dir),
  );

  async function go() {
    if (!ask || ask.kind === "bad" || busy) return;
    busy = true;
    try {
      let ok = true;
      if (ask.kind === "mod") {
        ok = await app.install(ask.mod.id);
      } else if (ask.kind === "link") {
        ok = await app.installFromUrl(ask.link);
      } else if (ask.kind === "pack") {
        try {
          const report = await api.packInstall($state.snapshot(ask.pack), false);
          app.packReport(ask.pack.name, report);
        } finally {
          await app.refreshInstalled();
        }
      }
      if (ok) onclose();
    } catch (e) {
      app.toastError(e);
    } finally {
      busy = false;
    }
  }
</script>

<div
  class="modal-backdrop deep-backdrop"
  role="presentation"
  use:backdropClose={{ onclose, canClose: () => !busy }}
>
  <div
    class="modal-sheet deep-sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
    use:modal={{ onclose, canClose: () => !busy }}
  >
    <header class="dialog-header">
      <div
        class="header-icon"
        class:warn={ask?.kind === "link"}
        class:err={ask?.kind === "bad"}
        aria-hidden="true"
      >
        {#if !ask}
          <Icon name="link" size={18} />
        {:else if ask.kind === "mod"}
          <Icon name="package" size={18} />
        {:else if ask.kind === "link"}
          <Icon name="globe" size={18} />
        {:else if ask.kind === "pack"}
          <Icon name="layers" size={18} />
        {:else}
          <Icon name="alert-circle" size={18} />
        {/if}
      </div>

      <div class="header-text">
        <div class="eyebrow-row">
          {#if !ask}
            <span class="pill">{t("link.externalRequest")}</span>
          {:else if ask.kind === "mod"}
            <span class="pill info"><Icon name="package" size={11} /> {t("link.mod")}</span>
          {:else if ask.kind === "link"}
            <span class="pill warn"><Icon name="shield-alert" size={11} /> {t("link.externalUrl")}</span>
          {:else if ask.kind === "pack"}
            <span class="pill info"><Icon name="layers" size={11} /> {t("link.modpack")}</span>
          {:else}
            <span class="pill err"><Icon name="alert-circle" size={11} /> {t("link.invalid")}</span>
          {/if}
        </div>
        <h2 id={titleId}>{heading}</h2>
      </div>

      <button
        type="button"
        class="close-btn"
        aria-label={t("link.close")}
        title={t("detail.closeEsc")}
        disabled={busy}
        onclick={onclose}
      >
        <Icon name="x" size={18} />
      </button>
    </header>

    <div class="dialog-body">
      {#if !ask}
        <div class="loading-box" aria-busy="true">
          <div class="loading-status">
            <span class="spinner" aria-hidden="true"></span>
            <span class="muted">{t("link.inspecting")}</span>
          </div>
          <Skeleton variant="text" lines={3} />
        </div>
      {:else if ask.kind === "bad"}
        <EmptyState
          icon="alert-circle"
          tone="error"
          compact
          title={t("link.notRecognized")}
          description={ask.why}
        />
      {:else if ask.kind === "mod"}
        <p class="lead muted">{t("link.websiteAsked")}</p>
        <div class="preview-card mod-preview">
          <div class="mod-thumb">
            <Thumb src={ask.mod.thumbnail_url} title={ask.mod.title} category={ask.mod.categories[0]} />
          </div>
          <div class="mod-meta">
            <div class="mod-title-row">
              <strong>{ask.mod.title}</strong>
              {#if modStatus === "installed"}
                <span class="pill ok"><Icon name="check" size={11} /> {t("common.installed")}</span>
              {:else if modStatus === "update"}
                <span class="pill warn">{t("detail.updateAvailable")}</span>
              {/if}
            </div>
            <p class="muted small">{t("card.by", { author: ask.mod.author })} · {ver(ask.mod.version)}</p>
            {#if ask.mod.summary}
              <p class="mod-summary">{ask.mod.summary}</p>
            {/if}
          </div>
        </div>
        <p class="hint muted">{t("link.depsAuto")}</p>
      {:else if ask.kind === "link"}
        <div class="banner warn security-banner" role="alert">
          <Icon name="shield-alert" size={20} />
          <div class="banner-copy">
            <strong>{t("link.unverified")}</strong>
            <span>
              {t("link.unverifiedBody")}
            </span>
          </div>
        </div>

        <div class="preview-card url-card">
          <div class="url-host">
            <Icon name="globe" size={14} />
            <span>{ask.host}</span>
          </div>
          <p class="mono url-full">{ask.link}</p>
        </div>
      {:else if ask.kind === "pack"}
        <div class="preview-card pack-header">
          <div class="pack-title-row">
            <strong>{ask.pack.name}</strong>
            <span class="pill info">
              {t("profiles.mods", { count: ask.pack.mods.length })}
            </span>
          </div>
          {#if ask.pack.author}
            <p class="muted small">{t("card.by", { author: ask.pack.author })}</p>
          {/if}
          {#if ask.pack.description}
            <p class="pack-desc">{ask.pack.description}</p>
          {/if}
        </div>

        {#if ask.pack.mods.length > 0}
          <div class="pack-list-wrap">
            <div class="pack-list-label">{t("packs.included")}</div>
            <ul class="pack-list">
              {#each ask.pack.mods as m (m.id)}
                {@const alreadyIn = app.installedById.has(m.id)}
                <li>
                  <span class="pack-mod-name truncate">{m.title}</span>
                  <span class="pack-mod-meta">
                    {#if m.version}
                      <span class="mono muted">{ver(m.version)}</span>
                    {/if}
                    {#if alreadyIn}
                      <span class="pill ok"><Icon name="check" size={11} /> {t("common.installed")}</span>
                    {/if}
                  </span>
                </li>
              {/each}
            </ul>
          </div>
        {:else}
          <EmptyState
            icon="package"
            compact
            title={t("link.emptyPack")}
            description={t("link.emptyPackBody")}
          />
        {/if}
      {/if}

      {#if ask && ask.kind !== "bad" && !app.status?.paths.mods_dir}
        <div class="banner err mods-dir-banner" role="alert">
          <Icon name="alert-triangle" size={16} />
          <span>{t("link.setModsFirst")}</span>
        </div>
      {/if}

      {#if busy}
        <div class="progress-box" role="status" aria-live="polite">
          <div class="progress-row">
            <span class="spinner" aria-hidden="true"></span>
            <span>{busyLabel}</span>
          </div>
          <div class="progress-track">
            <div class="progress-fill indeterminate"></div>
          </div>
        </div>
      {/if}
    </div>

    {#if queued > 0}
      <p class="queued-note">{t("link.queued", { count: queued })}</p>
    {/if}

    <footer class="dialog-footer">
      <button type="button" class="btn ghost" disabled={busy} onclick={onclose}>
        {ask?.kind === "bad" ? t("common.close") : t("common.cancel")}
      </button>
      {#if ask && ask.kind !== "bad"}
        <button
          type="button"
          class="btn {modStatus === 'update' ? 'gold' : 'red'}"
          class:loading={busy}
          disabled={!canInstall}
          aria-busy={busy}
          onclick={go}
        >
          {#if busy}
            <span class="spinner" aria-hidden="true"></span>
            <span>{t("common.installing")}</span>
          {:else if modStatus === "update"}
            <Icon name="refresh" size={15} />
            <span>{t("link.updateBtn")}</span>
          {:else if ask.kind === "link"}
            <Icon name="download" size={15} />
            <span>{t("link.trustInstall")}</span>
          {:else}
            <Icon name="download" size={15} />
            <span>{t("common.install")}</span>
          {/if}
        </button>
      {/if}
    </footer>
  </div>
</div>

<style>
  .deep-backdrop {
    z-index: calc(var(--z-modal) + 20);
    padding: var(--space-5);
  }

  .deep-sheet {
    width: min(520px, 100%);
    max-height: min(86vh, 720px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .dialog-header {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 16px 18px;
    border-bottom: 1px solid var(--line);
    background: rgb(255 255 255 / 0.015);
    flex: none;
  }

  .header-icon {
    width: 38px;
    height: 38px;
    border-radius: var(--radius-md);
    display: grid;
    place-items: center;
    background: var(--blue-soft);
    border: 1px solid var(--blue-border);
    color: var(--blue-text);
    flex: none;
    margin-top: 2px;
  }

  .header-icon.warn {
    background: var(--gold-soft);
    border-color: var(--gold-border);
    color: var(--gold-text);
  }

  .header-icon.err {
    background: var(--red-soft);
    border-color: var(--red-border);
    color: var(--red-text);
  }

  .header-text {
    flex: 1;
    min-width: 0;
  }

  .eyebrow-row {
    margin-bottom: 4px;
  }

  h2 {
    margin: 0;
    font-size: 1.12rem;
    font-weight: 700;
    line-height: 1.25;
    color: var(--text);
  }

  .close-btn {
    width: 36px;
    height: 36px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: var(--radius-md);
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .close-btn:hover:not(:disabled) {
    background: var(--surface-elevated);
    border-color: var(--line-hi);
    color: var(--text);
  }

  .close-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .dialog-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .loading-box {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 6px 2px;
  }

  .loading-status {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 0.9rem;
  }

  .lead {
    margin: 0;
    font-size: 0.88rem;
  }

  .small {
    margin: 0;
    font-size: 0.82rem;
  }

  .hint {
    margin: 0;
    font-size: 0.8rem;
  }

  .preview-card {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: 12px 14px;
  }

  .mod-preview {
    display: grid;
    grid-template-columns: 112px minmax(0, 1fr);
    gap: 12px;
    align-items: start;
  }

  .mod-thumb {
    width: 112px;
  }

  .mod-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .mod-title-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .mod-summary {
    margin: 2px 0 0;
    font-size: 0.83rem;
    color: var(--text-2);
    line-height: 1.4;
    display: -webkit-box;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }

  .security-banner {
    align-items: flex-start;
    line-height: 1.45;
    font-size: 0.85rem;
  }

  .banner-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .banner-copy strong {
    font-size: 0.88rem;
  }

  .url-card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    background: var(--bg-subtle);
  }

  .url-host {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--gold-text);
  }

  .url-full {
    margin: 0;
    font-size: 0.8rem;
    line-height: 1.45;
    color: var(--text-2);
    overflow-wrap: anywhere;
  }

  .pack-header {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .pack-title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pack-desc {
    margin: 4px 0 0;
    font-size: 0.84rem;
    color: var(--text-2);
    line-height: 1.4;
  }

  .pack-list-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .pack-list-label {
    font-size: 0.74rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }

  .pack-list {
    list-style: none;
    margin: 0;
    padding: 4px;
    max-height: 210px;
    overflow-y: auto;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-subtle);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pack-list li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 10px;
    border-radius: var(--radius-xs);
    font-size: 0.86rem;
  }

  .pack-list li:nth-child(even) {
    background: rgb(255 255 255 / 0.02);
  }

  .pack-mod-name {
    flex: 1;
    min-width: 0;
    color: var(--text);
  }

  .pack-mod-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    font-size: 0.76rem;
  }

  .mods-dir-banner {
    font-size: 0.84rem;
    padding: 10px 12px;
  }

  .progress-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--blue-border);
    background: var(--blue-soft);
    color: var(--blue-text);
    font-size: 0.84rem;
    font-weight: 600;
  }

  .progress-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .queued-note {
    margin: 0 0 10px;
    color: var(--muted);
    font-size: 0.82rem;
  }

  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    padding: 14px 18px;
    border-top: 1px solid var(--line);
    background: rgb(0 0 0 / 0.14);
    flex: none;
  }

  @media (max-width: 520px) {
    .deep-backdrop {
      padding: var(--space-3);
    }

    .mod-preview {
      grid-template-columns: 1fr;
    }

    .mod-thumb {
      width: 100%;
    }

    .dialog-footer .btn {
      flex: 1;
    }
  }
</style>
