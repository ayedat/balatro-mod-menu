<script lang="ts">
  import { api, errText } from "./api";
  import LuaField from "./LuaField.svelte";
  import { app } from "./state.svelte";
  import type { Lua, ModConfig } from "./types";

  let { folder, title, onclose }: { folder: string; title: string; onclose: () => void } = $props();
  let cfg = $state<ModConfig | null>(null);
  let err = $state<string | null>(null);
  let saving = $state(false);

  $effect(() => {
    const current = folder;
    let cancelled = false;
    cfg = null;
    err = null;
    api
      .modConfigGet(current)
      .then((c) => {
        if (!cancelled) cfg = c;
      })
      .catch((e) => {
        if (!cancelled) err = errText(e);
      });
    return () => {
      cancelled = true;
    };
  });

  function findInvalidNumber(node: Lua, label = ""): string | null {
    if (node.type === "number") {
      return typeof node.value === "number" && Number.isFinite(node.value) ? null : label || "a number field";
    }
    if (node.type === "table") {
      for (let i = 0; i < node.value.length; i++) {
        const entry = node.value[i];
        const key = entry.key == null ? `#${i + 1}` : String(entry.key).replace(/_/g, " ");
        const bad = findInvalidNumber(entry.value, key);
        if (bad) return bad;
      }
    }
    return null;
  }

  async function save() {
    if (!cfg?.config || saving) return;
    const snap = $state.snapshot(cfg.config);
    const bad = findInvalidNumber(snap);
    if (bad) {
      app.toast(`enter a valid number for ${bad}`, "err");
      return;
    }
    saving = true;
    try {
      await api.modConfigSet(cfg.mod_id, snap);
      app.toast(`saved ${title} settings. they apply next time you start the game.`);
      onclose();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      saving = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !saving && onclose()} />

<div class="backdrop" onclick={() => !saving && onclose()} role="presentation">
  <div class="sheet" onclick={(e) => e.stopPropagation()} onkeydown={(e) => e.key !== "Escape" && e.stopPropagation()} role="dialog" aria-modal="true" aria-label="{title} settings" tabindex="-1">
    <h2>{title} settings</h2>
    {#if err}
      <p class="muted">{err}</p>
    {:else if !cfg}
      <p class="muted">loading...</p>
    {:else if !cfg.config}
      <p class="muted">{cfg.error ?? "nothing to change here."}</p>
    {:else}
      {#if cfg.is_default}<p class="muted small">these are the mod's defaults. you haven't changed anything in game yet.</p>{/if}
      <p class="muted small">close Balatro before saving, or the game may overwrite your changes.</p>
      <div class="fields"><LuaField bind:value={cfg.config} label="" /></div>
    {/if}
    <div class="row">
      <button class="btn ghost" disabled={saving} onclick={onclose}>close</button>
      {#if cfg?.config}<button class="btn red" disabled={saving} onclick={save}>{saving ? "saving..." : "save"}</button>{/if}
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.6); display: grid; place-items: center; z-index: 40; padding: 24px; }
  .sheet { background: var(--bg-2); border: 1px solid var(--line-hi); border-radius: 16px; width: min(560px, 100%); max-height: 100%; overflow: auto; padding: 20px; display: flex; flex-direction: column; gap: 10px; }
  h2 { margin: 0; font-size: 1.2rem; }
  .small { font-size: 0.82rem; margin: 0; }
  .fields :global(fieldset) { border: none; padding: 0; }
  .row { display: flex; justify-content: flex-end; gap: 8px; }
</style>
