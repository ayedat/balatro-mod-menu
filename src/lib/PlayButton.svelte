<script lang="ts">
  import { tick } from "svelte";
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { t } from "./i18n/index.svelte";

  const MENU_ID = "play";

  let open = $state(false);
  let launching = $state(false);
  let wrapEl = $state<HTMLElement | null>(null);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLElement | null>(null);

  function menuItems(): HTMLButtonElement[] {
    if (!menuEl) return [];
    return [...menuEl.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)')];
  }

  function openMenu(focusEdge: "first" | "last" = "first") {
    open = true;
    window.dispatchEvent(new CustomEvent("bmm:menu-open", { detail: MENU_ID }));
    tick().then(() => {
      const items = menuItems();
      const target = focusEdge === "last" ? items.at(-1) : items[0];
      target?.focus();
    });
  }

  function closeMenu(restoreFocus = false) {
    if (!open) return;
    open = false;
    if (restoreFocus) tick().then(() => triggerEl?.focus());
  }

  function toggleMenu() {
    if (open) closeMenu();
    else openMenu("first");
  }

  function onTriggerKeydown(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      openMenu("first");
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      openMenu("last");
    }
  }

  function onMenuKeydown(e: KeyboardEvent) {
    const items = menuItems();
    if (!items.length) return;
    const idx = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      items[(idx + 1 + items.length) % items.length]?.focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      items[(idx - 1 + items.length) % items.length]?.focus();
    } else if (e.key === "Home") {
      e.preventDefault();
      items[0]?.focus();
    } else if (e.key === "End") {
      e.preventDefault();
      items.at(-1)?.focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      closeMenu(true);
    } else if (e.key === "Tab") {
      closeMenu(false);
    }
  }

  function onWindowClick(e: MouseEvent) {
    if (open && wrapEl && !wrapEl.contains(e.target as Node)) {
      closeMenu(false);
    }
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") {
      e.preventDefault();
      closeMenu(true);
    }
  }

  $effect(() => {
    const onOtherMenuOpen = (e: Event) => {
      const detail = (e as CustomEvent<string>).detail;
      if (detail !== MENU_ID && open) closeMenu(false);
    };
    window.addEventListener("bmm:menu-open", onOtherMenuOpen);
    return () => window.removeEventListener("bmm:menu-open", onOtherMenuOpen);
  });

  async function play(vanilla: boolean) {
    if (launching) return;
    closeMenu(false);
    launching = true;
    try {
      await api.launchGame(vanilla);
      if (vanilla) {
        app.toast(t("play.vanillaToast"), {
          tone: "info",
          detail: t("play.vanillaDetail"),
        });
      }
    } catch (e) {
      app.toastError(e, t("play.launchFailed"));
    } finally {
      launching = false;
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="split" bind:this={wrapEl}>
  <button
    type="button"
    class="btn green play-main"
    aria-keyshortcuts="Control+P"
    class:loading={launching}
    disabled={launching}
    aria-busy={launching}
    onclick={() => play(false)}
  >
    {#if launching}
      <span class="spinner" aria-hidden="true"></span>
      <span>{t("play.launching")}</span>
    {:else}
      <Icon name="play" size={14} />
      <span class="play-label">{t("play.play")}</span>
    {/if}
  </button>

  <button
    type="button"
    bind:this={triggerEl}
    class="btn green play-more"
    class:open
    disabled={launching}
    aria-label={t("play.moreOptions")}
    aria-haspopup="menu"
    aria-expanded={open}
    aria-controls="play-launch-menu"
    onclick={toggleMenu}
    onkeydown={onTriggerKeydown}
  >
    <Icon name="chevron-down" size={15} />
  </button>

  {#if open}
    <div
      bind:this={menuEl}
      id="play-launch-menu"
      class="menu"
      role="menu"
      aria-label={t("play.options")}
      tabindex="-1"
      onkeydown={onMenuKeydown}
    >
      <button type="button" class="item" role="menuitem" tabindex="-1" onclick={() => play(false)}>
        <span class="item-icon mod" aria-hidden="true"><Icon name="play" size={14} /></span>
        <span class="item-copy">
          <strong>{t("play.withMods")}</strong>
          <small>{t("play.withModsSub")}</small>
        </span>
      </button>
      <button type="button" class="item" role="menuitem" tabindex="-1" onclick={() => play(true)}>
        <span class="item-icon vanilla" aria-hidden="true"><Icon name="spade" size={14} /></span>
        <span class="item-copy">
          <strong>{t("play.vanilla")}</strong>
          <small>{t("play.vanillaSub")}</small>
        </span>
      </button>
    </div>
  {/if}
</div>

<style>
  .split {
    position: relative;
    display: inline-flex;
    align-items: stretch;
  }

  .play-main {
    border-top-right-radius: 0;
    border-bottom-right-radius: 0;
    padding: 0.48rem 0.95rem;
    font-weight: 800;
    letter-spacing: 0.015em;
    background: linear-gradient(180deg, #52d887 0%, #37b86b 100%);
    color: #062011;
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.42),
      0 3px 0 #1b733e,
      0 5px 14px rgb(63 191 116 / 0.28);
  }

  .play-main:active:not(:disabled) {
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.22),
      0 1px 0 #1b733e;
  }

  .play-more {
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
    padding: 0.48rem 0.48rem;
    border-left: 1px solid rgb(6 32 17 / 0.22);
    background: linear-gradient(180deg, #4ad07f 0%, #30ad63 100%);
    color: #062011;
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.36),
      0 3px 0 #1b733e,
      0 5px 14px rgb(63 191 116 / 0.22);
  }

  .play-more:active:not(:disabled) {
    box-shadow:
      inset 0 1px 0 rgb(255 255 255 / 0.2),
      0 1px 0 #1b733e;
  }

  .play-more :global(.bmm-icon) {
    transition: transform var(--dur-fast) var(--ease-out);
  }

  .play-more.open :global(.bmm-icon) {
    transform: rotate(180deg);
  }

  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 8px);
    min-width: 270px;
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-radius: var(--radius-md);
    padding: 6px;
    z-index: var(--z-popover);
    box-shadow: var(--shadow-lg), inset 0 1px 0 rgb(255 255 255 / 0.06);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: bmm-modal-in var(--dur-fast) var(--ease-out) both;
  }

  .item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    text-align: left;
    background: none;
    border: 1px solid transparent;
    color: var(--text);
    padding: 9px 10px;
    border-radius: var(--radius-sm);
    font: inherit;
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }

  .item:hover,
  .item:focus-visible {
    background: var(--surface-elevated);
    border-color: var(--line-hi);
    outline: none;
  }

  .item-icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-sm);
    flex: none;
  }

  .item-icon.mod {
    background: var(--green-soft);
    color: var(--green-text);
    border: 1px solid var(--green-border);
  }

  .item-icon.vanilla {
    background: var(--surface-elevated);
    color: var(--text-2);
    border: 1px solid var(--line-hi);
  }

  .item-copy {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }

  .item-copy strong {
    font-size: 0.88rem;
    font-weight: 700;
    line-height: 1.25;
  }

  .item-copy small {
    font-size: 0.76rem;
    color: var(--muted);
    line-height: 1.25;
  }

  @media (max-width: 780px) {
    .play-main {
      padding: 0.4rem 0.72rem;
      font-size: 0.88rem;
    }
    .play-more {
      padding: 0.4rem 0.42rem;
    }
  }
</style>
