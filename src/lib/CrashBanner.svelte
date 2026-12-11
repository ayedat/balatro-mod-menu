<script lang="ts">
  import { app } from "./state.svelte";

  let showLog = $state(false);
  const c = $derived(app.crash);
  const titleOf = (folder: string) => {
    const m = app.installed.find((i) => i.folder === folder);
    return m?.marker?.title ?? folder;
  };
</script>

{#if c}
  <div class="crash">
    <div class="top">
      <strong>💥 balatro crashed last time</strong>
      <button class="x" onclick={() => app.dismissCrash()} aria-label="dismiss">✕</button>
    </div>
    {#if c.suspects.length}
      <p>it looks like <b>{titleOf(c.suspects[0])}</b> caused it{c.suspects.length > 1 ? ` (also involved: ${c.suspects.slice(1).map(titleOf).join(", ")})` : ""}.</p>
      <div class="row">
        <button class="btn red sm" disabled={!!app.busy[c.suspects[0]]} onclick={async () => {
          const suspect = c.suspects[0];
          if (await app.setEnabled(suspect, false)) {
            app.toast(`turned off ${titleOf(suspect)}`);
            app.dismissCrash();
          }
        }}>
          turn off {titleOf(c.suspects[0])}
        </button>
        <button class="btn ghost sm" onclick={() => (showLog = !showLog)}>{showLog ? "hide" : "show"} the error</button>
      </div>
    {:else}
      <p>couldn't tell which mod did it from the log.</p>
      <button class="btn ghost sm" onclick={() => (showLog = !showLog)}>{showLog ? "hide" : "show"} the error</button>
    {/if}
    {#if showLog}
      <pre>{c.excerpt}</pre>
      <button class="btn ghost sm" onclick={() => navigator.clipboard.writeText(c.excerpt).then(() => app.toast("copied, paste it to the mod's author")).catch(() => app.toast("couldn't copy, select the text and copy it yourself", "err"))}>copy error</button>
    {/if}
  </div>
{/if}

<style>
  .crash { margin: 14px 20px 0; background: #2d1a1a; border: 1px solid #6b2a2a; border-radius: 14px; padding: 12px 16px; display: flex; flex-direction: column; gap: 8px; }
  .top { display: flex; justify-content: space-between; }
  p { margin: 0; color: var(--text-2); }
  .row { display: flex; gap: 8px; }
  .x { background: none; border: none; color: var(--muted); cursor: pointer; }
  pre { background: var(--bg); border-radius: 8px; padding: 10px; max-height: 260px; overflow: auto; font-size: 0.78rem; margin: 0; white-space: pre-wrap; }
</style>
