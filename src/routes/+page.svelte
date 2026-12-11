<script lang="ts">
  import { onMount, tick } from "svelte";
  import { inTauriApp } from "$lib/api";
  import CrashBanner from "$lib/CrashBanner.svelte";
  import DeepLinkDialog from "$lib/DeepLinkDialog.svelte";
  import Icon, { type IconName } from "$lib/Icon.svelte";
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
  import { app, batchFraction } from "$lib/state.svelte";
  import type { ModEntry } from "$lib/types";

  type Tab = "browse" | "installed" | "modpacks" | "settings";
  const TABS: { id: Tab; label: string; icon: IconName }[] = [
    { id: "browse", label: "Browse", icon: "search" },
    { id: "installed", label: "Installed", icon: "package" },
    { id: "modpacks", label: "Modpacks", icon: "layers" },
    { id: "settings", label: "Settings", icon: "settings" },
  ];

  let tab = $state<Tab>("browse");
  let open = $state<ModEntry | null>(null);
  let mainEl = $state<HTMLElement | null>(null);

  let deepLink = $state<string | null>(null);

  onMount(() => {
    app.init();
    updater.check();
    if (inTauriApp) {
      // balatro-mod-menu:// links, both the one that started the app and later ones
      import("@tauri-apps/plugin-deep-link").then(async ({ getCurrent, onOpenUrl }) => {
        const first = await getCurrent().catch(() => null);
        if (first?.length) deepLink = first[0];
        await onOpenUrl((urls) => urls.length && (deepLink = urls[0]));
      });
    }
  });

  // keep the card on the home screen until lovely is in, and on linux until
  // they've dealt with the launch option
  let launchDone = $state(typeof localStorage !== "undefined" && !!localStorage.getItem("lovelyLaunchDone"));
  const showLovelyCard = $derived(
    app.lovely === "missing" || (!!app.status?.lovely?.launch_option && !launchDone),
  );
  const lovelyCardVisible = $derived(showLovelyCard && tab === "browse");

  // determinate progress for batches (Update all), indeterminate for everything else
  const taskProgress = $derived(app.batch && app.batch.total > 0 ? batchFraction(app.batch) : null);

  function badgeFor(id: Tab): { text: string; tone: "" | "red" } | null {
    if (id === "installed" && app.updates.length) return { text: String(app.updates.length), tone: "" };
    // when lovely is simply missing the header button + home card already say so; only the
    // "can't find the game" case needs the settings tab to call for attention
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
    tab = TABS[next].id;
    tick().then(() => document.getElementById(`tab-${tab}`)?.focus());
  }

  function skipToContent(e: MouseEvent) {
    e.preventDefault();
    mainEl?.focus();
    mainEl?.scrollIntoView({ block: "start" });
  }
</script>

<a class="skip" href="#main-content" onclick={skipToContent}>Skip to content</a>

<header>
  <div class="brand">
    <img class="logo" src="/icon.svg" alt="" width="28" height="28" />
    <span>Balatro Mod Menu</span>
  </div>

  <nav aria-label="Main">
    <div class="tabs" role="tablist" aria-label="Sections" tabindex="-1" onkeydown={onTabKeydown}>
      {#each TABS as t (t.id)}
        {@const badge = badgeFor(t.id)}
        <button
          type="button"
          role="tab"
          id="tab-{t.id}"
          class="tab"
          class:on={tab === t.id}
          aria-selected={tab === t.id}
          aria-controls="panel-{t.id}"
          tabindex={tab === t.id ? 0 : -1}
          onclick={() => (tab = t.id)}
        >
          <Icon name={t.icon} size={16} />
          <span class="tab-label">{t.label}</span>
          {#if badge}
            <span class="badge {badge.tone}" aria-label={t.id === "installed" ? `${badge.text} updates available` : "needs attention"}>{badge.text}</span>
          {/if}
        </button>
      {/each}
    </div>
  </nav>

  <div class="right">
    <LovelyButton onmanage={() => (tab = "settings")} quiet={lovelyCardVisible} />
    <ProfileMenu />
    <button
      type="button"
      class="btn ghost sm icon-only refresh"
      class:spinning={app.loadingIndex}
      title="Refresh mod list"
      aria-label={app.loadingIndex ? "Refreshing mod list" : "Refresh mod list"}
      aria-busy={app.loadingIndex}
      disabled={app.loadingIndex}
      onclick={() => app.loadIndex(true, { toast: tab !== "browse" })}
    >
      <Icon name="refresh" size={16} />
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

<UpdateBanner />
<CrashBanner />

{#if app.lovely === "nogame" && app.status && tab !== "settings"}
  <button type="button" class="banner warn setup" onclick={() => (tab = "settings")}>
    <Icon name="alert-triangle" size={18} />
    <span class="setup-text">Couldn't find Balatro. Set the game folder in Settings.</span>
    <Icon name="chevron-right" size={16} />
  </button>
{/if}

{#if lovelyCardVisible}
  <div class="lovely-card">
    <LovelyCard />
    {#if app.status?.lovely?.launch_option}
      <button
        type="button"
        class="done"
        onclick={() => {
          localStorage.setItem("lovelyLaunchDone", "1");
          launchDone = true;
        }}
      >
        <Icon name="check" size={14} /> Done, hide this
      </button>
    {/if}
  </div>
{/if}

<main id="main-content" tabindex="-1" bind:this={mainEl}>
  <div role="tabpanel" id="panel-{tab}" aria-labelledby="tab-{tab}">
    {#if tab === "browse"}
      <BrowseView onopen={(m) => (open = m)} />
    {:else if tab === "installed"}
      <InstalledView onopen={(m) => (open = m)} />
    {:else if tab === "modpacks"}
      <ModpacksView />
    {:else}
      <SettingsView />
    {/if}
  </div>
</main>

{#if open}
  <ModDetail mod={open} onclose={() => (open = null)} onopen={(m) => (open = m)} />
{/if}

{#if deepLink}
  <DeepLinkDialog url={deepLink} onclose={() => (deepLink = null)} />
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
  @media (max-width: 1140px) {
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
