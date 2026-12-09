<script lang="ts">
  import { app } from "./state.svelte";
  import type { ModEntry } from "./types";

  let { mod, wide = false }: { mod: ModEntry; wide?: boolean } = $props();
  const st = $derived(app.state(mod));
  const busy = $derived(!!app.busy[mod.id]);
  const blocked = $derived(!app.status?.paths.mods_dir);
</script>

<button
  class="btn {st === 'installed' ? 'ghost' : st === 'update' ? 'gold' : 'red'}"
  class:wide
  disabled={busy || st === "installed" || blocked}
  title={blocked ? "set your Mods folder in settings first" : ""}
  onclick={(e) => {
    e.stopPropagation();
    app.install(mod.id);
  }}
>
  {#if busy}installing...{:else if st === "installed"}installed{:else if st === "update"}update{:else}install{/if}
</button>

<style>
  .wide {
    width: 100%;
    padding: 0.7rem;
    font-size: 1rem;
  }
</style>
