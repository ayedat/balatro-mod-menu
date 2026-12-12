<script lang="ts">
  import { api, errText } from "./api";
  import { app } from "./state.svelte";
  import type { Modpack } from "./types";

  let {
    selectedFolders,
    visibleFolders,
    updatableIds,
    onselectall,
    onclear,
  }: {
    selectedFolders: string[];
    visibleFolders: string[];
    updatableIds: string[];
    onselectall: () => void;
    onclear: () => void;
  } = $props();

  let busy = $state<string | null>(null);
  let confirmingRemove = $state(false);
  let exporting = $state(false);
  let packName = $state("");
  let savedPack = $state<Modpack | null>(null);
  let copiedCode = $state(false);

  const allVisibleSelected = $derived(
    visibleFolders.length > 0 && visibleFolders.every((f) => selectedFolders.includes(f)),
  );

  $effect(() => {
    void selectedFolders.join("\0");
    confirmingRemove = false;
  });

  async function setEnabled(enabled: boolean) {
    if (busy || !selectedFolders.length) return;
    busy = enabled ? "enable" : "disable";
    try {
      const report = await api.bulkSetEnabled([...selectedFolders], enabled);
      if (report.succeeded.length) {
        const n = report.succeeded.length;
        app.toast(`turned ${enabled ? "on" : "off"} ${n} mod${n === 1 ? "" : "s"}`);
      }
      if (report.failed.length) {
        app.toast(
          `couldn't update ${report.failed.length} mod${report.failed.length === 1 ? "" : "s"}: ${report.failed[0].error}`,
          "err",
        );
      }
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      busy = null;
      await app.refreshInstalled();
    }
  }

  async function updateSelected() {
    if (busy || !updatableIds.length) return;
    busy = "update";
    try {
      for (const id of [...updatableIds]) {
        await app.install(id);
      }
    } finally {
      busy = null;
    }
  }

  async function removeSelected() {
    if (busy || !selectedFolders.length) return;
    busy = "remove";
    confirmingRemove = false;
    try {
      const report = await api.bulkUninstall([...selectedFolders]);
      if (report.succeeded.length) {
        const n = report.succeeded.length;
        app.toast(`removed ${n} mod${n === 1 ? "" : "s"}`);
      }
      if (report.failed.length) {
        app.toast(
          `couldn't remove ${report.failed.length} mod${report.failed.length === 1 ? "" : "s"}: ${report.failed[0].error}`,
          "err",
        );
      }
      onclear();
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      busy = null;
      await app.refreshInstalled();
    }
  }

  async function exportPack(e: SubmitEvent) {
    e.preventDefault();
    const name = packName.trim();
    if (!name || busy) return;
    busy = "export";
    try {
      const res = await api.packFromFolders(name, [...selectedFolders]);
      if (!res.pack.mods.length) {
        app.toast("none of the selected mods can go in a pack (they were added by hand)", "err");
        return;
      }
      await api.packSave(res.pack);
      savedPack = res.pack;
      copiedCode = false;
      exporting = false;
      packName = "";
      const skippedNote = res.skipped.length
        ? ` (skipped ${res.skipped.length} hand-installed)`
        : "";
      app.toast(`saved modpack "${res.pack.name}" with ${res.pack.mods.length} mod${res.pack.mods.length === 1 ? "" : "s"}${skippedNote}`);
    } catch (e) {
      app.toast(errText(e), "err");
    } finally {
      busy = null;
    }
  }

  async function copyShareCode() {
    if (!savedPack) return;
    try {
      const code = await api.packCode($state.snapshot(savedPack));
      await navigator.clipboard.writeText(code);
      copiedCode = true;
      app.toast(`copied share code for ${savedPack.name}`);
    } catch (e) {
      app.toast(errText(e), "err");
    }
  }
</script>

<div class="bulk" role="region" aria-label="Bulk mod actions">
  <div class="row">
    <div class="left">
      <strong class="count">{selectedFolders.length} selected</strong>
      {#if !allVisibleSelected}
        <button type="button" class="btn ghost sm" disabled={!!busy} onclick={onselectall}>Select all</button>
      {/if}
      <button type="button" class="btn ghost sm" disabled={!!busy} onclick={onclear}>Clear</button>
    </div>

    <div class="right">
      <button type="button" class="btn ghost sm" disabled={!!busy} onclick={() => setEnabled(true)}>
        {busy === "enable" ? "Enabling…" : "Enable"}
      </button>
      <button type="button" class="btn ghost sm" disabled={!!busy} onclick={() => setEnabled(false)}>
        {busy === "disable" ? "Disabling…" : "Disable"}
      </button>
      {#if updatableIds.length > 0}
        <button type="button" class="btn gold sm" disabled={!!busy} onclick={updateSelected}>
          {busy === "update" ? "Updating…" : `Update (${updatableIds.length})`}
        </button>
      {/if}
      <button
        type="button"
        class="btn blue sm"
        disabled={!!busy}
        onclick={() => {
          exporting = !exporting;
          savedPack = null;
          confirmingRemove = false;
        }}
      >
        Export pack
      </button>
      {#if confirmingRemove}
        <button type="button" class="btn danger sm" disabled={!!busy} onclick={removeSelected}>
          {busy === "remove" ? "Removing…" : "Confirm remove"}
        </button>
        <button type="button" class="btn ghost sm" disabled={!!busy} onclick={() => (confirmingRemove = false)}>
          Cancel
        </button>
      {:else}
        <button
          type="button"
          class="btn danger sm"
          disabled={!!busy}
          onclick={() => {
            confirmingRemove = true;
            exporting = false;
          }}
        >
          Remove
        </button>
      {/if}
    </div>
  </div>

  {#if exporting}
    <form class="export-row" onsubmit={exportPack}>
      <input
        placeholder="Modpack name"
        bind:value={packName}
        disabled={busy === "export"}
        aria-label="modpack name"
      />
      <button type="submit" class="btn blue sm" disabled={!packName.trim() || busy === "export"}>
        {busy === "export" ? "Saving…" : "Save pack"}
      </button>
      <button type="button" class="btn ghost sm" onclick={() => (exporting = false)}>Cancel</button>
    </form>
  {:else if savedPack}
    <div class="saved-row">
      <span class="muted">saved "{savedPack.name}" to your modpacks.</span>
      <button type="button" class="btn blue sm" onclick={copyShareCode}>
        {copiedCode ? "Copied" : "Copy share code"}
      </button>
      <button type="button" class="btn ghost sm" onclick={() => (savedPack = null)}>Dismiss</button>
    </div>
  {/if}
</div>

<style>
  .bulk {
    position: sticky;
    top: 8px;
    z-index: 15;
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-radius: var(--radius-md);
    padding: var(--space-3) var(--space-4);
    margin-bottom: var(--space-3);
    box-shadow: var(--shadow-md), inset 0 1px 0 rgb(255 255 255 / 0.05);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .left,
  .right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }
  .count {
    font-size: 0.9rem;
    margin-right: 4px;
  }
  .export-row,
  .saved-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .export-row input {
    flex: 1;
    min-width: 180px;
    padding: 0.35rem 0.65rem;
    font-size: 0.88rem;
  }
  .saved-row span {
    flex: 1;
    font-size: 0.85rem;
  }
</style>
