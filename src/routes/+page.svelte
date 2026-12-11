<script lang="ts">
  import { onMount, type Component } from "svelte";
  import { api, inTauriApp } from "$lib/api";
  import PlayButton from "$lib/PlayButton.svelte";
  import ProfileMenu from "$lib/ProfileMenu.svelte";
  import { updater } from "$lib/updater.svelte";
  import BrowseView from "$lib/BrowseView.svelte";
  import LovelyButton from "$lib/LovelyButton.svelte";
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

  // Lazy-loaded secondary views, dialogs, and conditional banners (kept out of startup bundle).
  let InstalledViewComp = $state.raw<Component<{ onopen: (m: ModEntry) => void }> | null>(null);
  let ModpacksViewComp = $state.raw<Component | null>(null);
  let SettingsViewComp = $state.raw<Component | null>(null);
  let ModDetailComp = $state.raw<Component<{ mod: ModEntry; onclose: () => void; onopen: (m: ModEntry) => void }> | null>(null);
  let DeepLinkDialogComp = $state.raw<Component<{ url: string; queued?: number; onclose: () => void }> | null>(null);
  let CrashBannerComp = $state.raw<Component | null>(null);
  let UpdateBannerComp = $state.raw<Component | null>(null);
  let LovelyCardComp = $state.raw<Component<{ full?: boolean }> | null>(null);

  const pendingLoads = new Set<string>();
  function lazyLoad<T>(key: string, has: () => boolean, loader: () => Promise<T>, assign: (v: T) => void) {
    if (has() || pendingLoads.has(key)) return;
    pendingLoads.add(key);
    loader()
      .then(assign)
      .catch(() => {})
      .finally(() => pendingLoads.delete(key));
  }

  const loadInstalledView = () =>
    lazyLoad("installed", () => !!InstalledViewComp, () => import("$lib/InstalledView.svelte").then((m) => m.default), (c) => (InstalledViewComp = c));
  const loadModpacksView = () =>
    lazyLoad("modpacks", () => !!ModpacksViewComp, () => import("$lib/ModpacksView.svelte").then((m) => m.default), (c) => (ModpacksViewComp = c));
  const loadSettingsView = () =>
    lazyLoad("settings", () => !!SettingsViewComp, () => import("$lib/SettingsView.svelte").then((m) => m.default), (c) => (SettingsViewComp = c));
  const loadModDetail = () =>
    lazyLoad(
      "modDetail",
      () => !!ModDetailComp,
      () =>
        Promise.all([
          import("$lib/ModDetail.svelte"),
          import("$lib/markdown").then((m) => m.preloadMarkdown()),
        ]).then(([m]) => m.default),
      (c) => (ModDetailComp = c),
    );
  const loadDeepLinkDialog = () =>
    lazyLoad("deepLink", () => !!DeepLinkDialogComp, () => import("$lib/DeepLinkDialog.svelte").then((m) => m.default), (c) => (DeepLinkDialogComp = c));
  const loadCrashBanner = () =>
    lazyLoad("crash", () => !!CrashBannerComp, () => import("$lib/CrashBanner.svelte").then((m) => m.default), (c) => (CrashBannerComp = c));
  const loadUpdateBanner = () =>
    lazyLoad("update", () => !!UpdateBannerComp, () => import("$lib/UpdateBanner.svelte").then((m) => m.default), (c) => (UpdateBannerComp = c));
  const loadLovelyCard = () =>
    lazyLoad("lovelyCard", () => !!LovelyCardComp, () => import("$lib/LovelyCard.svelte").then((m) => m.default), (c) => (LovelyCardComp = c));

  function openMod(m: ModEntry) {
    loadModDetail();
    open = m;
  }

  function selectTab(next: Tab) {
    if (next === "installed") loadInstalledView();
    else if (next === "modpacks") loadModpacksView();
    else if (next === "settings") loadSettingsView();
    tab = next;
  }

  onMount(() => {
    void app.init();
    updater.scheduleCheck();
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
  const shownMod = $derived(open ? (app.byId.get(open.id) ?? open) : null);

  $effect(() => {
    if (tab === "installed") loadInstalledView();
    else if (tab === "modpacks") loadModpacksView();
    else if (tab === "settings") loadSettingsView();
  });
  $effect(() => {
    if (open) loadModDetail();
  });
  $effect(() => {
    if (deepLink) loadDeepLinkDialog();
  });
  $effect(() => {
    if (app.crash) loadCrashBanner();
  });
  $effect(() => {
    if (updater.update) loadUpdateBanner();
  });
  $effect(() => {
    if (showLovelyCard && tab === "browse") loadLovelyCard();
  });
</script>

<header>
  <div class="brand">
    <img class="logo" src="/icon.svg" alt="" width="28" height="28" />
    <span>balatro mod menu</span>
  </div>
  <nav>
    <button class:on={tab === "browse"} onclick={() => selectTab("browse")}>browse</button>
    <button
      class:on={tab === "installed"}
      onpointerenter={loadInstalledView}
      onfocus={loadInstalledView}
      onclick={() => selectTab("installed")}
    >
      installed
      {#if app.updates.length}<span class="badge">{app.updates.length}</span>{/if}
    </button>
    <button
      class:on={tab === "modpacks"}
      onpointerenter={loadModpacksView}
      onfocus={loadModpacksView}
      onclick={() => selectTab("modpacks")}
    >modpacks</button>
    <button
      class:on={tab === "settings"}
      onpointerenter={loadSettingsView}
      onfocus={loadSettingsView}
      onclick={() => selectTab("settings")}
    >
      settings
      {#if needsSetup}<span class="badge red">!</span>{/if}
    </button>
  </nav>
  <div class="right">
    <LovelyButton onmanage={() => selectTab("settings")} />
    <ProfileMenu />
    <button class="btn ghost sm" title="refresh mod list" disabled={app.loadingIndex} onclick={() => app.loadIndex(true)}>
      {app.loadingIndex ? "refreshing..." : "↻"}
    </button>
    <PlayButton />
  </div>
</header>

{#if updater.update && UpdateBannerComp}
  <UpdateBannerComp />
{/if}
{#if app.crash && CrashBannerComp}
  <CrashBannerComp />
{/if}

{#if app.lovely === "nogame" && app.status && tab !== "settings"}
  <button class="setup" onclick={() => selectTab("settings")}>couldn't find balatro. click here to set the game folder.</button>
{/if}

{#if showLovelyCard && tab === "browse" && LovelyCardComp}
  <div class="lovely-card">
    <LovelyCardComp />
    {#if app.status?.lovely?.launch_option}
      <button class="done" onclick={() => app.dismissLaunchOption()}>done, hide this</button>
    {/if}
  </div>
{/if}

<main>
  {#if tab === "browse"}
    <BrowseView onopen={openMod} />
  {:else if tab === "installed"}
    {#if InstalledViewComp}<InstalledViewComp onopen={openMod} />{/if}
  {:else if tab === "modpacks"}
    {#if ModpacksViewComp}<ModpacksViewComp />{/if}
  {:else}
    {#if SettingsViewComp}<SettingsViewComp />{/if}
  {/if}
</main>

{#if shownMod && ModDetailComp}
  <ModDetailComp mod={shownMod} onclose={() => (open = null)} onopen={openMod} />
{/if}

{#if deepLink && DeepLinkDialogComp}
  <DeepLinkDialogComp url={deepLink} queued={deepLinkQueue.length - 1} onclose={() => (deepLinkQueue = deepLinkQueue.slice(1))} />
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
