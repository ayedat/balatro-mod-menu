<script lang="ts">
  import { app } from "./state.svelte";
</script>

<div class="toasts" aria-live="polite">
  {#each app.toasts as t (t.id)}
    <div class="toast {t.kind}">{t.text}</div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 50;
    max-width: 380px;
  }
  .toast {
    background: var(--bg-2);
    border: 1px solid var(--line-hi);
    border-left: 4px solid var(--green);
    padding: 10px 14px;
    border-radius: 10px;
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.4);
    font-size: 0.9rem;
  }
  .toast.err {
    border-left-color: var(--red);
  }
</style>
