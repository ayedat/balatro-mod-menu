<script lang="ts">
  // One setting from a mod's config. Tables nest; plain values get an input.
  import LuaField from "./LuaField.svelte";
  import type { Lua } from "./types";

  let { value = $bindable(), label, depth = 0 }: { value: Lua; label: string; depth?: number } = $props();
  const pretty = (s: string) => s.replace(/_/g, " ");
</script>

{#if value.type === "table"}
  <fieldset style="--d: {depth}">
    {#if label}<legend>{pretty(label)}</legend>{/if}
    {#each value.value as entry, i (i)}
      <LuaField bind:value={entry.value} label={entry.key == null ? `#${i + 1}` : String(entry.key)} depth={depth + 1} />
    {/each}
  </fieldset>
{:else if value.type === "bool"}
  <label class="row"><span>{pretty(label)}</span><input type="checkbox" bind:checked={value.value} /></label>
{:else if value.type === "number"}
  <label class="row"><span>{pretty(label)}</span><input type="number" step="any" bind:value={value.value} /></label>
{:else}
  <label class="row"><span>{pretty(label)}</span><input bind:value={value.value} /></label>
{/if}

<style>
  fieldset { border: 1px solid var(--line); border-radius: 10px; padding: 6px 10px 10px; margin: 6px 0; display: flex; flex-direction: column; gap: 6px; }
  legend { color: var(--muted); font-size: 0.8rem; padding: 0 4px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 0.9rem; }
  .row span { overflow-wrap: anywhere; }
  .row input:not([type="checkbox"]) { width: 50%; }
  input[type="checkbox"] { width: 18px; height: 18px; }
</style>
