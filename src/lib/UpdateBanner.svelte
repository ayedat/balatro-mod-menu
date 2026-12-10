<script lang="ts">
  import { updater } from "./updater.svelte";
</script>

{#if updater.update}
  <div class="upd">
    <span>✨ Balatro Mod Menu {updater.update.version} is out</span>
    {#if updater.installing}
      <span class="muted">{updater.progress ? `downloading ${Math.round(updater.progress * 100)}%` : "downloading..."} the app restarts when it's done</span>
    {:else}
      <button class="btn gold sm" onclick={() => updater.install()}>update + restart</button>
      <button class="later" onclick={() => (updater.update = null)}>later</button>
    {/if}
  </div>
{/if}

<style>
  .upd { display: flex; align-items: center; gap: 12px; margin: 14px 20px 0; padding: 8px 14px; border-radius: 12px; background: #2c2611; border: 1px solid #6b5a1f; }
  .upd span:first-child { flex: 1; }
  .later { background: none; border: none; color: var(--muted); cursor: pointer; font: inherit; }
</style>
