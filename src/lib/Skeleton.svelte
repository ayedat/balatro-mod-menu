<script lang="ts">
  interface Props {
    variant?: "card" | "row" | "text" | "rect" | "circle";
    width?: string;
    height?: string;
    lines?: number;
    count?: number;
    radius?: string;
    class?: string;
  }

  let {
    variant = "rect",
    width,
    height,
    lines = 3,
    count = 1,
    radius,
    class: className = "",
  }: Props = $props();

  const items = $derived(Array.from({ length: Math.max(1, count) }, (_, i) => i));
  const lineItems = $derived(Array.from({ length: Math.max(1, lines) }, (_, i) => i));
</script>

{#each items as idx (idx)}
  {#if variant === "card"}
    <div class="sk-card card-surface {className}" aria-hidden="true">
      <div class="skeleton sk-thumb"></div>
      <div class="sk-body">
        <div class="skeleton sk-title"></div>
        <div class="skeleton sk-sub"></div>
        <div class="skeleton sk-line"></div>
        <div class="skeleton sk-line short"></div>
      </div>
      <div class="sk-foot">
        <div class="skeleton sk-meta"></div>
        <div class="skeleton sk-btn"></div>
      </div>
    </div>
  {:else if variant === "row"}
    <div class="sk-row card-surface {className}" aria-hidden="true">
      <div class="skeleton sk-toggle"></div>
      <div class="sk-row-text">
        <div class="skeleton sk-title"></div>
        <div class="skeleton sk-sub"></div>
      </div>
      <div class="skeleton sk-btn"></div>
    </div>
  {:else if variant === "text"}
    <div class="sk-text {className}" aria-hidden="true">
      {#each lineItems as li (li)}
        <div
          class="skeleton sk-line"
          style:width={li === lineItems.length - 1 && lineItems.length > 1 ? "64%" : "100%"}
        ></div>
      {/each}
    </div>
  {:else if variant === "circle"}
    <div
      class="skeleton sk-circle {className}"
      style:width={width ?? "36px"}
      style:height={height ?? width ?? "36px"}
      aria-hidden="true"
    ></div>
  {:else}
    <div
      class="skeleton {className}"
      style:width={width ?? "100%"}
      style:height={height ?? "16px"}
      style:border-radius={radius}
      aria-hidden="true"
    ></div>
  {/if}
{/each}

<style>
  .sk-card {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .sk-thumb {
    width: 100%;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-md);
  }

  .sk-body {
    display: flex;
    flex-direction: column;
    gap: 7px;
    flex: 1;
  }

  .sk-title {
    height: 16px;
    width: 72%;
  }

  .sk-sub {
    height: 12px;
    width: 44%;
  }

  .sk-line {
    height: 12px;
    width: 100%;
  }

  .sk-line.short {
    width: 76%;
  }

  .sk-foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding-top: 2px;
  }

  .sk-meta {
    height: 14px;
    width: 42%;
  }

  .sk-btn {
    height: 32px;
    width: 88px;
    border-radius: var(--radius-md);
  }

  .sk-row {
    padding: 12px 14px;
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .sk-toggle {
    width: 42px;
    height: 24px;
    border-radius: var(--radius-pill);
    flex: none;
  }

  .sk-row-text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }

  .sk-text {
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: 100%;
  }

  .sk-circle {
    border-radius: 50%;
    flex: none;
  }
</style>
