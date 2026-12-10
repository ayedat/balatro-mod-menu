<script lang="ts">
  // Always-visible lovely status in the top bar. One click installs or updates.
  import { app } from "./state.svelte";

  let { onmanage }: { onmanage: () => void } = $props();
  const v = $derived(app.status?.lovely?.version);
</script>

{#if app.lovely === "missing"}
  <button class="btn red" disabled={app.lovelyBusy} onclick={() => app.installLovely()} title="mods need lovely to load">
    {app.lovelyBusy ? "installing lovely..." : "⚡ install lovely"}
  </button>
{:else if app.lovely === "update"}
  <button class="btn gold" disabled={app.lovelyBusy} onclick={() => app.installLovely()} title="{v} → {app.lovelyLatest}">
    {app.lovelyBusy ? "updating..." : `⚡ update lovely`}
  </button>
{:else if app.lovely === "ok"}
  <button class="btn ghost sm ok" onclick={onmanage} title="lovely is installed. click to manage it">
    lovely ✓{v ? ` ${v}` : ""}
  </button>
{/if}

<style>
  .ok {
    color: var(--green);
  }
</style>
