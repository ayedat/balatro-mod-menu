<script lang="ts">
  import Icon from "./Icon.svelte";
  import { t } from "./i18n/index.svelte";
  import { backdropClose, modal } from "./modal";
  import { shortcutGroups } from "./shortcuts";

  let { tabs, onclose }: { tabs: string[]; onclose: () => void } = $props();

  const groups = $derived(shortcutGroups(tabs));
</script>

<div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose }}>
  <div
    class="modal-sheet keys-sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby="keys-title"
    tabindex="-1"
    use:modal={{ onclose }}
  >
    <div class="keys-head">
      <span class="head-icon" aria-hidden="true"><Icon name="zap" size={18} /></span>
      <h2 id="keys-title">{t("keys.title")}</h2>
      <button type="button" class="btn ghost sm icon-only" aria-label={t("keys.close")} title="Esc" data-autofocus onclick={onclose}>
        <Icon name="x" size={16} />
      </button>
    </div>

    <div class="keys-body">
      {#each groups as g, gi (g.title)}
        <section aria-labelledby="keys-g{gi}">
          <h3 id="keys-g{gi}">{g.title}</h3>
          <dl>
            {#each g.rows as row (row.label)}
              <div class="row">
                <dt>{row.label}</dt>
                <dd>
                  {#each row.keys as combo, ci (ci)}
                    {#if ci > 0}<span class="or">{t("keys.or")}</span>{/if}
                    <span class="combo">
                      {#each combo as k, ki (ki)}
                        {#if ki > 0}<span class="plus" aria-hidden="true">+</span>{/if}
                        <kbd>{k}</kbd>
                      {/each}
                    </span>
                  {/each}
                </dd>
              </div>
            {/each}
          </dl>
        </section>
      {/each}
      <p class="foot">{t("keys.footer")}</p>
    </div>
  </div>
</div>

<style>
  .keys-sheet {
    width: min(620px, 100%);
    padding: 0;
  }
  .keys-head {
    position: sticky;
    top: 0;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 16px 18px 12px;
    background: var(--bg-2);
    border-bottom: 1px solid var(--line);
  }
  .head-icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    background: var(--gold-soft);
    color: var(--gold-text);
    border: 1px solid var(--gold-border);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: 1.1rem;
  }
  .keys-body {
    padding: 6px 18px 18px;
  }
  h3 {
    margin: 16px 0 6px;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--muted);
  }
  dl {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
  }
  .row:nth-child(odd) {
    background: rgb(255 255 255 / 0.025);
  }
  dt {
    color: var(--text-2);
  }
  dd {
    margin: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    flex: none;
  }
  .combo {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .plus,
  .or {
    color: var(--muted);
    font-size: 0.78rem;
  }
  kbd {
    display: inline-grid;
    place-items: center;
    min-width: 1.7rem;
    height: 1.6rem;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    background: var(--surface-elevated);
    color: var(--text);
    font: 600 0.78rem var(--font-sans);
  }
  .foot {
    margin: 14px 0 0;
    color: var(--muted);
    font-size: 0.82rem;
  }
</style>
