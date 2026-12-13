<script lang="ts">
  import Icon, { type IconName } from "./Icon.svelte";
  import { app, type ToastTone } from "./state.svelte";
  import { t } from "./i18n/index.svelte";

  const iconFor: Record<ToastTone, IconName> = {
    ok: "check-circle",
    info: "info",
    warn: "alert-triangle",
    err: "alert-circle",
  };
</script>

<div class="toasts" class:lifted={!!app.activeTask} role="region" aria-label={t("toasts.region")}>
  {#each app.toasts as toast (toast.id)}
    <div
      class="toast {toast.tone}"
      role={toast.tone === "err" ? "alert" : "status"}
      aria-live={toast.tone === "err" ? "assertive" : "polite"}
      aria-atomic="true"
      onmouseenter={() => app.pauseToast(toast.id)}
      onmouseleave={() => app.resumeToast(toast.id)}
      onfocusin={() => app.pauseToast(toast.id)}
      onfocusout={() => app.resumeToast(toast.id)}
    >
      <span class="accent" aria-hidden="true"></span>
      <span class="glyph" aria-hidden="true">
        <Icon name={iconFor[toast.tone]} size={17} />
      </span>
      <div class="content">
        <p class="msg">{toast.message}</p>
        {#if toast.detail}
          <p class="detail">{toast.detail}</p>
        {/if}
      </div>
      {#if toast.dismissible}
        <button
          type="button"
          class="dismiss"
          aria-label={t("toasts.dismiss")}
          onclick={() => app.dismissToast(toast.id)}
        >
          <Icon name="x" size={14} />
        </button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: var(--space-4);
    bottom: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    z-index: var(--z-toast);
    width: min(400px, calc(100vw - 24px));
    pointer-events: none;
    transition: bottom var(--dur-med) var(--ease-out);
  }

  /* Keep notices clear of the live task pill in the opposite corner. */
  .toasts.lifted {
    bottom: calc(var(--space-4) + 64px);
  }

  .toast {
    --tone-color: var(--green);
    --tone-soft: var(--green-soft);
    --tone-border: var(--green-border);

    position: relative;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 11px 12px 11px 14px;
    border-radius: var(--radius-md);
    background: color-mix(in srgb, var(--bg-2) 92%, var(--tone-color) 8%);
    border: 1px solid var(--line-hi);
    box-shadow: var(--shadow-md), inset 0 1px 0 rgb(255 255 255 / 0.05);
    overflow: hidden;
    pointer-events: auto;
    animation: toast-in var(--dur-med) var(--ease-out) both;
  }

  .toast.info {
    --tone-color: var(--blue);
    --tone-soft: var(--blue-soft);
    --tone-border: var(--blue-border);
  }

  .toast.warn {
    --tone-color: var(--gold);
    --tone-soft: var(--gold-soft);
    --tone-border: var(--gold-border);
  }

  .toast.err {
    --tone-color: var(--red);
    --tone-soft: var(--red-soft);
    --tone-border: var(--red-border);
    border-color: var(--red-border);
  }

  .accent {
    position: absolute;
    inset: 0 auto 0 0;
    width: 4px;
    background: var(--tone-color);
  }

  .glyph {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: var(--radius-sm);
    background: var(--tone-soft);
    color: var(--tone-color);
    flex: none;
    margin-top: 1px;
  }

  .content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .msg {
    margin: 0;
    font-size: 0.88rem;
    font-weight: 600;
    line-height: 1.38;
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .detail {
    margin: 0;
    font-size: 0.78rem;
    line-height: 1.38;
    color: var(--text-2);
    overflow-wrap: anywhere;
  }

  .dismiss {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    margin: -2px -4px -2px 0;
    border: none;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .dismiss:hover {
    background: rgb(255 255 255 / 0.08);
    color: var(--text);
  }

  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.97);
    }
    to {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .toast {
      animation: none;
    }
  }
</style>
