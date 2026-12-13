<script module lang="ts">
  import type { ModIndex } from "./types";

  const MAX_DESC_CACHE = 64;
  const descHtmlCache = new Map<string, string>();
  let cachedIndexRef: ModIndex | null = null;
  const IGNORED_DEPS = new Set(["lovely", "balatro", "love", "love2d"]);

  function syncCacheEpoch(index: ModIndex | null) {
    if (index !== cachedIndexRef) {
      descHtmlCache.clear();
      cachedIndexRef = index;
    }
  }

  function getCachedHtml(index: ModIndex | null, id: string): string | undefined {
    syncCacheEpoch(index);
    const hit = descHtmlCache.get(id);
    if (hit !== undefined) {
      descHtmlCache.delete(id);
      descHtmlCache.set(id, hit);
    }
    return hit;
  }

  function setCachedHtml(index: ModIndex | null, id: string, html: string) {
    syncCacheEpoch(index);
    descHtmlCache.delete(id);
    descHtmlCache.set(id, html);
    if (descHtmlCache.size > MAX_DESC_CACHE) {
      const oldest = descHtmlCache.keys().next().value;
      if (oldest !== undefined) descHtmlCache.delete(oldest);
    }
  }
</script>

<script lang="ts">
  import { api } from "./api";
  import { requestOpenCreator } from "./share";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import { heavyReason, isHeavy } from "./perf";
  import { galleryImages, isSafeHttpsUrl, renderMarkdown, renderMarkdownAsync, type DocBase } from "./markdown";
  import ModGallery from "./ModGallery.svelte";
  import { backdropClose, modal } from "./modal";
  import ModButton from "./ModButton.svelte";
  import WhatsNew from "./WhatsNew.svelte";
  import ModConfigDialog from "./ModConfigDialog.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { app, compact, depAlternatives, formatError, norm, timeAgo } from "./state.svelte";
  import Thumb from "./Thumb.svelte";
  import type { IconName } from "./Icon.svelte";
  import type { LinkKind, ModEntry, ModPage, VersionEntry } from "./types";
  import { t, tSplit } from "./i18n/index.svelte";

  let { mod, onclose, onopen }: { mod: ModEntry; onclose: () => void; onopen: (m: ModEntry) => void } = $props();

  let remixing = $state(false);
  async function remix() {
    if (remixing || !mod.repo) return;
    remixing = true;
    try {
      const copy = await api.shareRemix(mod.repo);
      app.toast(t("detail.remixed", { name: copy.name }), "ok");
      requestOpenCreator(copy.id);
    } catch (e) {
      app.toastError(e, t("detail.remixFailed"));
    } finally {
      remixing = false;
    }
  }

  const titleId = "mod-detail-title";

  let html = $state<string | null>(null);
  let descError = $state<string | null>(null);
  let retryCount = $state(0);
  let confirmRemove = $state(false);
  let showConfig = $state(false);
  let sheetEl = $state<HTMLElement | null>(null);

  const ver = (v: string) => (/^\d/.test(v) ? `v${v}` : v);
  const bareVer = (v: string | null | undefined) => (v ?? "").trim().replace(/^v(?=\d)/i, "").toLowerCase();

  type Tab = "about" | "readme" | "changelog" | "versions";
  let tab = $state<Tab>("about");
  let page = $state<ModPage | null>(null);
  let pageError = $state<string | null>(null);
  let pageRetry = $state(0);
  let readmeHtml = $state("");
  let changelogHtml = $state("");
  let openNotes = $state<string[]>([]);

  /** Github and url mods show the repo README, whose relative paths point into the repo. */
  function repoBase(m: ModEntry): DocBase | null {
    if (m.source !== "github" && m.source !== "url") return null;
    const match = /^https:\/\/(?:www\.)?github\.com\/([^/\s]+)\/([^/\s#?]+)/i.exec(m.repo ?? "");
    if (!match) return null;
    const repo = match[2].replace(/\.git$/i, "");
    return {
      raw: `https://raw.githubusercontent.com/${match[1]}/${repo}/HEAD/`,
      web: `https://github.com/${match[1]}/${repo}/blob/HEAD/`,
    };
  }

  const LINK_ICONS: Record<LinkKind, IconName> = {
    source: "github",
    issues: "bug",
    releases: "tag",
    discussions: "message",
    homepage: "globe",
    thunderstore: "zap",
    website: "globe",
    index: "layers",
    download: "download",
  };

  const byParts = $derived(tSplit("card.by", "author"));
  const isFav = $derived(app.favorites.has(mod.id));
  const installedEntry = $derived(app.installedById.get(mod.id));
  const modState = $derived(app.state(mod));
  const isInstalling = $derived(!!app.busy[mod.id]);
  const isRemoving = $derived(installedEntry ? !!app.busy[installedEntry.folder] : false);
  const isBusy = $derived(isInstalling || isRemoving);
  const busyText = $derived(
    app.busyLabel[mod.id] ??
      (installedEntry ? app.busyLabel[installedEntry.folder] : undefined) ??
      (isRemoving ? t("detail.removing") : t("common.installing")),
  );
  const isGithubRepo = $derived(Boolean(mod.repo && /github\.com/i.test(mod.repo)));
  const updatedText = $derived(mod.updated_at ? timeAgo(mod.updated_at) : "");
  const downloadsText = $derived(mod.downloads ? compact(mod.downloads) : "");

  $effect(() => {
    const id = mod.id;
    const indexRef = app.index;
    const summary = mod.summary;
    const attempt = retryCount;
    const cacheKey = attempt === 0 ? `${id}\0${mod.version}` : "";
    confirmRemove = false;
    showConfig = false;
    sheetEl?.scrollTo({ top: 0 });

    if (cacheKey) {
      const cached = getCachedHtml(indexRef, cacheKey);
      if (cached !== undefined) {
        html = cached;
        descError = null;
        return;
      }
    }

    let cancelled = false;
    html = null;
    descError = null;
    api
      .getDescription(id)
      .then((md) => renderMarkdownAsync(md?.trim() ? md : summary, repoBase(mod)))
      .then((rendered) => {
        if (cacheKey && indexRef === app.index) setCachedHtml(indexRef, cacheKey, rendered);
        if (!cancelled) html = rendered;
      })
      .catch((e) => {
        if (!cancelled) descError = formatError(e).message;
      });
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    const id = mod.id;
    void pageRetry;
    let cancelled = false;
    page = null;
    pageError = null;
    readmeHtml = "";
    changelogHtml = "";
    openNotes = [];
    tab = "about";
    api
      .modPage(id)
      .then(async (p) => {
        if (cancelled) return;
        page = p;
        const [readme, changes] = await Promise.all([
          p.readme ? renderMarkdownAsync(p.readme.markdown, p.readme.base ?? null) : Promise.resolve(""),
          p.changelog ? renderMarkdownAsync(p.changelog.markdown, p.changelog.base ?? null) : Promise.resolve(""),
        ]);
        if (cancelled) return;
        readmeHtml = readme;
        changelogHtml = changes;
      })
      .catch((e) => {
        if (!cancelled) pageError = formatError(e).message;
      });
    return () => {
      cancelled = true;
    };
  });

  const gallery = $derived.by(() => {
    const out: string[] = [];
    for (const src of [...galleryImages(html ?? ""), ...galleryImages(readmeHtml)]) {
      if (!out.includes(src)) out.push(src);
    }
    if (out.length && mod.thumbnail_url && isSafeHttpsUrl(mod.thumbnail_url) && !out.includes(mod.thumbnail_url)) {
      out.unshift(mod.thumbnail_url);
    }
    return out.slice(0, 12);
  });

  const links = $derived(page?.links ?? []);
  const stats = $derived(page?.stats ?? null);
  const versions = $derived(page?.versions ?? []);
  const installedVer = $derived(bareVer(installedEntry?.marker?.version));
  const latestVer = $derived(bareVer(mod.version));

  function noteKey(v: VersionEntry, i: number) {
    return `${v.version}#${i}`;
  }

  function toggleNote(key: string) {
    openNotes = openNotes.includes(key) ? openNotes.filter((k) => k !== key) : [...openNotes, key];
  }

  function fullDate(unix?: number) {
    if (!unix) return "";
    return new Date(unix * 1000).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }

  const deps = $derived.by(() => {
    const out: { id: string; mod?: ModEntry }[] = [];
    const seen = new Set<string>();
    for (const id of mod.requires) {
      if (seen.has(id)) continue;
      seen.add(id);
      out.push({ id, mod: app.byId.get(id) });
    }
    for (const d of mod.deps ?? []) {
      const alts = depAlternatives(d).filter((a) => !IGNORED_DEPS.has(norm(a)));
      if (!alts.length) continue;
      let found: ModEntry | undefined;
      for (const a of alts) {
        found = app.findByModId(a);
        if (found) break;
      }
      const key = found?.id ?? alts.join(" or ");
      if (!seen.has(key)) {
        seen.add(key);
        out.push({ id: key, mod: found });
      }
    }
    return out;
  });

  // installed mods whose own manifests say they clash with this one (and
  // versioned rules the index alone can't check), from the backend
  let backendClashes = $state<string[]>([]);
  $effect(() => {
    const id = mod.id;
    void app.installed;
    let cancelled = false;
    api
      .conflictsBeforeInstall(id)
      .then((list) => {
        if (!cancelled) backendClashes = list;
      })
      .catch(() => {
        if (!cancelled) backendClashes = [];
      });
    return () => {
      cancelled = true;
    };
  });

  const clashes = $derived.by(() => {
    const out: string[] = [];
    const seen = new Set<string>();
    const add = (name: string) => {
      const k = norm(name);
      if (k && !seen.has(k)) {
        seen.add(k);
        out.push(name);
      }
    };
    const names = app.enabledNormNames;
    for (const conflict of mod.conflicts ?? []) {
      for (const alt of depAlternatives(conflict)) {
        if (names.has(norm(alt))) add(alt);
      }
    }
    for (const name of backendClashes) add(name);
    return out;
  });

  function openExternal(url: string) {
    if (!isSafeHttpsUrl(url)) {
      app.toast(t("detail.httpsOnly"), "err");
      return;
    }
    api.openUrl(url).catch((e) => app.toastError(e));
  }

  function onLinkClick(e: MouseEvent) {
    if (e.type === "auxclick" && e.button !== 1) return;
    const a = e.target instanceof Element ? e.target.closest("a") : null;
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href");
    if (href) openExternal(href);
  }

  async function removeInstalled() {
    if (!installedEntry) return;
    confirmRemove = false;
    await app.uninstall(installedEntry.folder);
  }
</script>

<div
  class="modal-backdrop detail-backdrop"
  role="presentation"
  use:backdropClose={{ onclose, canClose: () => !isBusy && !showConfig }}
>
  <div
    bind:this={sheetEl}
    class="modal-sheet detail-sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby={titleId}
    tabindex="-1"
    use:modal={{ onclose, canClose: () => !isBusy && !showConfig }}
  >
    <button
      type="button"
      class="close-btn"
      aria-label={t("detail.close")}
      title={t("detail.closeEsc")}
      disabled={isBusy}
      onclick={onclose}
    >
      <Icon name="x" size={18} />
    </button>

    <div class="hero">
      <div class="art" class:has-gallery={gallery.length > 0}>
        {#if gallery.length}
          <ModGallery images={gallery} title={mod.title} />
        {:else}
          <Thumb src={mod.thumbnail_url} title={mod.title} category={mod.categories[0]} big />
        {/if}
      </div>

      <div class="detail-info">
        <div class="title-block">
          <div class="title-row">
            <h2 id={titleId}>{mod.title}</h2>
            <button
              type="button"
              class="fav-btn"
              class:on={isFav}
              aria-pressed={isFav}
              aria-label={isFav ? t("card.unfavAria", { title: mod.title }) : t("card.favAria", { title: mod.title })}
              title={isFav ? t("card.unfav") : t("card.fav")}
              onclick={() => app.toggleFavorite(mod.id)}
            >
              <Icon name={isFav ? "star-filled" : "star"} size={18} />
            </button>
          </div>
          <p class="by">
            <Icon name="user" size={13} />
            <span>{byParts[0]}<strong>{mod.author}</strong>{byParts[1]}</span>
          </p>
        </div>

        <div class="pills">
          {#if mod.source === "thunderstore"}
            <span class="pill ts"><Icon name="zap" size={11} /> Thunderstore</span>
          {:else if mod.source === "github"}
            <span class="pill gh"><Icon name="github" size={11} /> GitHub</span>
          {:else if mod.source === "builtin"}
            <span class="pill ok"><Icon name="sparkles" size={11} /> {t("detail.core")}</span>
          {:else}
            <span class="pill info"><Icon name="layers" size={11} /> {t("browse.modIndex")}</span>
          {/if}

          {#each mod.categories as c}
            <span class="pill">{c}</span>
          {/each}

          {#if isHeavy(mod)}
            <span class="pill warn" title={heavyReason(mod)}><Icon name="flame" size={11} /> {t("card.heavy")}</span>
          {/if}

          {#if stats?.archived}
            <span class="pill warn" title={t("detail.page.archivedTitle")}><Icon name="alert-circle" size={11} /> {t("detail.page.archived")}</span>
          {/if}

          {#if installedEntry && !installedEntry.enabled}
            <span class="pill warn">{t("installed.disabled")}</span>
          {:else if modState === "update"}
            <span class="pill warn">{t("detail.updateAvailable")}</span>
          {/if}
        </div>

        <dl class="meta-grid">
          <div class="meta-cell">
            <dt>{t("detail.version")}</dt>
            <dd class="mono">
              {#if modState === "update" && installedEntry?.marker?.version}
                <span class="old-ver">{ver(installedEntry.marker.version)}</span>
                <span class="muted">→</span>
                <span class="new-ver">{ver(mod.version)}</span>
              {:else}
                {ver(mod.version)}
              {/if}
            </dd>
          </div>
          {#if mod.updated_at}
            <div class="meta-cell">
              <dt><Icon name="clock" size={11} /> {t("detail.updated")}</dt>
              <dd>{updatedText}</dd>
            </div>
          {/if}
          {#if mod.downloads}
            <div class="meta-cell">
              <dt><Icon name="download" size={11} /> {t("detail.downloads")}</dt>
              <dd>{downloadsText}</dd>
            </div>
          {/if}
          {#if stats}
            <div class="meta-cell" title={t("detail.page.starsTitle", { n: stats.stars })}>
              <dt><Icon name="star" size={11} /> {t("detail.page.stars")}</dt>
              <dd>{compact(stats.stars)}</dd>
            </div>
            {#if stats.license}
              <div class="meta-cell">
                <dt><Icon name="scale" size={11} /> {t("detail.page.license")}</dt>
                <dd>{stats.license}</dd>
              </div>
            {/if}
          {/if}
        </dl>

        <WhatsNew
          modId={mod.id}
          installedVersion={installedEntry?.marker?.version ?? null}
          latestVersion={mod.version}
        />

        <div class="action-bar">
          <div class="primary-action">
            <ModButton {mod} wide />
          </div>

          {#if installedEntry || (mod.repo && (!links.length || mod.made_with_app))}
            <div class="secondary-actions">
              {#if installedEntry}
                <button
                  type="button"
                  class="btn ghost sm"
                  disabled={isBusy}
                  onclick={() => (showConfig = true)}
                >
                  <Icon name="sliders" size={14} />
                  <span>{t("detail.configure")}</span>
                </button>

                {#if confirmRemove}
                  <button
                    type="button"
                    class="btn danger sm"
                    disabled={isBusy}
                    onclick={removeInstalled}
                  >
                    <Icon name="trash" size={14} />
                    <span>{t("bulk.confirmRemove")}</span>
                  </button>
                  <button
                    type="button"
                    class="btn ghost sm"
                    disabled={isBusy}
                    onclick={() => (confirmRemove = false)}
                  >
                    {t("common.cancel")}
                  </button>
                {:else}
                  <button
                    type="button"
                    class="btn ghost sm remove-trigger"
                    class:loading={isRemoving}
                    disabled={isBusy}
                    aria-busy={isRemoving}
                    onclick={() => (confirmRemove = true)}
                  >
                    {#if isRemoving}
                      <span class="spinner" aria-hidden="true"></span>
                      <span>{t("task.removing")}</span>
                    {:else}
                      <Icon name="trash" size={14} />
                      <span>{t("common.remove")}</span>
                    {/if}
                  </button>
                {/if}
              {/if}

              {#if mod.made_with_app && mod.repo}
                <button
                  type="button"
                  class="btn ghost sm"
                  disabled={remixing}
                  title={t("detail.remixTitle")}
                  onclick={() => void remix()}
                >
                  {#if remixing}<span class="spinner" aria-hidden="true"></span>{:else}<Icon name="sparkles" size={14} />{/if}
                  <span>{t("detail.remix")}</span>
                </button>
              {/if}

              {#if mod.repo && !links.length}
                <button
                  type="button"
                  class="btn ghost sm repo-btn"
                  onclick={() => api.openUrl(mod.repo!)}
                >
                  <Icon name={isGithubRepo ? "github" : "external-link"} size={14} />
                  <span>{t("detail.projectPage")}</span>
                  <Icon name="arrow-up-right" size={13} />
                </button>
              {/if}
            </div>
          {/if}

          {#if isBusy}
            <div class="busy-bar" role="status" aria-live="polite">
              <div class="busy-label">
                <span class="spinner" aria-hidden="true"></span>
                <span>{busyText}</span>
              </div>
              <div class="progress-track">
                <div class="progress-fill {isRemoving ? 'red' : 'gold'} indeterminate"></div>
              </div>
            </div>
          {/if}
        </div>

        {#if links.length}
          <nav class="links" aria-label={t("detail.page.links")}>
            {#each links as l (l.url)}
              <button type="button" class="link-chip" title={l.url} onclick={() => openExternal(l.url)}>
                <Icon name={LINK_ICONS[l.kind] ?? "external-link"} size={13} />
                <span>{l.label}</span>
              </button>
            {/each}
          </nav>
        {/if}
      </div>
    </div>

    {#if deps.length}
      <section class="deps-box" aria-label={t("detail.deps")}>
        <div class="deps-head">
          <span class="deps-title">
            <Icon name="package" size={14} />
            <span>{t("detail.deps")}</span>
          </span>
          <span class="deps-hint">{t("detail.depsHint")}</span>
        </div>
        <div class="deps-list">
          {#each deps as d (d.id)}
            {#if d.mod && app.installedById.has(d.id)}
              <button
                type="button"
                class="pill ok link dep-pill"
                title={t("detail.depInstalledTitle")}
                onclick={() => onopen(d.mod!)}
              >
                <Icon name="check" size={12} />
                <span>{d.mod.title}</span>
                <span class="dep-tag">{t("detail.depInstalled")}</span>
              </button>
            {:else if d.mod}
              <button
                type="button"
                class="pill info link dep-pill"
                title={t("detail.depAvailableTitle")}
                onclick={() => onopen(d.mod!)}
              >
                <Icon name="download" size={12} />
                <span>{d.mod.title}</span>
                <Icon name="chevron-right" size={12} />
              </button>
            {:else}
              <span
                class="pill warn dep-pill"
                title={t("detail.depManualTitle")}
              >
                <Icon name="alert-circle" size={12} />
                <span>{d.id.replace(/^\w+:/, "")}</span>
                <span class="dep-tag">{t("detail.depManual")}</span>
              </span>
            {/if}
          {/each}
        </div>
      </section>
    {/if}

    {#if clashes.length}
      <div class="banner err clash" role="alert">
        <Icon name="alert-triangle" size={18} />
        <div class="clash-copy">
          <strong>{t("detail.conflict")}</strong>
          <span>
            {t("detail.conflictBody", { count: clashes.length, names: clashes.join(", ") })}
          </span>
        </div>
      </div>
    {/if}

    <section class="desc-section" aria-label={t("detail.description")}>
      <div class="tabs" role="tablist" aria-label={t("detail.page.pageSections")}>
        <button type="button" role="tab" class="tab" aria-selected={tab === "about"} onclick={() => (tab = "about")}>
          <Icon name="info" size={14} /> {t("detail.page.tabAbout")}
        </button>
        {#if page?.readme}
          <button type="button" role="tab" class="tab" aria-selected={tab === "readme"} onclick={() => (tab = "readme")}>
            <Icon name="file-text" size={14} /> README
          </button>
        {/if}
        {#if page?.changelog}
          <button type="button" role="tab" class="tab" aria-selected={tab === "changelog"} onclick={() => (tab = "changelog")}>
            <Icon name="sparkles" size={14} /> {t("detail.page.tabChangelog")}
          </button>
        {/if}
        {#if versions.length}
          <button type="button" role="tab" class="tab" aria-selected={tab === "versions"} onclick={() => (tab = "versions")}>
            <Icon name="tag" size={14} /> {t("detail.page.tabVersions")} <span class="tab-count">{versions.length}</span>
          </button>
        {/if}
        {#if !page && !pageError}
          <span class="tabs-loading" aria-live="polite"><span class="spinner" aria-hidden="true"></span> {t("detail.page.loadingMore")}</span>
        {/if}
      </div>

      {#if page?.notices.length}
        <p class="notice"><Icon name="info" size={13} /> {page.notices.join(" ")}</p>
      {:else if pageError}
        <p class="notice">
          <Icon name="alert-circle" size={13} /> {t("detail.page.pageFailed", { error: pageError })}
          <button type="button" class="text-btn" onclick={() => (pageRetry += 1)}>{t("detail.page.retry")}</button>
        </p>
      {/if}

      {#if tab === "readme" && page?.readme}
        <div class="desc md-body" role="presentation" onclick={onLinkClick} onauxclick={onLinkClick}>
          {@html readmeHtml}
        </div>
        {#if page.readme.url}
          <button type="button" class="text-btn more" onclick={() => openExternal(page!.readme!.url!)}>
            {t("detail.page.openReadme")} <Icon name="arrow-up-right" size={12} />
          </button>
        {/if}
      {:else if tab === "changelog" && page?.changelog}
        <div class="desc md-body" role="presentation" onclick={onLinkClick} onauxclick={onLinkClick}>
          {@html changelogHtml}
        </div>
        {#if page.changelog.url}
          <button type="button" class="text-btn more" onclick={() => openExternal(page!.changelog!.url!)}>
            {t("detail.page.openChangelog")} <Icon name="arrow-up-right" size={12} />
          </button>
        {/if}
      {:else if tab === "versions" && versions.length}
        <ol class="versions" aria-label={t("detail.page.versionHistory")}>
          {#each versions as v, i (noteKey(v, i))}
            {@const key = noteKey(v, i)}
            {@const isInstalled = !!installedVer && bareVer(v.version) === installedVer}
            {@const isLatest = bareVer(v.version) === latestVer}
            <li class="version" class:current={isLatest}>
              <div class="version-row">
                <div class="version-main">
                  <span class="version-tag mono">{ver(v.version)}</span>
                  {#if v.title}<span class="version-title">{v.title}</span>{/if}
                  {#if isLatest}<span class="pill ok">{t("detail.page.latest")}</span>{/if}
                  {#if isInstalled}<span class="pill info">{t("detail.page.installed")}</span>{/if}
                  {#if v.prerelease}<span class="pill warn">{t("detail.page.prerelease")}</span>{/if}
                </div>
                <div class="version-meta">
                  {#if v.published_at}<span title={fullDate(v.published_at)}>{timeAgo(v.published_at)}</span>{/if}
                  {#if v.downloads != null}
                    <span title={t("detail.page.versionDownloads", { n: v.downloads })}><Icon name="download" size={11} /> {compact(v.downloads)}</span>
                  {/if}
                  {#if v.body}
                    <button
                      type="button"
                      class="text-btn"
                      aria-expanded={openNotes.includes(key)}
                      onclick={() => toggleNote(key)}
                    >
                      {openNotes.includes(key) ? t("detail.page.hideNotes") : t("detail.page.notes")}
                    </button>
                  {/if}
                  {#if v.url}
                    <button type="button" class="icon-link" title={t("detail.page.openVersion")} aria-label={t("detail.page.openVersionLabel", { version: v.version })} onclick={() => openExternal(v.url!)}>
                      <Icon name="arrow-up-right" size={13} />
                    </button>
                  {/if}
                </div>
              </div>
              {#if v.body && openNotes.includes(key)}
                <div class="version-notes md-body" onclick={onLinkClick} onauxclick={onLinkClick} role="presentation">
                  {@html renderMarkdown(v.body)}
                </div>
              {/if}
            </li>
          {/each}
        </ol>
        {#if page?.versions_url}
          <button type="button" class="text-btn more" onclick={() => openExternal(page!.versions_url!)}>
            {t("detail.page.allVersions")} <Icon name="arrow-up-right" size={12} />
          </button>
        {/if}
      {:else}
      <div class="desc md-body" role="presentation" onclick={onLinkClick} onauxclick={onLinkClick}>
        {#if html !== null}
          {#if html.trim()}
            {@html html}
          {:else}
            <EmptyState
              icon="info"
              compact
              title={t("detail.noDesc")}
              description={t("detail.noDescBody")}
            />
          {/if}
        {:else if descError}
          {#if mod.summary}
            <p class="fallback-summary">{mod.summary}</p>
            <div class="banner warn desc-error-banner" role="status">
              <Icon name="alert-circle" size={16} />
              <span class="desc-error-text">{t("detail.readmeFailed", { error: descError })}</span>
              <button
                type="button"
                class="btn ghost sm"
                onclick={() => (retryCount += 1)}
              >
                {t("common.retry")}
              </button>
            </div>
          {:else}
            <EmptyState
              icon="alert-circle"
              tone="warn"
              compact
              title={t("detail.descFailed")}
              description={descError}
              actionLabel={t("browse.tryAgain")}
              actionTone="ghost"
              onaction={() => (retryCount += 1)}
            />
          {/if}
        {:else}
          <div class="desc-skeleton" aria-busy="true">
            <span class="sr-only">{t("detail.loadingDesc", { title: mod.title })}</span>
            <Skeleton variant="text" lines={4} />
            <Skeleton variant="text" lines={3} />
          </div>
        {/if}
      </div>
      {/if}
    </section>
  </div>
</div>

{#if showConfig && installedEntry}
  <ModConfigDialog
    folder={installedEntry.folder}
    title={mod.title}
    onclose={() => (showConfig = false)}
  />
{/if}

<style>
  .detail-backdrop {
    z-index: var(--z-modal);
    padding: var(--space-5);
  }

  .detail-sheet {
    width: min(920px, 100%);
    max-height: min(90vh, 880px);
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .close-btn {
    position: absolute;
    top: 14px;
    right: 14px;
    z-index: 2;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text-2);
    cursor: pointer;
    box-shadow: var(--shadow-sm);
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .close-btn:hover:not(:disabled) {
    background: var(--surface-hover);
    border-color: var(--line-strong);
    color: var(--text);
  }

  .close-btn:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .hero {
    display: grid;
    grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
    gap: 22px;
    align-items: start;
  }

  .art {
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-md);
  }

  .detail-info {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .title-block {
    padding-right: 44px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title-row {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: 1.48rem;
    font-weight: 800;
    line-height: 1.2;
    letter-spacing: -0.01em;
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .fav-btn {
    width: 34px;
    height: 34px;
    flex: none;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--muted);
    cursor: pointer;
    margin-top: -2px;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out),
      transform var(--dur-fast) var(--ease-out);
  }

  .fav-btn:hover {
    background: var(--surface-hover);
    border-color: var(--line-hi);
    color: var(--gold-text);
  }

  .fav-btn:active {
    transform: scale(0.94);
  }

  .fav-btn.on {
    background: var(--gold-soft);
    border-color: var(--gold-border);
    color: var(--gold);
  }

  .by {
    margin: 0;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.88rem;
    color: var(--muted);
  }

  .by strong {
    color: var(--text-2);
    font-weight: 600;
  }

  .pills {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .meta-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(96px, 1fr));
    gap: 8px;
    margin: 0;
  }

  .meta-cell {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 7px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .meta-cell dt {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 0.7rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
  }

  .meta-cell dd {
    margin: 0;
    font-size: 0.86rem;
    font-weight: 600;
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .old-ver {
    color: var(--muted);
    text-decoration: line-through;
    font-size: 0.78rem;
  }

  .new-ver {
    color: var(--gold-text);
  }

  .action-bar {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 2px;
  }

  .primary-action {
    width: 100%;
  }

  .secondary-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .secondary-actions .btn {
    flex: 1 1 auto;
  }

  .remove-trigger:hover:not(:disabled) {
    border-color: var(--red-border);
    color: var(--red-text);
  }

  .busy-bar {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line-hi);
    background: var(--panel);
    font-size: 0.8rem;
    color: var(--text-2);
  }

  .busy-label {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }

  .deps-box {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .deps-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 12px;
  }

  .deps-title {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.8rem;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
  }

  .deps-hint {
    font-size: 0.76rem;
    color: var(--muted);
  }

  .deps-list {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 7px;
  }

  .dep-pill {
    font-size: 0.78rem;
    padding: 0.24rem 0.65rem;
    gap: 5px;
  }

  .dep-tag {
    font-size: 0.68rem;
    opacity: 0.82;
    font-weight: 500;
  }

  .clash {
    align-items: flex-start;
    line-height: 1.45;
  }

  .clash-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .clash-copy strong {
    font-size: 0.9rem;
  }

  .desc-section {
    border-top: 1px solid var(--line);
    padding-top: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .desc-skeleton {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 4px 0;
  }

  .fallback-summary {
    margin: 0 0 12px;
    color: var(--text-2);
  }

  .desc-error-banner {
    justify-content: space-between;
    flex-wrap: wrap;
    font-size: 0.84rem;
  }

  .desc-error-text {
    flex: 1;
    min-width: 180px;
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .link-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text-2);
    font: inherit;
    font-size: 0.78rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .link-chip:hover {
    background: var(--surface-hover);
    border-color: var(--line-hi);
    color: var(--text);
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    border-bottom: 1px solid var(--line);
    margin-top: -4px;
  }

  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    margin-bottom: -1px;
    border: none;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 0.86rem;
    font-weight: 700;
    cursor: pointer;
    transition:
      color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }

  .tab:hover {
    color: var(--text-2);
  }

  .tab[aria-selected="true"] {
    color: var(--text);
    border-bottom-color: var(--gold);
  }

  .tab-count {
    font-size: 0.7rem;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--surface-elevated);
    color: var(--text-2);
  }

  .tabs-loading {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 0.76rem;
    color: var(--muted);
  }

  .notice {
    margin: 0;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 0.8rem;
    color: var(--muted);
  }

  .text-btn {
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    font-size: 0.8rem;
    font-weight: 600;
    color: var(--blue-text);
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .text-btn:hover {
    text-decoration: underline;
  }

  .text-btn.more {
    align-self: flex-start;
  }

  .versions {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }

  .version {
    padding: 10px 14px;
    background: var(--panel);
  }

  .version + .version {
    border-top: 1px solid var(--line);
  }

  .version.current {
    box-shadow: inset 3px 0 0 var(--gold);
  }

  .version-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 14px;
  }

  .version-main {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    min-width: 0;
  }

  .version-tag {
    font-weight: 700;
    color: var(--text);
  }

  .version-title {
    color: var(--text-2);
    font-size: 0.86rem;
    overflow-wrap: anywhere;
  }

  .version-meta {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 0.78rem;
    color: var(--muted);
  }

  .version-meta span {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .icon-link {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: none;
    color: var(--text-2);
    cursor: pointer;
  }

  .icon-link:hover {
    color: var(--text);
    border-color: var(--line-hi);
  }

  .version-notes {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px dashed var(--line);
    font-size: 0.86rem;
  }

  @media (max-width: 760px) {
    .detail-backdrop {
      padding: var(--space-3);
    }

    .detail-sheet {
      padding: 18px;
      gap: 14px;
    }

    .hero {
      grid-template-columns: 1fr;
      gap: 16px;
    }

    .art {
      margin-top: 38px;
    }

    .title-block {
      padding-right: 0;
    }

    h2 {
      font-size: 1.32rem;
    }

    .secondary-actions {
      flex-direction: column;
    }

    .secondary-actions .btn {
      width: 100%;
    }
  }
</style>
