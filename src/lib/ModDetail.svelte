<script lang="ts">
  import { api } from "./api";
  import EmptyState from "./EmptyState.svelte";
  import Icon from "./Icon.svelte";
  import { renderMarkdown } from "./markdown";
  import { backdropClose, modal } from "./modal";
  import ModButton from "./ModButton.svelte";
  import ModConfigDialog from "./ModConfigDialog.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { app, compact, depAlternatives, formatError, norm, timeAgo } from "./state.svelte";
  import Thumb from "./Thumb.svelte";
  import type { ModEntry } from "./types";

  let { mod, onclose, onopen }: { mod: ModEntry; onclose: () => void; onopen: (m: ModEntry) => void } = $props();

  const titleId = "mod-detail-title";

  let html = $state<string | null>(null);
  let descError = $state<string | null>(null);
  let retryCount = $state(0);
  let confirmRemove = $state(false);
  let showConfig = $state(false);
  let sheetEl = $state<HTMLElement | null>(null);

  const ver = (v: string) => (/^\d/.test(v) ? `v${v}` : v);

  const isFav = $derived(app.favorites.has(mod.id));
  const installedEntry = $derived(app.installedById.get(mod.id));
  const modState = $derived(app.state(mod));
  const isInstalling = $derived(!!app.busy[mod.id]);
  const isRemoving = $derived(installedEntry ? !!app.busy[installedEntry.folder] : false);
  const isBusy = $derived(isInstalling || isRemoving);
  const busyText = $derived(
    app.busyLabel[mod.id] ??
      (installedEntry ? app.busyLabel[installedEntry.folder] : undefined) ??
      (isRemoving ? "Removing mod..." : "Installing..."),
  );
  const isGithubRepo = $derived(Boolean(mod.repo && /github\.com/i.test(mod.repo)));

  $effect(() => {
    const id = mod.id;
    void retryCount;
    html = null;
    descError = null;
    confirmRemove = false;
    showConfig = false;
    sheetEl?.scrollTo({ top: 0 });

    api
      .getDescription(id)
      .then((md) => {
        if (id !== mod.id) return;
        const source = md?.trim() ? md : mod.summary;
        html = renderMarkdown(source ?? "");
      })
      .catch((e) => {
        if (id !== mod.id) return;
        descError = formatError(e).message;
      });
  });

  // deps from the index plus the mod's own manifest, minus the ones the app handles itself
  const deps = $derived.by(() => {
    const out: { id: string; mod?: ModEntry }[] = mod.requires.map((id) => ({ id, mod: app.byId.get(id) }));
    for (const d of mod.deps ?? []) {
      const alts = depAlternatives(d).filter((a) => !["lovely", "balatro"].includes(norm(a)));
      if (!alts.length) continue;
      const found = alts.map((a) => app.findByModId(a)).find(Boolean);
      const key = found?.id ?? alts.join(" or ");
      if (!out.some((o) => o.id === key)) out.push({ id: key, mod: found });
    }
    return out;
  });

  // conflicts with mods that are turned on right now
  const clashes = $derived.by(() => {
    const names = new Set(
      app.installed.filter((i) => i.enabled).flatMap((i) => [norm(i.folder), norm(i.marker?.title ?? "")]),
    );
    return (mod.conflicts ?? []).flatMap(depAlternatives).filter((c) => names.has(norm(c)));
  });

  // links inside descriptions open in the real browser, not inside the app
  function onLinkClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (a?.href && /^(https?|mailto):/i.test(a.href)) {
      e.preventDefault();
      api.openUrl(a.href).catch(() => {});
    }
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
      aria-label="Close mod details"
      title="Close (Esc)"
      disabled={isBusy}
      onclick={onclose}
    >
      <Icon name="x" size={18} />
    </button>

    <div class="hero">
      <div class="art">
        <Thumb src={mod.thumbnail_url} title={mod.title} category={mod.categories[0]} big />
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
              aria-label={isFav ? `Remove ${mod.title} from favorites` : `Add ${mod.title} to favorites`}
              title={isFav ? "Remove from favorites" : "Add to favorites"}
              onclick={() => app.toggleFavorite(mod.id)}
            >
              <Icon name={isFav ? "star-filled" : "star"} size={18} />
            </button>
          </div>
          <p class="by">
            <Icon name="user" size={13} />
            <span>by <strong>{mod.author}</strong></span>
          </p>
        </div>

        <div class="pills">
          {#if mod.source === "thunderstore"}
            <span class="pill ts"><Icon name="zap" size={11} /> Thunderstore</span>
          {:else if mod.source === "github"}
            <span class="pill gh"><Icon name="github" size={11} /> GitHub</span>
          {:else if mod.source === "builtin"}
            <span class="pill ok"><Icon name="sparkles" size={11} /> Core</span>
          {:else}
            <span class="pill info"><Icon name="layers" size={11} /> Mod Index</span>
          {/if}

          {#each mod.categories as c}
            <span class="pill">{c}</span>
          {/each}

          {#if installedEntry && !installedEntry.enabled}
            <span class="pill warn">Disabled</span>
          {:else if modState === "update"}
            <span class="pill warn">Update available</span>
          {/if}
        </div>

        <dl class="meta-grid">
          <div class="meta-cell">
            <dt>Version</dt>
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
              <dt><Icon name="clock" size={11} /> Updated</dt>
              <dd>{timeAgo(mod.updated_at)}</dd>
            </div>
          {/if}
          {#if mod.downloads}
            <div class="meta-cell">
              <dt><Icon name="download" size={11} /> Downloads</dt>
              <dd>{compact(mod.downloads)}</dd>
            </div>
          {/if}
        </dl>

        <div class="action-bar">
          <div class="primary-action">
            <ModButton {mod} wide />
          </div>

          {#if installedEntry || mod.repo}
            <div class="secondary-actions">
              {#if installedEntry}
                <button
                  type="button"
                  class="btn ghost sm"
                  disabled={isBusy}
                  onclick={() => (showConfig = true)}
                >
                  <Icon name="sliders" size={14} />
                  <span>Configure</span>
                </button>

                {#if confirmRemove}
                  <button
                    type="button"
                    class="btn danger sm"
                    disabled={isBusy}
                    onclick={removeInstalled}
                  >
                    <Icon name="trash" size={14} />
                    <span>Confirm remove</span>
                  </button>
                  <button
                    type="button"
                    class="btn ghost sm"
                    disabled={isBusy}
                    onclick={() => (confirmRemove = false)}
                  >
                    Cancel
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
                      <span>Removing...</span>
                    {:else}
                      <Icon name="trash" size={14} />
                      <span>Remove</span>
                    {/if}
                  </button>
                {/if}
              {/if}

              {#if mod.repo}
                <button
                  type="button"
                  class="btn ghost sm repo-btn"
                  onclick={() => api.openUrl(mod.repo!)}
                >
                  <Icon name={isGithubRepo ? "github" : "external-link"} size={14} />
                  <span>Project page</span>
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
      </div>
    </div>

    {#if deps.length}
      <section class="deps-box" aria-label="Dependencies">
        <div class="deps-head">
          <span class="deps-title">
            <Icon name="package" size={14} />
            <span>Dependencies</span>
          </span>
          <span class="deps-hint">Missing mods are installed automatically</span>
        </div>
        <div class="deps-list">
          {#each deps as d (d.id)}
            {#if d.mod && app.installedById.has(d.id)}
              <button
                type="button"
                class="pill ok link dep-pill"
                title="Installed — click to view mod details"
                onclick={() => onopen(d.mod!)}
              >
                <Icon name="check" size={12} />
                <span>{d.mod.title}</span>
                <span class="dep-tag">installed</span>
              </button>
            {:else if d.mod}
              <button
                type="button"
                class="pill info link dep-pill"
                title="Available in mod list — click to view details"
                onclick={() => onopen(d.mod!)}
              >
                <Icon name="download" size={12} />
                <span>{d.mod.title}</span>
                <Icon name="chevron-right" size={12} />
              </button>
            {:else}
              <span
                class="pill warn dep-pill"
                title="Not in the mod list — you'll need to install this dependency manually"
              >
                <Icon name="alert-circle" size={12} />
                <span>{d.id.replace(/^\w+:/, "")}</span>
                <span class="dep-tag">manual</span>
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
          <strong>Mod conflict detected</strong>
          <span>
            Doesn't work with {clashes.join(", ")}, which {clashes.length === 1 ? "is" : "are"} currently enabled.
          </span>
        </div>
      </div>
    {/if}

    <section class="desc-section" aria-label="Description">
      <div class="desc-head">
        <h3 class="section-title">About this mod</h3>
      </div>

      <div class="desc" onclick={onLinkClick} role="presentation">
        {#if html !== null}
          {#if html.trim()}
            {@html html}
          {:else}
            <EmptyState
              icon="info"
              compact
              title="No description provided"
              description="This mod didn't include a README or summary."
            />
          {/if}
        {:else if descError}
          {#if mod.summary}
            <p class="fallback-summary">{mod.summary}</p>
            <div class="banner warn desc-error-banner" role="status">
              <Icon name="alert-circle" size={16} />
              <span class="desc-error-text">Couldn't load the full README ({descError})</span>
              <button
                type="button"
                class="btn ghost sm"
                onclick={() => (retryCount += 1)}
              >
                Retry
              </button>
            </div>
          {:else}
            <EmptyState
              icon="alert-circle"
              tone="warn"
              compact
              title="Couldn't load description"
              description={descError}
              actionLabel="Try again"
              actionTone="ghost"
              onaction={() => (retryCount += 1)}
            />
          {/if}
        {:else}
          <div class="desc-skeleton" aria-busy="true">
            <span class="sr-only">Loading description for {mod.title}...</span>
            <Skeleton variant="text" lines={4} />
            <Skeleton variant="text" lines={3} />
          </div>
        {/if}
      </div>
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

  .desc-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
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

  /* ========================================================================
     Markdown README Typography
     ======================================================================== */

  .desc {
    line-height: 1.65;
    color: var(--text-2);
    font-size: 0.94rem;
    overflow-wrap: anywhere;
  }

  .desc :global(> :first-child) {
    margin-top: 0;
  }

  .desc :global(> :last-child) {
    margin-bottom: 0;
  }

  .desc :global(h1),
  .desc :global(h2),
  .desc :global(h3),
  .desc :global(h4) {
    color: var(--text);
    font-weight: 700;
    line-height: 1.3;
    margin: 1.4em 0 0.55em;
    letter-spacing: -0.01em;
  }

  .desc :global(h1) {
    font-size: 1.42rem;
    padding-bottom: 0.35em;
    border-bottom: 1px solid var(--line);
  }

  .desc :global(h2) {
    font-size: 1.2rem;
    padding-bottom: 0.28em;
    border-bottom: 1px solid var(--line-subtle);
  }

  .desc :global(h3) {
    font-size: 1.05rem;
  }

  .desc :global(h4) {
    font-size: 0.96rem;
    color: var(--text-2);
  }

  .desc :global(p) {
    margin: 0 0 0.9em;
  }

  .desc :global(ul),
  .desc :global(ol) {
    margin: 0 0 0.95em;
    padding-left: 1.5em;
  }

  .desc :global(li) {
    margin: 0.3em 0;
  }

  .desc :global(li > ul),
  .desc :global(li > ol) {
    margin: 0.3em 0 0.2em;
  }

  .desc :global(a) {
    color: var(--blue-text);
    text-decoration: underline;
    text-decoration-color: rgb(75 156 245 / 0.45);
    text-underline-offset: 2px;
    transition: color var(--dur-fast) var(--ease-out), text-decoration-color var(--dur-fast) var(--ease-out);
  }

  .desc :global(a:hover) {
    color: var(--blue-hover);
    text-decoration-color: currentColor;
  }

  .desc :global(strong) {
    color: var(--text);
    font-weight: 700;
  }

  .desc :global(blockquote) {
    margin: 1em 0;
    padding: 0.7em 1em;
    border-left: 3px solid var(--blue);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    background: var(--panel);
    color: var(--text-2);
  }

  .desc :global(blockquote p:last-child) {
    margin-bottom: 0;
  }

  .desc :global(code) {
    font-family: var(--font-mono);
    font-size: 0.85em;
    background: var(--surface-elevated);
    border: 1px solid var(--line);
    border-radius: var(--radius-xs);
    padding: 0.12em 0.4em;
    color: var(--text);
  }

  .desc :global(pre) {
    margin: 1em 0;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-subtle);
    border: 1px solid var(--line);
    overflow-x: auto;
    line-height: 1.5;
  }

  .desc :global(pre code) {
    background: none;
    border: none;
    padding: 0;
    font-size: 0.84rem;
    color: var(--text-2);
  }

  .desc :global(.md-table) {
    width: 100%;
    overflow-x: auto;
    margin: 1em 0;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
  }

  .desc :global(table) {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.86rem;
    text-align: left;
  }

  .desc :global(th),
  .desc :global(td) {
    padding: 8px 12px;
    border-bottom: 1px solid var(--line);
  }

  .desc :global(tr:last-child td) {
    border-bottom: none;
  }

  .desc :global(th) {
    background: var(--surface-elevated);
    color: var(--text);
    font-weight: 700;
  }

  .desc :global(tbody tr:nth-child(even)) {
    background: rgb(255 255 255 / 0.02);
  }

  .desc :global(hr) {
    border: none;
    border-top: 1px solid var(--line);
    margin: 1.4em 0;
  }

  .desc :global(img) {
    max-width: 100%;
    height: auto;
    border-radius: var(--radius-sm);
    vertical-align: middle;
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
