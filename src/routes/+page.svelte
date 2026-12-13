<script lang="ts">
  import { onMount, tick, type Component } from "svelte";
  import { api, inTauriApp } from "$lib/api";
  import Icon, { type IconName } from "$lib/Icon.svelte";
  import PlayButton from "$lib/PlayButton.svelte";
  import ProfileMenu from "$lib/ProfileMenu.svelte";
  import { updater } from "$lib/updater.svelte";
  import BrowseView from "$lib/BrowseView.svelte";
  import LovelyButton from "$lib/LovelyButton.svelte";
  import Toasts from "$lib/Toasts.svelte";
  import { app, batchFraction } from "$lib/state.svelte";
  import type { ModEntry } from "$lib/types";
  import { t, type TKey } from "$lib/i18n/index.svelte";
  import { ui } from "$lib/ui.svelte";
  import { isModalOpen } from "$lib/modal";
  import { matchShortcut, modKey } from "$lib/shortcuts";
  import { OPEN_CREATOR_EVENT } from "$lib/share";

  type Tab = "browse" | "installed" | "modpacks" | "create" | "settings";
  const TABS: { id: Tab; label: TKey; icon: IconName }[] = [
    { id: "browse", label: "nav.browse", icon: "search" },
    { id: "installed", label: "nav.installed", icon: "package" },
    { id: "modpacks", label: "nav.modpacks", icon: "layers" },
    { id: "create", label: "nav.create", icon: "sparkles" },
    { id: "settings", label: "nav.settings", icon: "settings" },
  ];

  let tab = $state<Tab>("browse");
  let open = $state<ModEntry | null>(null);
  let mainEl = $state<HTMLElement | null>(null);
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

  let InstalledViewComp = $state.raw<Component<{ onopen: (m: ModEntry) => void; onperformance?: () => void }> | null>(null);
  let ModpacksViewComp = $state.raw<Component | null>(null);
  let CreatorViewComp = $state.raw<Component | null>(null);
  let SettingsViewComp = $state.raw<Component | null>(null);
  let ModDetailComp = $state.raw<Component<{ mod: ModEntry; onclose: () => void; onopen: (m: ModEntry) => void }> | null>(null);
  let DeepLinkDialogComp = $state.raw<Component<{ url: string; queued?: number; onclose: () => void }> | null>(null);
  let CrashBannerComp = $state.raw<Component | null>(null);
  let UpdateBannerComp = $state.raw<Component | null>(null);
  let LovelyCardComp = $state.raw<Component<{ full?: boolean }> | null>(null);
  let OnboardingComp = $state.raw<Component<{ tabs: typeof TABS; onclose: () => void }> | null>(null);
  let ShortcutsHelpComp = $state.raw<Component<{ tabs: string[]; onclose: () => void }> | null>(null);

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
  const loadCreatorView = () =>
    lazyLoad("create", () => !!CreatorViewComp, () => import("$lib/CreatorView.svelte").then((m) => m.default), (c) => (CreatorViewComp = c));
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

  const loadOnboarding = () =>
    lazyLoad("onboarding", () => !!OnboardingComp, () => import("$lib/Onboarding.svelte").then((m) => m.default), (c) => (OnboardingComp = c));
  const loadShortcutsHelp = () =>
    lazyLoad("shortcuts", () => !!ShortcutsHelpComp, () => import("$lib/ShortcutsHelp.svelte").then((m) => m.default), (c) => (ShortcutsHelpComp = c));

  function preloadTab(id: Tab) {
    if (id === "installed") loadInstalledView();
    else if (id === "modpacks") loadModpacksView();
    else if (id === "create") loadCreatorView();
    else if (id === "settings") loadSettingsView();
  }

  function selectTab(next: Tab) {
    preloadTab(next);
    tab = next;
  }

  /** Settings tab, scrolled to the performance section (it loads lazily). */
  function openPerformance() {
    selectTab("settings");
    let tries = 0;
    const find = () => {
      const el = document.getElementById("sec-perf");
      if (el) el.scrollIntoView({ behavior: "smooth", block: "start" });
      else if (++tries < 40) setTimeout(find, 50);
    };
    find();
  }

  // coming back to the app after playing: look for a fresh crash
  onMount(() => {
    let last = 0;
    const onFocus = () => {
      const now = Date.now();
      if (now - last < 3000) return;
      last = now;
      void app.checkCrash();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  });

  // a remix from a mod page opens in the Create tab
  onMount(() => {
    const go = () => {
      open = null;
      selectTab("create");
    };
    window.addEventListener(OPEN_CREATOR_EVENT, go);
    return () => window.removeEventListener(OPEN_CREATOR_EVENT, go);
  });

  function openMod(m: ModEntry) {
    loadModDetail();
    open = m;
  }

  onMount(() => {
    void app.init().then(maybeShowWelcome);
    updater.scheduleCheck();
    if (!inTauriApp) return;

    let disposed = false;
    let unlisten: (() => void) | null = null;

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

  const showLovelyCard = $derived(
    app.lovely === "missing" || (!!app.status?.lovely?.launch_option && !app.launchDone),
  );
  const lovelyCardVisible = $derived(showLovelyCard && tab === "browse");
  const shownMod = $derived(open ? (app.byId.get(open.id) ?? open) : null);
  const taskProgress = $derived(app.batch && app.batch.total > 0 ? batchFraction(app.batch) : null);

  $effect(() => {
    if (tab === "installed") loadInstalledView();
    else if (tab === "modpacks") loadModpacksView();
    else if (tab === "create") loadCreatorView();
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
  // the crash helper can ask for the health check, which lives in the Installed tab
  $effect(() => {
    if (ui.healthRequested && tab !== "installed") selectTab("installed");
  });
  $effect(() => {
    if (updater.update) loadUpdateBanner();
  });
  $effect(() => {
    if (showLovelyCard && tab === "browse") loadLovelyCard();
  });
  $effect(() => {
    if (ui.welcomeOpen) loadOnboarding();
  });
  $effect(() => {
    if (ui.shortcutsOpen) loadShortcutsHelp();
  });

  function badgeFor(id: Tab): { text: string; tone: "" | "red" } | null {
    if (id === "installed" && app.updates.length) return { text: String(app.updates.length), tone: "" };
    if (id === "settings" && app.lovely === "nogame") return { text: "!", tone: "red" };
    return null;
  }

  function onTabKeydown(e: KeyboardEvent) {
    const i = TABS.findIndex((t) => t.id === tab);
    let next = -1;
    if (e.key === "ArrowRight") next = (i + 1) % TABS.length;
    else if (e.key === "ArrowLeft") next = (i - 1 + TABS.length) % TABS.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = TABS.length - 1;
    if (next < 0) return;
    e.preventDefault();
    selectTab(TABS[next].id);
    tick().then(() => document.getElementById(`tab-${tab}`)?.focus());
  }

  /** First run: show the welcome guide, unless this install is clearly already set up. */
  function maybeShowWelcome() {
    if (ui.welcomeDone || !app.status) return;
    const setUp = app.status.game_found && !!app.status.lovely?.installed && app.installed.length > 0;
    if (setUp) ui.markWelcomeDone();
    else ui.openWelcome();
  }

  async function focusSearch() {
    if (tab !== "browse") selectTab("browse");
    open = null;
    await tick();
    const el = document.getElementById("browse-search") as HTMLInputElement | null;
    el?.focus();
    el?.select();
  }

  function onGlobalKeydown(e: KeyboardEvent) {
    const action = matchShortcut(e);
    if (!action) return;
    // Dialogs own the keyboard while open; only the help toggle gets through, and only
    // when the help itself is the open dialog.
    if (isModalOpen() && !(action.kind === "help" && ui.shortcutsOpen)) {
      // Still stop the webview from reloading on Ctrl+R / F5 while a dialog is up.
      if (action.kind === "refresh") e.preventDefault();
      return;
    }
    e.preventDefault();
    switch (action.kind) {
      case "search":
        void focusSearch();
        break;
      case "tab": {
        const target = TABS[action.index];
        if (target) {
          selectTab(target.id);
          tick().then(() => document.getElementById(`tab-${target.id}`)?.focus());
        }
        break;
      }
      case "settings":
        selectTab("settings");
        break;
      case "refresh":
        if (!app.loadingIndex) void app.loadIndex(true, { toast: true });
        break;
      case "play":
        document.querySelector<HTMLButtonElement>(".play-main:not(:disabled)")?.click();
        break;
      case "help":
        ui.toggleShortcuts();
        break;
    }
  }

  function skipToContent(e: MouseEvent) {
    e.preventDefault();
    mainEl?.focus();
    mainEl?.scrollIntoView({ block: "start" });
  }
</script>

<svelte:window onkeydown={onGlobalKeydown} />

<a class="skip" href="#main-content" onclick={skipToContent}>{t("nav.skip")}</a>

<header>
  <h1 class="brand">
    <img class="logo" src="/icon.svg" alt="" width="28" height="28" />
    <span>Balatro Mod Menu</span>
  </h1>

  <nav aria-label={t("nav.main")}>
    <div class="tabs" role="tablist" aria-label={t("nav.sections")} tabindex="-1" onkeydown={onTabKeydown}>
      {#each TABS as tb (tb.id)}
        {@const badge = badgeFor(tb.id)}
        <button
          type="button"
          role="tab"
          id="tab-{tb.id}"
          class="tab"
          class:on={tab === tb.id}
          aria-selected={tab === tb.id}
          aria-controls="panel-{tb.id}"
          tabindex={tab === tb.id ? 0 : -1}
          aria-keyshortcuts="Control+{TABS.indexOf(tb) + 1}"
          title="{t(tb.label)} ({modKey}+{TABS.indexOf(tb) + 1})"
          onpointerenter={() => preloadTab(tb.id)}
          onfocus={() => preloadTab(tb.id)}
          onclick={() => selectTab(tb.id)}
        >
          <Icon name={tb.icon} size={16} />
          <span class="tab-label">{t(tb.label)}</span>
          {#if badge}
            <span class="badge {badge.tone}" aria-label={tb.id === "installed" ? t("nav.updatesAvailable", { count: app.updates.length }) : t("nav.needsAttention")}>{badge.text}</span>
          {/if}
        </button>
      {/each}
    </div>
  </nav>

  <div class="right">
    <LovelyButton onmanage={() => selectTab("settings")} quiet={lovelyCardVisible} />
    <ProfileMenu />
    <button
      type="button"
      class="btn ghost sm icon-only refresh"
      class:spinning={app.loadingIndex}
      title={t("nav.refreshShortcut", { key: modKey })}
      aria-keyshortcuts="Control+R F5"
      aria-label={app.loadingIndex ? t("nav.refreshing") : t("nav.refresh")}
      aria-busy={app.loadingIndex}
      disabled={app.loadingIndex}
      onclick={() => app.loadIndex(true, { toast: tab !== "browse" })}
    >
      <Icon name="refresh" size={16} />
    </button>
    <button
      type="button"
      class="btn ghost sm icon-only"
      title="{t('help.header')} (?)"
      aria-label={t("help.header")}
      aria-keyshortcuts="Shift+?"
      onclick={() => ui.toggleShortcuts(true)}
    >
      <span class="help-q" aria-hidden="true">?</span>
    </button>
    <PlayButton />
  </div>

  {#if app.activeTask}
    <div class="taskline progress-track" aria-hidden="true">
      {#if taskProgress === null}
        <div class="progress-fill gold indeterminate"></div>
      {:else}
        <div class="progress-fill gold" style:width="{Math.round(taskProgress * 100)}%"></div>
      {/if}
    </div>
  {/if}
</header>

<div class="task-slot" role="status" aria-live="polite">
  {#if app.activeTask}
    <div class="task">
      <span class="spinner" aria-hidden="true"></span>
      <div class="task-body">
        <span class="task-text">{app.activeTask}</span>
        {#if taskProgress !== null}
          <div class="progress-track task-mini-track" aria-hidden="true">
            <div class="progress-fill gold" style:width="{Math.round(taskProgress * 100)}%"></div>
          </div>
        {/if}
      </div>
    </div>
  {/if}
</div>

<section class="notices" aria-label="Notices">
{#if updater.update && UpdateBannerComp}
  <UpdateBannerComp />
{/if}
{#if app.crash && CrashBannerComp}
  <CrashBannerComp />
{/if}

{#if app.lovely === "nogame" && app.status && tab !== "settings"}
  <button type="button" class="banner warn setup" onclick={() => selectTab("settings")}>
    <Icon name="alert-triangle" size={18} />
    <span class="setup-text">{t("nav.noGame")}</span>
    <Icon name="chevron-right" size={16} />
  </button>
{/if}

{#if lovelyCardVisible && LovelyCardComp}
  <div class="lovely-card">
    <LovelyCardComp />
    {#if app.status?.lovely?.launch_option}
      <button type="button" class="done" onclick={() => app.dismissLaunchOption()}>
        <Icon name="check" size={14} /> {t("nav.doneHide")}
      </button>
    {/if}
  </div>
{/if}
</section>

<main id="main-content" tabindex="-1" bind:this={mainEl}>
  <div role="tabpanel" id="panel-{tab}" aria-labelledby="tab-{tab}">
    <!-- keeps the heading outline h1 > h2 > h3 for screen readers; the tab already says it visually -->
    <h2 class="sr-only">{t(TABS.find((x) => x.id === tab)?.label ?? "nav.browse")}</h2>
    {#if tab === "browse"}
      <BrowseView onopen={openMod} />
    {:else if tab === "installed"}
      {#if InstalledViewComp}<InstalledViewComp onopen={openMod} onperformance={openPerformance} />{/if}
    {:else if tab === "modpacks"}
      {#if ModpacksViewComp}<ModpacksViewComp />{/if}
    {:else if tab === "create"}
      {#if CreatorViewComp}<CreatorViewComp />{/if}
    {:else if tab === "settings"}
      {#if SettingsViewComp}<SettingsViewComp />{/if}
    {/if}
  </div>
</main>

{#if shownMod && ModDetailComp}
  <ModDetailComp mod={shownMod} onclose={() => (open = null)} onopen={openMod} />
{/if}

{#if deepLink && DeepLinkDialogComp}
  <DeepLinkDialogComp
    url={deepLink}
    queued={deepLinkQueue.length - 1}
    onclose={() => (deepLinkQueue = deepLinkQueue.slice(1))}
  />
{/if}

{#if ui.welcomeOpen && OnboardingComp}
  <OnboardingComp tabs={TABS} onclose={() => ui.closeWelcome()} />
{/if}

{#if ui.shortcutsOpen && ShortcutsHelpComp}
  <ShortcutsHelpComp tabs={TABS.map((tb) => t(tb.label))} onclose={() => ui.toggleShortcuts(false)} />
{/if}

<Toasts />

<style>
  .skip {
    position: fixed;
    top: 8px;
    left: 8px;
    z-index: calc(var(--z-toast) + 10);
    padding: 0.5rem 0.9rem;
    border-radius: var(--radius-sm);
    background: var(--fill-blue);
    color: #fff;
    font-weight: 700;
    text-decoration: none;
    transform: translateY(-200%);
    transition: transform var(--dur-fast) var(--ease-out);
  }
  .skip:focus-visible {
    transform: translateY(0);
  }

  header {
    position: sticky;
    top: 0;
    z-index: var(--z-sticky);
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px 14px;
    padding: 12px 20px;
    background: linear-gradient(180deg, rgb(24 27 33 / 0.94), rgb(18 20 24 / 0.92));
    backdrop-filter: blur(10px);
    border-bottom: 1px solid var(--line);
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.22);
  }
  .brand {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 9px;
    flex: none;
    font-weight: 800;
    font-size: 1.05rem;
    letter-spacing: 0.01em;
    white-space: nowrap;
  }
  .logo {
    width: 28px;
    height: 28px;
    display: block;
    filter: drop-shadow(0 2px 4px rgb(0 0 0 / 0.45));
  }
  nav {
    flex: 1 1 auto;
    min-width: 0;
  }
  .tabs {
    display: flex;
    gap: 4px;
    min-width: 0;
  }
  .tab {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    background: none;
    border: 1px solid transparent;
    color: var(--muted);
    font: inherit;
    font-weight: 600;
    padding: 0.4rem 0.75rem;
    border-radius: var(--radius-md);
    cursor: pointer;
    white-space: nowrap;
    transition:
      color var(--dur-fast) var(--ease-out),
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }
  .tab:hover {
    color: var(--text);
    background: var(--surface-elevated);
  }
  .tab.on {
    background: var(--panel);
    border-color: var(--line-hi);
    color: var(--text);
    box-shadow: var(--shadow-card);
  }
  .tab.on::after {
    content: "";
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: -13px;
    height: 2px;
    border-radius: 2px;
    background: var(--red);
    box-shadow: 0 0 8px rgb(229 72 77 / 0.6);
  }
  .tab.on :global(.bmm-icon) {
    color: var(--red);
  }
  .tab .badge {
    height: 1.1rem;
    min-width: 1.1rem;
    padding: 0 5px;
  }

  .help-q {
    display: grid;
    place-items: center;
    width: 16px;
    height: 16px;
    font-weight: 800;
    font-size: 0.95rem;
    line-height: 1;
  }
  .notices:empty {
    display: none;
  }

  .right {
    display: flex;
    align-items: center;
    gap: 8px;
    flex: none;
  }
  .refresh.spinning :global(svg) {
    animation: bmm-spin 0.9s linear infinite;
  }

  /* live task indicator: thin line along the header edge + bottom-left status pill */
  .taskline {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 3px;
    border-radius: 0;
    background: transparent;
  }
  .task-slot {
    position: fixed;
    left: var(--space-4);
    bottom: var(--space-4);
    max-width: min(360px, calc(100vw - 32px));
    pointer-events: none;
    z-index: var(--z-popover);
  }
  .task {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0.48rem 0.9rem;
    border-radius: var(--radius-md);
    background: rgb(22 25 32 / 0.94);
    backdrop-filter: blur(8px);
    border: 1px solid var(--gold-border);
    color: var(--gold-text);
    font-size: 0.82rem;
    font-weight: 600;
    box-shadow: var(--shadow-md);
    animation: bmm-modal-in var(--dur-med) var(--ease-out) both;
  }
  .task-body {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    flex: 1;
  }
  .task-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .task-mini-track {
    height: 4px;
    min-width: 140px;
  }

  .setup {
    display: flex;
    width: calc(100% - 40px);
    margin: 14px 20px 0;
    text-align: left;
    font: inherit;
    cursor: pointer;
  }
  .setup:hover {
    border-color: var(--gold);
  }
  .setup-text {
    flex: 1;
  }

  .lovely-card {
    margin: 14px 20px 0;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }
  .done {
    align-self: flex-end;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    background: none;
    border: none;
    color: var(--muted);
    cursor: pointer;
    font: inherit;
    font-size: 0.82rem;
    padding: 2px 6px;
    border-radius: var(--radius-xs);
  }
  .done:hover {
    color: var(--text);
  }
  main {
    padding: 16px 20px 40px;
    outline: none;
  }

  /* two-row header on narrower windows: brand + actions on top, tabs underneath */
  @media (max-width: 1360px) {
    header {
      padding: 10px 14px;
      gap: 8px 10px;
    }
    .right {
      margin-left: auto;
      gap: 6px;
    }
    nav {
      order: 3;
      flex: 1 1 100%;
      padding-top: 6px;
      border-top: 1px solid var(--line-subtle);
    }
    .tabs {
      overflow-x: auto;
      scrollbar-width: none;
    }
    .tabs::-webkit-scrollbar {
      display: none;
    }
    .tab {
      flex: 1 1 auto;
      justify-content: center;
      padding: 0.38rem 0.7rem;
    }
    .tab.on::after {
      bottom: -7px;
    }
    .setup,
    .lovely-card {
      width: auto;
      margin-left: 14px;
      margin-right: 14px;
    }
    main {
      padding: 14px 14px 36px;
    }
  }
  @media (max-width: 780px) {
    .brand {
      font-size: 0.98rem;
      gap: 7px;
    }
    .logo {
      width: 24px;
      height: 24px;
    }
  }
  @media (max-width: 620px) {
    .tab-label {
      display: none;
    }
    .tab.on .tab-label {
      display: inline;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .refresh.spinning :global(svg) {
      animation: none;
    }
  }
</style>
