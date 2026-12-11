<script lang="ts">
  import { api, errText } from "./api";
  import { renderMarkdown } from "./markdown";
  import { timeAgo } from "./state.svelte";
  import type { ChangeNote, ModChangelog } from "./types";

  let {
    modId,
    installedVersion = null,
    latestVersion = null,
    compact = false,
  }: {
    modId: string;
    installedVersion?: string | null;
    latestVersion?: string | null;
    compact?: boolean;
  } = $props();

  // Session cache so collapsing, or opening the same mod again, doesn't refetch.
  // A tick makes the derived notice Map writes; the Map itself isn't stateful.
  const cache = new Map<string, ModChangelog>();
  let cacheTick = $state(0);
  let openId = $state<string | null>(null);
  let loadingId = $state<string | null>(null);
  let error = $state<{ id: string; text: string } | null>(null);
  let root = $state<HTMLDivElement | null>(null);

  const open = $derived(openId === modId);
  const loading = $derived(loadingId === modId);
  const changelog = $derived(cacheTick >= 0 ? (cache.get(modId) ?? null) : null);
  const activeError = $derived(error?.id === modId ? error.text : null);
  const panelId = $derived(`whats-new-${modId.replace(/[^a-zA-Z0-9_-]/g, "-")}`);
  const label = $derived.by(() => {
    const installed = installedVersion?.trim();
    const latest = latestVersion?.trim();
    if (installed && latest && installed !== latest) return `what's new in ${latest}`;
    return "what's new";
  });

  function heading(note: ChangeNote): { version: string; title: string | null } {
    const version = note.version || note.title;
    const title = note.title && note.title !== note.version ? note.title : null;
    return { version, title };
  }

  function toggle() {
    const id = modId;
    if (openId === id) {
      openId = null;
      return;
    }
    openId = id;
    if (cache.has(id) || loadingId === id) {
      if (error?.id === id) error = null;
      return;
    }
    void load(id);
  }

  async function load(id: string) {
    loadingId = id;
    if (error?.id === id) error = null;
    try {
      const cl = await api.modChangelog(id);
      cache.set(id, cl);
      cacheTick += 1;
      if (error?.id === id) error = null;
    } catch (e) {
      cache.delete(id);
      error = { id, text: errText(e) };
    } finally {
      if (loadingId === id) loadingId = null;
    }
  }

  function onLinkClick(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (a?.href) {
      e.preventDefault();
      api.openUrl(a.href).catch(() => {});
    }
  }

  function onWindowClick(e: MouseEvent) {
    if (!compact || !open) return;
    const t = e.target;
    if (t instanceof Node && root && !root.contains(t)) openId = null;
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (compact && open && e.key === "Escape") openId = null;
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="whatsnew" class:compact class:open bind:this={root}>
  <button
    class="btn ghost sm"
    type="button"
    aria-expanded={open}
    aria-controls={panelId}
    onclick={toggle}
  >
    {label}
  </button>
  {#if open}
    <div class="panel" class:pop={compact} id={panelId} role="region" aria-label="what's new" aria-busy={loading}>
      {#if loading && !changelog}
        <p class="muted">loading changes...</p>
      {:else if activeError && !changelog}
        <p class="muted">{activeError}</p>
        <button class="btn ghost sm" type="button" onclick={() => load(modId)}>retry</button>
      {:else if changelog}
        {#if changelog.notes.length === 0}
          <p class="muted">
            {installedVersion?.trim() ? "no changes since this version." : "no release notes yet."}
          </p>
        {:else}
          <p class="kind">{changelog.source === "commits" ? "recent commits" : "release notes"}</p>
          {#each changelog.notes as note, i (note.url ?? `${note.version ?? note.title}-${i}`)}
            {@const head = heading(note)}
            <article>
              <header>
                <span class="ver">{head.version}</span>
                {#if note.published_at}<span class="muted">{timeAgo(note.published_at)}</span>{/if}
              </header>
              {#if head.title}<p class="subject">{head.title}</p>{/if}
              {#if note.body}
                <div class="body" onclick={onLinkClick} role="presentation">
                  {@html renderMarkdown(note.body)}
                </div>
              {/if}
            </article>
          {/each}
        {/if}
        {#if changelog.url}
          <button class="gh" type="button" onclick={() => changelog.url && api.openUrl(changelog.url)}>
            view on github ↗
          </button>
        {/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .whatsnew {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    min-width: 0;
    max-width: 100%;
  }
  .whatsnew.compact {
    flex: none;
  }
  .whatsnew.compact.open {
    z-index: 20;
  }
  .panel {
    width: 100%;
    max-height: 360px;
    overflow: auto;
    background: var(--bg);
    border: 1px solid var(--line-hi);
    border-radius: 12px;
    padding: 10px 12px;
    text-align: left;
  }
  .panel.pop {
    position: absolute;
    z-index: 20;
    top: calc(100% + 6px);
    right: 0;
    width: 360px;
    max-width: calc(100vw - 24px);
    max-height: 320px;
    overflow: auto;
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.45);
  }
  .kind {
    margin: 0;
    color: var(--muted);
    font-size: 0.75rem;
  }
  article {
    padding: 8px 0;
  }
  article + article {
    border-top: 1px solid var(--line);
  }
  header {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    align-items: baseline;
  }
  .ver {
    color: var(--gold);
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  .subject {
    margin: 2px 0 0;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .body {
    color: var(--text-2);
    font-size: 0.85rem;
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .body :global(p) {
    margin: 0.4em 0;
  }
  .body :global(p:first-child) {
    margin-top: 0.3em;
  }
  .body :global(p:last-child) {
    margin-bottom: 0;
  }
  .body :global(a) {
    color: var(--blue);
  }
  .body :global(img) {
    max-width: 100%;
    border-radius: 8px;
  }
  .body :global(pre) {
    background: var(--panel);
    padding: 8px;
    border-radius: 8px;
    overflow: auto;
  }
  .body :global(ul),
  .body :global(ol) {
    margin: 0.3em 0;
    padding-left: 1.2em;
  }
  .gh {
    margin-top: 8px;
    background: none;
    border: none;
    padding: 0;
    color: var(--blue);
    font: inherit;
    font-size: 0.85rem;
    cursor: pointer;
  }
  .gh:hover {
    text-decoration: underline;
  }
  .muted {
    margin: 0;
  }
</style>
