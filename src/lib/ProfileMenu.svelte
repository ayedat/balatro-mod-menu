<script lang="ts">
  // Header dropdown: which profile is active, switch in one click, make a new one.
  import { app } from "./state.svelte";

  let open = $state(false);
  let naming = $state(false);
  let name = $state("");

  async function create(e: SubmitEvent) {
    e.preventDefault();
    const trimmed = name.trim();
    if (!trimmed || app.busy["profile"]) return;
    if (await app.createProfile(trimmed)) {
      name = "";
      naming = false;
      open = false;
    }
  }
</script>

<svelte:window onclick={() => (open = false)} />

<div class="wrap">
  <button class="btn ghost sm" disabled={!app.status?.paths.mods_dir || !!app.busy["profile"]} onclick={(e) => { e.stopPropagation(); open = !open; }}>
    {app.busy["profile"] ? "switching..." : `👤 ${app.activeProfile ?? "no profile"}`} ▾
  </button>
  {#if open}
    <div class="menu" onclick={(e) => e.stopPropagation()} role="presentation">
      <p class="hint">each profile has its own mods turned on and its own saves.</p>
      {#each app.profiles as p (p.name)}
        <button class="item" class:on={p.name === app.activeProfile} disabled={p.name === app.activeProfile}
          onclick={() => { open = false; app.switchProfile(p.name); }}>
          {p.name === app.activeProfile ? "✓ " : ""}{p.name} <small>{p.enabled.length} mods</small>
        </button>
      {/each}
      {#if naming}
        <form onsubmit={create}>
          <input placeholder="profile name" bind:value={name} />
          <button class="btn red sm" disabled={!name.trim() || !!app.busy["profile"]}>make</button>
        </form>
        <p class="hint">starts as a copy of your current mods and saves.</p>
      {:else}
        <button class="item add" onclick={() => (naming = true)}>+ new profile from current setup</button>
      {/if}
    </div>
  {/if}
</div>

<style>
  .wrap { position: relative; }
  .menu { position: absolute; right: 0; top: calc(100% + 6px); width: 280px; background: var(--bg-2); border: 1px solid var(--line-hi); border-radius: 12px; padding: 8px; z-index: 30; box-shadow: 0 10px 30px rgb(0 0 0 / 0.5); display: flex; flex-direction: column; gap: 2px; }
  .hint { color: var(--muted); font-size: 0.78rem; margin: 2px 6px 6px; }
  .item { background: none; border: none; color: var(--text); text-align: left; padding: 8px 10px; border-radius: 8px; font: inherit; cursor: pointer; display: flex; justify-content: space-between; }
  .item:hover:not(:disabled) { background: var(--panel); }
  .item.on { color: var(--green); cursor: default; }
  .item small { color: var(--muted); }
  .add { color: var(--blue); }
  form { display: flex; gap: 6px; padding: 4px; }
  form input { flex: 1; min-width: 0; }
</style>
