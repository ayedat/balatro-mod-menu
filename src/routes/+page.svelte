<script lang="ts">
  import { onMount } from "svelte";
  import { api, inTauriApp } from "$lib/api";
  import CrashBanner from "$lib/CrashBanner.svelte";
  import DeepLinkDialog from "$lib/DeepLinkDialog.svelte";
  import ModpacksView from "$lib/ModpacksView.svelte";
  import PlayButton from "$lib/PlayButton.svelte";
  import ProfileMenu from "$lib/ProfileMenu.svelte";
  import UpdateBanner from "$lib/UpdateBanner.svelte";
  import { updater } from "$lib/updater.svelte";
  import BrowseView from "$lib/BrowseView.svelte";
  import InstalledView from "$lib/InstalledView.svelte";
  import LovelyButton from "$lib/LovelyButton.svelte";
  import LovelyCard from "$lib/LovelyCard.svelte";
  import ModDetail from "$lib/ModDetail.svelte";
  import SettingsView from "$lib/SettingsView.svelte";
  import Toasts from "$lib/Toasts.svelte";
  import { app } from "$lib/state.svelte";
  import type { ModEntry } from "$lib/types";

  type Tab = "browse" | "installed" | "modpacks" | "settings";
  let tab = $state<Tab>("browse");
  let open = $state<ModEntry | null>(null);

  let deepLinkQueue = $state<string[]>([]);
  const deepLink = $derived(deepLinkQueue[0] ?? null);

  function enqueueDeepLinks(urls: string[] | null | undefined, dedupe = false) {
    if (!urls?.length) return;
    const next = [...deepLinkQueue];
    for (const raw of urls) {
      const trimmed = raw.trim();
      if (!trimmed) continue;
      if (dedupe && next.includes(trimmed)) continue;
      next.push(trimmed);
    }
    deepLinkQueue = next;
  }

  onMount(() => {
    void app.init();
    void updater.check();
    if (!inTauriApp) return;

    let disposed = false;
    let unlisten: (() => void) | null = null;

    // Register live listener first, then drain startup/buffered links so none are missed.
    import("@tauri-apps/plugin-deep-link")
      .then(async ({ getCurrent, onOpenUrl }) => {
        const stop = await onOpenUrl((urls) => {
          if (!disposed) enqueueDeepLinks(urls);
        });
        if (disposed) {
          stop();
          return;
        }
        unlisten = stop;

        let pending: string[] | null = null;
        try {
          pending = await api.takePendingDeepLinks();
        } catch {
          pending = await getCurrent().catch(() => null);
        }
        if (!disposed) enqueueDeepLinks(pending, true);
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  const needsSetup = $derived(app.lovely === "nogame" || app.lovely === "missing");
  // keep the card on the home screen until lovely is in, and on linux until
  // they've dealt with the launch option
  const showLovelyCard = $derived(
    app.lovely === "missing" || (!!app.status?.lovely?.launch_option && !app.launchDone),
  );
  const openMod = $derived(open ? (app.byId.get(open.id) ?? open) : null);

</script>

<header>
  <div class="brand">
    <img class="logo" src="/icon.svg" alt="" width="28" height="28" />
    <span>balatro mod menu</span>
  </div>
  <nav>
    <button class:on={tab === "browse"} onclick={() => (tab = "browse")}>browse</button>
    <button class:on={tab === "installed"} onclick={() => (tab = "installed")}>
      installed
      {#if app.updates.length}<span class="badge">{app.updates.length}</span>{/if}
    </button>
    <button class:on={tab === "modpacks"} onclick={() => (tab = "modpacks")}>modpacks</button>
    <button class:on={tab === "settings"} onclick={() => (tab = "settings")}>
      settings
      {#if needsSetup}<span class="badge red">!</span>{/if}
    </button>
  </nav>
  <div class="right">
    <LovelyButton onmanage={() => (tab = "settings")} />
    <ProfileMenu />
    <button class="btn ghost sm" title="refresh mod list" disabled={app.loadingIndex} onclick={() => app.loadIndex(true)}>
      {app.loadingIndex ? "refreshing..." : "↻"}
    </button>
    <PlayButton />
  </div>
</header>

<UpdateBanner />
<CrashBanner />

{#if app.lovely === "nogame" && app.status && tab !== "settings"}
  <button class="setup" onclick={() => (tab = "settings")}>couldn't find balatro. click here to set the game folder.</button>
{/if}

{#if showLovelyCard && tab === "browse"}
  <div class="lovely-card">
    <LovelyCard />
    {#if app.status?.lovely?.launch_option}
      <button class="done" onclick={() => app.dismissLaunchOption()}>done, hide this</button>
    {/if}
  </div>
{/if}

<main>
  {#if tab === "browse"}
    <BrowseView onopen={(m) => (open = m)} />
  {:else if tab === "installed"}
    <InstalledView onopen={(m) => (open = m)} />
  {:else if tab === "modpacks"}
    <ModpacksView />
  {:else}
    <SettingsView />
  {/if}
</main>

{#if openMod}
  <ModDetail mod={openMod} onclose={() => (open = null)} onopen={(m) => (open = m)} />
{/if}

{#if deepLink}
  <DeepLinkDialog url={deepLink} queued={deepLinkQueue.length - 1} onclose={() => (deepLinkQueue = deepLinkQueue.slice(1))} />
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
    width: 28px;
    height: 28px;
    display: block;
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
  .lovely-card {
    margin: 14px 20px 0;
    position: relative;
  }
  .done {
    position: absolute;
    top: 10px;
    right: 12px;
    background: none;
    border: none;
    color: var(--muted);
    cursor: pointer;
    font: inherit;
    font-size: 0.8rem;
  }
  main {
    padding: 16px 20px 40px;
  }
</style>
