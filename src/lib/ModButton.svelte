<script lang="ts">
  import { app } from "./state.svelte";
  import type { ModEntry } from "./types";

  let { mod, wide = false }: { mod: ModEntry; wide?: boolean } = $props();
  const st = $derived(app.state(mod));
  const busy = $derived(!!app.busy[mod.id]);
  const blocked = $derived(!app.status?.paths.mods_dir);

  function install(e: MouseEvent) {
    e.stopPropagation();
    app.install(mod.id);
  }
</script>

<button
  class="btn"
  class:ghost={st === "installed"}
  class:gold={st === "update"}
  class:red={st === "none"}
  class:wide
  disabled={busy || st === "installed" || blocked}
  title={blocked ? "set your Mods folder in settings first" : ""}
  onclick={install}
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
