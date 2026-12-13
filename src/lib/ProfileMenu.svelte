<script lang="ts">
  // Header dropdown: which profile is active, switch in one click, make a new one.
  import { tick } from "svelte";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import { t } from "./i18n/index.svelte";

  const MENU_ID = "profile";

  let open = $state(false);
  let naming = $state(false);
  let name = $state("");
  let creating = $state(false);

  let wrapEl = $state<HTMLElement | null>(null);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLElement | null>(null);
  let inputEl = $state<HTMLInputElement | null>(null);

  const busy = $derived(!!app.busy["profile"]);
  const disabled = $derived(!app.status?.paths.mods_dir || busy);

  function menuItems(): HTMLButtonElement[] {
    if (!menuEl) return [];
    return [...menuEl.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled), [role="menuitemradio"]:not(:disabled)')];
  }

  function openMenu(focusEdge: "first" | "last" = "first") {
    if (disabled) return;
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
    naming = false;
    name = "";
    if (restoreFocus) tick().then(() => triggerEl?.focus());
  }

  function toggleMenu() {
    if (open) closeMenu();
    else openMenu("first");
  }

  function startNaming() {
    naming = true;
    tick().then(() => inputEl?.focus());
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
    const target = e.target as HTMLElement | null;
    if (e.key === "Escape") {
      e.preventDefault();
      if (naming) {
        naming = false;
        name = "";
        tick().then(() => menuItems().at(-1)?.focus());
      } else {
        closeMenu(true);
      }
      return;
    }
    // Let the text input handle arrow keys, Home, End normally while naming a profile
    if (target?.tagName === "INPUT") return;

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
    } else if (e.key === "Tab" && !naming) {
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

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || creating || app.busy["profile"]) return;
    creating = true;
    try {
      if (await app.createProfile(trimmed)) closeMenu(true);
    } finally {
      creating = false;
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="wrap" bind:this={wrapEl}>
  <button
    type="button"
    bind:this={triggerEl}
    class="btn ghost sm trigger"
    class:open
    class:loading={busy}
    {disabled}
    aria-haspopup="menu"
    aria-expanded={open}
    aria-controls="profile-switcher-menu"
    aria-label={app.activeProfile ? t("profiles.aria", { name: app.activeProfile }) : t("profiles.switch")}
    title={app.activeProfile ? t("profiles.active", { name: app.activeProfile }) : t("profiles.noActive")}
    onclick={toggleMenu}
    onkeydown={onTriggerKeydown}
  >
    {#if busy}
      <span class="spinner" aria-hidden="true"></span>
      <span class="label">{t("profiles.switching")}</span>
    {:else}
      <span class="user-icon" class:active={!!app.activeProfile} aria-hidden="true">
        <Icon name="user" size={14} />
      </span>
      <span class="label">{app.activeProfile ?? t("profiles.none")}</span>
      <Icon name="chevron-down" size={14} class="caret" />
    {/if}
  </button>

  {#if open}
    <div
      bind:this={menuEl}
      id="profile-switcher-menu"
      class="menu"
      role="menu"
      aria-label={t("profiles.menu")}
      tabindex="-1"
      onkeydown={onMenuKeydown}
    >
      <div class="menu-head">
        <span class="section-title">{t("profiles.title")}</span>
        <p class="hint">{t("profiles.hint")}</p>
      </div>

      <div class="list">
        {#if app.profiles.length}
          {#each app.profiles as p (p.name)}
            {@const active = p.name === app.activeProfile}
            <button
              type="button"
              class="item"
              class:on={active}
              role="menuitemradio"
              aria-checked={active}
              tabindex="-1"
              disabled={active}
              onclick={() => {
                closeMenu(false);
                app.switchProfile(p.name);
              }}
            >
              <span class="item-left">
                <span class="check-slot" aria-hidden="true">
                  {#if active}<Icon name="check" size={14} />{/if}
                </span>
                <span class="item-name truncate">{p.name}</span>
              </span>
              <span class="pill" class:ok={active}>
                {t("profiles.mods", { count: p.enabled.length })}
              </span>
            </button>
          {/each}
        {:else}
          <p class="empty-profiles">{t("profiles.empty")}</p>
        {/if}
      </div>

      <div class="divider" role="separator"></div>

      {#if naming}
        <form class="create-form" onsubmit={create}>
          <input
            bind:this={inputEl}
            type="text"
            placeholder={t("profiles.namePlaceholder")}
            aria-label={t("profiles.name")}
            bind:value={name}
            disabled={creating}
          />
          <div class="form-actions">
            <button type="submit" class="btn blue sm" disabled={!name.trim() || creating || busy}>
              {creating ? t("profiles.creating") : t("profiles.create")}
            </button>
            <button
              type="button"
              class="btn ghost sm"
              disabled={creating}
              onclick={() => {
                naming = false;
                name = "";
              }}
            >
              {t("common.cancel")}
            </button>
          </div>
          <p class="hint form-hint">{t("profiles.createHint")}</p>
        </form>
      {:else}
        <button type="button" class="item add" role="menuitem" tabindex="-1" onclick={startNaming}>
          <span class="item-left">
            <Icon name="plus" size={15} />
            <span>{t("profiles.new")}</span>
          </span>
        </button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }

  .trigger {
    max-width: 170px;
  }

  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 110px;
  }

  .user-icon {
    position: relative;
    display: inline-flex;
    color: var(--muted);
  }

  .user-icon.active {
    color: var(--green-text);
  }

  .trigger :global(.caret) {
    color: var(--muted);
    transition: transform var(--dur-fast) var(--ease-out);
  }

  .trigger.open :global(.caret) {
    transform: rotate(180deg);
  }

  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 8px);
    width: 300px;
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-radius: var(--radius-md);
    padding: 8px;
    z-index: var(--z-popover);
    box-shadow: var(--shadow-lg), inset 0 1px 0 rgb(255 255 255 / 0.06);
    display: flex;
    flex-direction: column;
    gap: 4px;
    animation: bmm-modal-in var(--dur-fast) var(--ease-out) both;
  }

  .menu-head {
    padding: 4px 8px 6px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .hint {
    color: var(--muted);
    font-size: 0.76rem;
    line-height: 1.35;
    margin: 0;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 240px;
    overflow-y: auto;
  }

  .empty-profiles {
    margin: 2px 8px 6px;
    font-size: 0.8rem;
    color: var(--muted);
  }

  .item {
    background: none;
    border: 1px solid transparent;
    color: var(--text);
    text-align: left;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    font: inherit;
    font-size: 0.88rem;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      border-color var(--dur-fast) var(--ease-out);
  }

  .item:hover:not(:disabled),
  .item:focus-visible:not(:disabled) {
    background: var(--surface-elevated);
    border-color: var(--line-hi);
    outline: none;
  }

  .item.on {
    background: var(--green-soft);
    border-color: var(--green-border);
    color: var(--green-text);
    cursor: default;
  }

  .item-left {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .check-slot {
    width: 15px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex: none;
    color: var(--green);
  }

  .item-name {
    font-weight: 600;
  }

  .divider {
    height: 1px;
    background: var(--line);
    margin: 4px 2px;
  }

  .add {
    color: var(--blue-text);
    font-weight: 600;
  }

  .add:hover,
  .add:focus-visible {
    color: #ffffff;
  }

  .create-form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 4px;
  }

  .create-form input {
    width: 100%;
    padding: 0.45rem 0.7rem;
    font-size: 0.88rem;
  }

  .form-actions {
    display: flex;
    gap: 6px;
    justify-content: flex-end;
  }

  .form-hint {
    padding: 0 2px;
  }

  @media (max-width: 780px) {
    .label {
      max-width: 82px;
    }
  }
</style>
