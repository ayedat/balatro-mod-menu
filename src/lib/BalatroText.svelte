<script lang="ts">
  import { parseBalatroText } from "./creator";

  interface Props {
    text: string;
    block?: boolean;
  }

  let { text, block = false }: Props = $props();

  const segs = $derived(parseBalatroText(text));
</script>

{#if block}
  <p class="line">
    {#if segs.length === 0}
      <span class="t plain"> </span>
    {:else}
      {#each segs as seg, i (i)}
        <span class="t {seg.style}">{seg.text}</span>
      {/each}
    {/if}
  </p>
{:else if segs.length === 0}
  <span class="t plain"> </span>
{:else}
  {#each segs as seg, i (i)}
    <span class="t {seg.style}">{seg.text}</span>
  {/each}
{/if}

<style>
  .line {
    margin: 0;
  }

  .t {
    white-space: pre-wrap;
  }

  .plain {
    color: inherit;
  }

  .mult {
    color: #ff6b6b;
    font-weight: 700;
  }

  .chips {
    color: #6eb6ff;
    font-weight: 700;
  }

  .money {
    color: #f5c451;
    font-weight: 700;
  }

  .attention {
    color: #ff9a3c;
    font-weight: 700;
  }

  .green {
    color: #5ddeaf;
    font-weight: 700;
  }

  .inactive {
    color: var(--muted);
    font-weight: 650;
  }

  .xmult {
    color: #fff;
    background: #e5484d;
    font-weight: 800;
    border-radius: 3px;
    padding: 0 0.18em;
  }
</style>
