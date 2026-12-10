<script lang="ts">
  import { onMount } from "svelte";
  import { api, errText } from "$lib/api";
  import BrowseView from "$lib/BrowseView.svelte";
  import InstalledView from "$lib/InstalledView.svelte";
  import ModDetail from "$lib/ModDetail.svelte";
  import SettingsView from "$lib/SettingsView.svelte";
  import Toasts from "$lib/Toasts.svelte";
  import { app } from "$lib/state.svelte";
  import type { ModEntry } from "$lib/types";

  type Tab = "browse" | "installed" | "settings";
  let tab = $state<Tab>("browse");
  let open = $state<ModEntry | null>(null);

  onMount(() => {
    app.init();
  });

  const needsSetup = $derived(app.status && (!app.status.game_found || !app.status.lovely?.installed));

  async function launch() {
    try {
      await api.launchGame();
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }
</script>

<header>
  <div class="brand">
    <span class="logo">🃏</span>
    <span>balatro mod menu</span>
  </div>
  <nav>
    <button class:on={tab === "browse"} onclick={() => (tab = "browse")}>browse</button>
    <button class:on={tab === "installed"} onclick={() => (tab = "installed")}>
      installed
      {#if app.updates.length}<span class="badge">{app.updates.length}</span>{/if}
    </button>
    <button class:on={tab === "settings"} onclick={() => (tab = "settings")}>
      settings
      {#if needsSetup}<span class="badge red">!</span>{/if}
    </button>
  </nav>
  <div class="right">
    <button class="btn ghost sm" title="refresh mod list" disabled={app.loadingIndex} onclick={() => app.loadIndex(true)}>
      {app.loadingIndex ? "refreshing..." : "↻"}
    </button>
    <button class="btn blue" onclick={launch}>play balatro</button>
  </div>
</header>

{#if needsSetup && tab !== "settings"}
  <button class="setup" onclick={() => (tab = "settings")}>
    {#if !app.status?.game_found}
      couldn't find balatro. click here to set the game folder.
    {:else}
      lovely isn't installed yet, so mods won't load. click here to set it up.
    {/if}
  </button>
{/if}

<main>
  {#if tab === "browse"}
    <BrowseView onopen={(m) => (open = m)} />
  {:else if tab === "installed"}
    <InstalledView onopen={(m) => (open = m)} />
  {:else}
    <SettingsView />
  {/if}
</main>

{#if open}
  <ModDetail mod={open} onclose={() => (open = null)} onopen={(m) => (open = m)} />
{/if}

<Toasts />

<style>
  header {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    gap: 20px;
    padding: 12px 20px;
    background: rgb(18 20 24 / 0.9);
    backdrop-filter: blur(8px);
    border-bottom: 1px solid var(--line);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 800;
    font-size: 1.05rem;
  }
  .logo {
    font-size: 1.4rem;
  }
  nav {
    display: flex;
    gap: 4px;
    flex: 1;
  }
  nav button {
    background: none;
    border: none;
    color: var(--muted);
    font: inherit;
    font-weight: 600;
    padding: 0.45rem 0.9rem;
    border-radius: 10px;
    cursor: pointer;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  nav button:hover {
    color: var(--text);
  }
  nav button.on {
    background: var(--panel);
    color: var(--text);
  }
  .badge {
    background: var(--gold);
    color: #2a1d00;
    font-size: 0.7rem;
    border-radius: 999px;
    padding: 0 6px;
    font-weight: 800;
  }
  .badge.red {
    background: var(--red);
    color: white;
  }
  .right {
    display: flex;
    gap: 8px;
  }
  .setup {
    display: block;
    width: calc(100% - 40px);
    margin: 14px 20px 0;
    text-align: left;
    background: #3a2416;
    border: 1px solid #6b3f1f;
    color: #ffd39a;
    border-radius: 12px;
    padding: 10px 14px;
    font: inherit;
    cursor: pointer;
  }
  main {
    padding: 16px 20px 40px;
  }
</style>
