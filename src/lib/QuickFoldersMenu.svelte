<script lang="ts">
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import type { FolderTarget } from "./types";
  import { t, type TKey } from "./i18n/index.svelte";

  let open = $state(false);
  let wrap = $state<HTMLDivElement | null>(null);

  const items: { label: TKey; hint: string; icon: "folder" | "info" | "package" | "save"; target: FolderTarget }[] = [
    { label: "folders.mods", hint: "Mods", icon: "folder", target: { kind: "mods" } },
    { label: "folders.logs", hint: "lovely/log", icon: "info", target: { kind: "logs" } },
    { label: "folders.game", hint: "Balatro", icon: "package", target: { kind: "game" } },
    { label: "folders.saves", hint: "", icon: "save", target: { kind: "saves" } },
  ];

  function onWindowClick(e: MouseEvent) {
    if (open && wrap && !wrap.contains(e.target as Node)) {
      open = false;
    }
  }

  function onWindowKeydown(e: KeyboardEvent) {
    if (open && e.key === "Escape") {
      open = false;
    }
  }

  async function openTarget(target: FolderTarget) {
    open = false;
    try {
      await api.openFolder(target);
    } catch (e) {
      app.toastError(e);
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="wrap" bind:this={wrap}>
  <button
    type="button"
    class="btn ghost"
    class:open
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    <Icon name="folder-open" size={15} />
    {t("folders.button")}
    <Icon name="chevron-down" size={14} class="caret" />
  </button>
  {#if open}
    <div class="menu" role="menu">
      {#each items as item (item.target.kind)}
        <button
          type="button"
          class="item"
          role="menuitem"
          onclick={() => openTarget(item.target)}
        >
          <span class="item-label"><Icon name={item.icon} size={14} />{t(item.label)}</span>
          <small>{item.hint || t("folders.savesHint")}</small>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }
  .wrap :global(.caret) {
    color: var(--muted);
    transition: transform var(--dur-fast) var(--ease-out);
  }
  button.open :global(.caret) {
    transform: rotate(180deg);
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 8px);
    width: 260px;
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-radius: var(--radius-md);
    padding: 8px;
    z-index: var(--z-popover);
    box-shadow: var(--shadow-lg), inset 0 1px 0 rgb(255 255 255 / 0.06);
    display: flex;
    flex-direction: column;
    gap: 2px;
    animation: bmm-modal-in var(--dur-fast) var(--ease-out) both;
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
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .item-label {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .item:hover,
  .item:focus-visible {
    background: var(--surface-elevated);
    border-color: var(--line-hi);
    outline: none;
  }
  .item small {
    color: var(--muted);
    font-size: 0.75rem;
  }
</style>
