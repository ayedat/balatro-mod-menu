<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { itemLabel, type ItemKind } from "./creator";
  import ItemRefField from "./ItemRefField.svelte";
  import type { CreatorMod, ItemRef } from "./types";

  interface Props {
    label: string;
    kind: ItemKind;
    mod: CreatorMod;
    items: ItemRef[];
    excludeKey?: string;
    onchange: (items: ItemRef[]) => void;
  }

  let { label, kind, mod, items, excludeKey, onchange }: Props = $props();
</script>

<div class="list">
  <span class="field-label">{label}</span>
  {#if items.length === 0}
    <p class="hint">{t("cr.itemRef.noneYet")}</p>
  {:else}
    <ul>
      {#each items as item, i (`${item.source}:${item.key}:${i}`)}
        <li>
          <span>{itemLabel(mod, kind, item)}</span>
          <button type="button" class="btn ghost sm" onclick={() => onchange(items.filter((_, index) => index !== i))}>{t("cr.blind.remove")}</button>
        </li>
      {/each}
    </ul>
  {/if}
  <ItemRefField
    label={t("cr.itemRef.add")}
    {kind}
    {mod}
    value={null}
    {excludeKey}
    emptyLabel={t("cr.itemRef.chooseOne")}
    onchange={(next) => {
      if (next) onchange([...items, next]);
    }}
  />
</div>

<style>
  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg-2);
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }
</style>
