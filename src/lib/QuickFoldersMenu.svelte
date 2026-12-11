<script lang="ts">
  import { api, errText } from "./api";
  import { app } from "./state.svelte";
  import type { FolderTarget } from "./types";

  let open = $state(false);
  let wrap = $state<HTMLDivElement | null>(null);

  const items: { label: string; hint: string; target: FolderTarget }[] = [
    { label: "mods folder", hint: "Mods", target: { kind: "mods" } },
    { label: "lovely logs", hint: "lovely/log", target: { kind: "logs" } },
    { label: "game folder", hint: "Balatro", target: { kind: "game" } },
    { label: "saves & config", hint: "slots & .jkr", target: { kind: "saves" } },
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
      app.toast(errText(e), "err");
    }
  }
</script>

<svelte:window onclick={onWindowClick} onkeydown={onWindowKeydown} />

<div class="wrap" bind:this={wrap}>
  <button
    type="button"
    class="btn ghost"
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={() => (open = !open)}
  >
    folders ▾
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
          <span>{item.label}</span>
          <small>{item.hint}</small>
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .wrap {
    position: relative;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    width: 240px;
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-radius: 12px;
    padding: 6px;
    z-index: 30;
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.5);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .item {
    background: none;
    border: none;
    color: var(--text);
    text-align: left;
    padding: 8px 10px;
    border-radius: 8px;
    font: inherit;
    cursor: pointer;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .item:hover,
  .item:focus-visible {
    background: var(--panel);
    outline: none;
  }
  .item small {
    color: var(--muted);
    font-size: 0.78rem;
  }
</style>
