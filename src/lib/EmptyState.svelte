<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  interface Props {
    icon?: IconName;
    title: string;
    description?: string;
    tone?: "default" | "error" | "warn";
    compact?: boolean;
    actionLabel?: string;
    actionTone?: "red" | "blue" | "gold" | "green" | "ghost";
    onaction?: () => void;
    children?: Snippet;
  }

  let {
    icon = "spade",
    title,
    description,
    tone = "default",
    compact = false,
    actionLabel,
    actionTone = "red",
    onaction,
    children,
  }: Props = $props();
</script>

<div class="empty-state {tone}" class:compact role={tone === "error" ? "alert" : "status"}>
  <div class="medallion" aria-hidden="true">
    <Icon name={icon} size={compact ? 22 : 28} />
  </div>
  <h3 class="title">{title}</h3>
  {#if description}
    <p class="desc">{description}</p>
  {/if}
  {#if actionLabel && onaction}
    <div class="actions">
      <button type="button" class="btn {actionTone}" onclick={onaction}>
        {actionLabel}
      </button>
    </div>
  {:else if children}
    <div class="actions">
      {@render children()}
    </div>
  {/if}
</div>

<style>
  .empty-state {
    --es-color: var(--muted);
    --es-bg: var(--surface-elevated);
    --es-border: var(--line-hi);

    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    gap: 8px;
    padding: 48px 24px;
    border-radius: var(--radius-lg);
    border: 1px dashed var(--line-hi);
    background: rgb(26 29 35 / 0.55);
  }

  .empty-state.compact {
    padding: 28px 18px;
  }

  .empty-state.error {
    --es-color: var(--red-text);
    --es-bg: var(--red-soft);
    --es-border: var(--red-border);
    border-color: var(--red-border);
    background: linear-gradient(180deg, rgb(229 72 77 / 0.08), rgb(26 29 35 / 0.65));
  }

  .empty-state.warn {
    --es-color: var(--gold-text);
    --es-bg: var(--gold-soft);
    --es-border: var(--gold-border);
    border-color: var(--gold-border);
    background: linear-gradient(180deg, rgb(242 185 59 / 0.08), rgb(26 29 35 / 0.65));
  }

  .medallion {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    border-radius: var(--radius-lg);
    background: var(--es-bg);
    border: 1px solid var(--es-border);
    color: var(--es-color);
    margin-bottom: 4px;
    box-shadow: var(--shadow-sm);
  }

  .compact .medallion {
    width: 44px;
    height: 44px;
    border-radius: var(--radius-md);
  }

  .title {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 700;
    color: var(--text);
  }

  .desc {
    margin: 0;
    max-width: 46ch;
    font-size: 0.88rem;
    line-height: 1.5;
    color: var(--muted);
  }

  .actions {
    margin-top: 8px;
    display: flex;
    gap: var(--space-2);
    flex-wrap: wrap;
    justify-content: center;
  }
</style>
