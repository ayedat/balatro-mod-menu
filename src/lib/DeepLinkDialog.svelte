<script lang="ts">
  // Handles balatro-mod-menu:// links. Never installs without explicit user confirmation.
  //   balatro-mod-menu://install?url=<https github or zip link>
  //   balatro-mod-menu://install/<mod id> | balatro-mod-menu://install?id=<mod id>
  //   balatro-mod-menu://link/<url>       | balatro-mod-menu://link?url=<url>
  //   balatro-mod-menu://pack/<code>      | balatro-mod-menu://pack?code=<code>
  import { api, errText } from "./api";
  import { parseDeepLink } from "./deeplink";
  import { app } from "./state.svelte";
  import type { Modpack } from "./types";

  let { url, queued = 0, onclose }: { url: string; queued?: number; onclose: () => void } = $props();

  type Ask =
    | { kind: "mod"; id: string; title: string }
    | { kind: "link"; link: string; host: string }
    | { kind: "pack"; pack: Modpack }
    | { kind: "bad"; why: string };
  let ask = $state<Ask | null>(null);
  let busy = $state(false);

  $effect(() => {
    const raw = url;
    let cancelled = false;
    ask = null;
    resolveLink(raw)
      .then((a) => {
        if (!cancelled) ask = a;
      })
      .catch((e) => {
        if (!cancelled) ask = { kind: "bad", why: errText(e) };
      });
    return () => {
      cancelled = true;
    };
  });

  async function resolveLink(raw: string): Promise<Ask> {
    const parsed = parseDeepLink(raw);
    if (parsed.kind === "bad") return parsed;
    if (parsed.kind === "link") return parsed;
    if (parsed.kind === "mod") {
      if (!app.index) await app.loadIndex();
      if (!app.index) {
        return {
          kind: "bad",
          why: app.indexError ? `couldn't load the mod list: ${app.indexError}` : "mod list isn't loaded yet",
        };
      }
      const m = app.byId.get(parsed.id);
      return m ? { kind: "mod", id: m.id, title: m.title } : { kind: "bad", why: `couldn't find "${parsed.id}" in the mod list` };
    }
    try {
      return { kind: "pack", pack: await api.packParse(parsed.code) };
    } catch (e) {
      return { kind: "bad", why: errText(e) };
    }
  }

  async function go() {
    if (!ask || ask.kind === "bad" || busy) return;
    busy = true;
    try {
      let ok = true;
      if (ask.kind === "mod") {
        ok = await app.install(ask.id);
      } else if (ask.kind === "link") {
        ok = await app.installFromUrl(ask.link);
      } else if (ask.kind === "pack") {
        try {
          app.packReport(ask.pack.name, await api.packInstall($state.snapshot(ask.pack), false));
        } finally {
          await app.refreshInstalled();
        }
      }
      if (ok) onclose();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onclose()} />

<div class="backdrop" role="presentation">
  <div class="sheet" role="dialog" aria-modal="true" aria-label="install from link">
    {#if !ask}
      <p class="muted">reading the link...</p>
    {:else if ask.kind === "bad"}
      <h2>can't open that link</h2>
      <p class="muted">{ask.why}</p>
    {:else}
      <h2>a website wants to install:</h2>
      {#if ask.kind === "mod"}<p><b>{ask.title}</b> (plus anything it needs)</p>{/if}
      {#if ask.kind === "link"}
        <p class="mono">{ask.link}</p>
        <p class="muted small">from <b>{ask.host}</b> — this isn't from the mod list, so only install it if you trust where the link came from.</p>
      {/if}
      {#if ask.kind === "pack"}<p>the modpack <b>{ask.pack.name}</b> with {ask.pack.mods.length} mods: {ask.pack.mods.slice(0, 6).map((m) => m.title).join(", ")}{ask.pack.mods.length > 6 ? "…" : ""}</p>{/if}
    {/if}
    {#if queued > 0}
      <p class="muted small">{queued} more link{queued === 1 ? "" : "s"} waiting after this one.</p>
    {/if}
    <div class="row">
      <button class="btn ghost" disabled={busy} onclick={onclose}>{ask?.kind === "bad" ? "ok" : "no thanks"}</button>
      {#if ask && ask.kind !== "bad"}
        <button class="btn red" disabled={busy || !app.status?.paths.mods_dir} onclick={go}>{busy ? "installing..." : "install"}</button>
      {/if}
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.6); display: grid; place-items: center; z-index: 60; padding: 24px; }
  .sheet { background: var(--bg-2); border: 1px solid var(--line-hi); border-radius: 16px; width: min(480px, 100%); padding: 20px; display: flex; flex-direction: column; gap: 10px; }
  h2 { margin: 0; font-size: 1.15rem; }
  p { margin: 0; }
  .small { font-size: 0.82rem; }
  .mono { font-family: monospace; overflow-wrap: anywhere; }
  .row { display: flex; justify-content: flex-end; gap: 8px; margin-top: 6px; }
</style>
