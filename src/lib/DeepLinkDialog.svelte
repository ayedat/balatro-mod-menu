<script lang="ts">
  // Handles balatro-mod-menu:// links. Never installs without asking first.
  //   balatro-mod-menu://install/<mod id>
  //   balatro-mod-menu://link/<url-encoded github or zip link>
  //   balatro-mod-menu://pack/<share code>
  import { api, errText } from "./api";
  import { app } from "./state.svelte";
  import type { Modpack } from "./types";

  let { url, onclose }: { url: string; onclose: () => void } = $props();

  type Ask = { kind: "mod"; id: string; title: string } | { kind: "link"; link: string } | { kind: "pack"; pack: Modpack } | { kind: "bad"; why: string };
  let ask = $state<Ask | null>(null);
  let busy = $state(false);

  $effect(() => {
    parse(url).then((a) => (ask = a));
  });

  async function parse(raw: string): Promise<Ask> {
    const rest = raw.replace(/^balatro-mod-menu:\/\/?/i, "");
    const [action, ...more] = rest.split("/");
    const arg = decodeURIComponent(more.join("/")).replace(/\/+$/, "");
    if (action === "install" && arg) {
      if (!app.index) await app.loadIndex();
      const m = app.byId.get(arg);
      return m ? { kind: "mod", id: m.id, title: m.title } : { kind: "bad", why: `couldn't find "${arg}" in the mod list` };
    }
    if (action === "link" && /^https:\/\//.test(arg)) return { kind: "link", link: arg };
    if (action === "pack" && arg) {
      try {
        return { kind: "pack", pack: await api.packParse(arg) };
      } catch (e) {
        return { kind: "bad", why: errText(e) };
      }
    }
    return { kind: "bad", why: "that link isn't something this app understands" };
  }

  async function go() {
    if (!ask) return;
    busy = true;
    try {
      if (ask.kind === "mod") await app.install(ask.id);
      else if (ask.kind === "link") await app.installFromUrl(ask.link);
      else if (ask.kind === "pack") app.packReport(ask.pack.name, await api.packInstall($state.snapshot(ask.pack), false));
      await app.refreshInstalled();
      onclose();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      busy = false;
    }
  }
</script>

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
      {#if ask.kind === "link"}<p class="mono">{ask.link}</p><p class="muted small">this isn't from the mod list, so only install it if you trust where the link came from.</p>{/if}
      {#if ask.kind === "pack"}<p>the modpack <b>{ask.pack.name}</b> with {ask.pack.mods.length} mods: {ask.pack.mods.slice(0, 6).map((m) => m.title).join(", ")}{ask.pack.mods.length > 6 ? "…" : ""}</p>{/if}
    {/if}
    <div class="row">
      <button class="btn ghost" onclick={onclose}>{ask?.kind === "bad" ? "ok" : "no thanks"}</button>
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
