<script lang="ts">
  import { api, errText } from "./api";
  import { app } from "./state.svelte";

  let open = $state(false);

  async function play(vanilla: boolean) {
    open = false;
    try {
      await api.launchGame(vanilla);
      if (vanilla) app.toast("starting balatro without mods. your mods are still installed for next time.");
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }
</script>

<svelte:window onclick={() => (open = false)} />

<div class="split">
  <button class="btn blue main" onclick={() => play(false)}>play balatro</button>
  <button class="btn blue more" aria-label="more ways to play" onclick={(e) => { e.stopPropagation(); open = !open; }}>▾</button>
  {#if open}
    <div class="menu">
      <button onclick={() => play(false)}>play with mods</button>
      <button onclick={() => play(true)}>play vanilla (no mods this time)</button>
    </div>
  {/if}
</div>

<style>
  .split { position: relative; display: flex; }
  .main { border-top-right-radius: 0; border-bottom-right-radius: 0; }
  .more { border-top-left-radius: 0; border-bottom-left-radius: 0; padding-left: 0.5rem; padding-right: 0.5rem; border-left: 1px solid rgb(0 0 0 / 0.2); }
  .menu { position: absolute; right: 0; top: calc(100% + 6px); background: var(--bg-2); border: 1px solid var(--line-hi); border-radius: 12px; padding: 6px; z-index: 30; min-width: 250px; box-shadow: 0 10px 30px rgb(0 0 0 / 0.5); }
  .menu button { display: block; width: 100%; text-align: left; background: none; border: none; color: var(--text); padding: 8px 10px; border-radius: 8px; font: inherit; cursor: pointer; }
  .menu button:hover { background: var(--panel); }
</style>
