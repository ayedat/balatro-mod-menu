<script lang="ts">
  import { api, errText } from "./api";
  import { isSafeHttpsUrl, renderMarkdown } from "./markdown";
  import ModButton from "./ModButton.svelte";
  import { app, compact, depAlternatives, norm, timeAgo } from "./state.svelte";
  import Thumb from "./Thumb.svelte";
  import type { ModEntry } from "./types";

  let { mod, onclose, onopen }: { mod: ModEntry; onclose: () => void; onopen: (m: ModEntry) => void } = $props();

  let html = $state<string | null>(null);
  let descError = $state<string | null>(null);

  $effect(() => {
    const id = mod.id;
    const summary = mod.summary;
    let cancelled = false;
    html = null;
    descError = null;
    api
      .getDescription(id)
      .then((md) => {
        if (!cancelled) html = renderMarkdown(md || summary);
      })
      .catch((e) => {
        if (!cancelled) descError = errText(e);
      });
    return () => {
      cancelled = true;
    };
  });

  // deps from the index plus the mod's own manifest, minus the ones the app handles itself
  const deps = $derived.by(() => {
    const out: { id: string; mod?: ModEntry }[] = mod.requires.map((id) => ({ id, mod: app.byId.get(id) }));
    for (const d of mod.deps ?? []) {
      const alts = depAlternatives(d).filter((a) => !["lovely", "balatro", "love", "love2d"].includes(norm(a)));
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

  function openExternal(url: string) {
    if (!isSafeHttpsUrl(url)) {
      app.toast("only https:// links can be opened", "err");
      return;
    }
    api.openUrl(url).catch((e) => app.toast(errText(e), "err"));
  }

  // links inside descriptions open in the real browser, not inside the app
  function onLinkClick(e: MouseEvent) {
    if (e.type === "auxclick" && e.button !== 1) return;
    const a = e.target instanceof Element ? e.target.closest("a") : null;
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href");
    if (href) openExternal(href);
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop" onclick={onclose} role="presentation">
  <div class="sheet" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key !== "Escape" && e.stopPropagation()} role="dialog" aria-modal="true" aria-label={mod.title} tabindex="-1">
    <button class="close" onclick={onclose} aria-label="close">✕</button>
    <div class="top">
      <div class="art"><Thumb src={mod.thumbnail_url} title={mod.title} big /></div>
      <div class="info">
        <h2>
          {mod.title}
          <button class="fav" class:on={app.favorites.has(mod.id)} onclick={() => app.toggleFavorite(mod.id)} title="favorite">{app.favorites.has(mod.id) ? "★" : "☆"}</button>
        </h2>
        <p class="by">by {mod.author}</p>
        <div class="pills">
          {#each mod.categories as c}<span class="pill">{c}</span>{/each}
          {#if mod.source === "thunderstore"}<span class="pill ts">thunderstore</span>{:else if mod.source === "github"}<span class="pill gh">found on github</span>{/if}
        </div>
        <dl>
          <dt>version</dt><dd>{mod.version}</dd>
          {#if mod.updated_at}<dt>updated</dt><dd>{timeAgo(mod.updated_at)}</dd>{/if}
          {#if mod.downloads}<dt>downloads</dt><dd>{compact(mod.downloads)}</dd>{/if}
        </dl>
        <ModButton {mod} wide />
        {#if mod.repo}
          <button class="btn ghost wide-link" onclick={() => openExternal(mod.repo!)}>open project page ↗</button>
        {/if}
      </div>
    </div>

    {#if deps.length}
      <div class="deps">
        <strong>needs:</strong>
        {#each deps as d}
          {#if d.mod}
            <button class="pill link" onclick={() => onopen(d.mod!)}>
              {d.mod.title}{app.installedById.has(d.id) ? " ✓" : ""}
            </button>
          {:else}
            <span class="pill warn" title="not in the mod list, you'll need to install it yourself">{d.id.replace(/^\w+:/, "")} ?</span>
          {/if}
        {/each}
        <span class="hint">installed automatically if missing</span>
      </div>
    {/if}

    {#if clashes.length}
      <div class="clash">⚠ doesn't work with {clashes.join(", ")}, which you have turned on.</div>
    {/if}

    <div class="desc" onclick={onLinkClick} onauxclick={onLinkClick} role="presentation">
      {#if html !== null}
        {@html html}
      {:else if descError}
        <p>{mod.summary}</p>
        <p class="muted">couldn't load the full description ({descError})</p>
      {:else}
        <p class="muted">loading description...</p>
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgb(0 0 0 / 0.6);
    backdrop-filter: blur(3px);
    display: grid;
    place-items: center;
    z-index: 20;
    padding: 24px;
  }
  .sheet {
    position: relative;
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-radius: 18px;
    width: min(900px, 100%);
    max-height: 100%;
    overflow: auto;
    padding: 22px;
  }
  .close {
    position: absolute;
    top: 12px;
    right: 12px;
    background: none;
    border: none;
    color: var(--muted);
    font-size: 1.2rem;
    cursor: pointer;
  }
  .top {
    display: grid;
    grid-template-columns: 1.3fr 1fr;
    gap: 20px;
  }
  .info {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h2 {
    margin: 0;
    font-size: 1.5rem;
  }
  .fav {
    background: none;
    border: none;
    font-size: 1.2rem;
    color: var(--muted);
    cursor: pointer;
    vertical-align: middle;
  }
  .fav.on {
    color: var(--gold);
  }
  .clash {
    margin-top: 12px;
    background: #3a2416;
    border: 1px solid #6b3f1f;
    color: #ffd39a;
    border-radius: 10px;
    padding: 8px 12px;
    font-size: 0.88rem;
  }
  .by {
    margin: 0;
    color: var(--muted);
  }
  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 12px;
    margin: 4px 0;
    font-size: 0.85rem;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .wide-link {
    width: 100%;
  }
  .deps {
    margin-top: 16px;
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
    font-size: 0.85rem;
  }
  .hint {
    color: var(--muted);
    font-size: 0.75rem;
  }
  .desc {
    margin-top: 16px;
    border-top: 1px solid var(--line);
    padding-top: 8px;
    line-height: 1.55;
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  .desc :global(img) {
    max-width: 100%;
    border-radius: 8px;
  }
  .desc :global(a) {
    color: var(--blue);
  }
  .desc :global(pre) {
    background: var(--panel);
    padding: 10px;
    border-radius: 8px;
    overflow: auto;
  }
  @media (max-width: 700px) {
    .top {
      grid-template-columns: 1fr;
    }
  }
</style>
