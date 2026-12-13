<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel, rarityName, setLabel } from "./creatorLabels";
  import ArtEditor from "./ArtEditor.svelte";
  import DescriptionField from "./DescriptionField.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import ItemRefField from "./ItemRefField.svelte";
  import TagCard from "./TagCard.svelte";
  import { CREATE_SETS, RARITIES, TAG_REWARD_KINDS, artSize, defaultTagReward, describeTag, type FieldError } from "./creator";
  import type { CreatorMod, Tag, TagReward } from "./types";

  interface Props {
    mod: CreatorMod;
    modId: string;
    index: number;
    tag: Tag;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { mod, modId, index, tag, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  const size = artSize("tag");
  const lines = $derived(describeTag(tag, mod));

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    const field = `tags[${index}].${suffix}`;
    return fieldError.field === field || fieldError.field.startsWith(`${field}.`) || fieldError.field.startsWith(`${field}[`) ? fieldError.message : null;
  }

  function touch() {
    if (tag.description_auto) tag.description = describeTag(tag, mod);
    ondirty();
  }

  function setReward(kind: TagReward["kind"]) {
    tag.reward = defaultTagReward(kind);
    touch();
  }
</script>

<EditorFrame title={tag.name || t("cr.kind.tag")} backLabel={t("cr.challenge.tags")} {onback} {onremove}>
  {#snippet preview()}
    <TagCard {tag} {mod} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={tag.name} oninput={(e) => { tag.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={tag.key}
          spellcheck="false"
          autocapitalize="off"
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== tag.key) onrename(tag.key, next);
            tag.key = next;
            ondirty();
          }}
        />
        <span class="hint">{t("cr.blind.uniqueAcrossThisModS")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.tag.minimumAnte1To8")}</span>
        <input
          type="number"
          min="1"
          max="8"
          step="1"
          value={tag.min_ante}
          oninput={(e) => {
            const n = Number(e.currentTarget.value);
            tag.min_ante = Number.isFinite(n) ? n : 1;
            touch();
          }}
        />
        {#if err("min_ante")}<span class="field-error" role="alert">{err("min_ante")}</span>{/if}
      </label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.art")}</h3>
    <p class="hint">{t("cr.tag.squareTagIconPxPy", { px: size.px, py: size.py })}</p>
    <ArtEditor {modId} item={tag} {artUrl} px={size.px} py={size.py} {onart} {ondirty} {onsave} />
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.tag.reward")}</h3>
    {#if err("reward")}<p class="field-error" role="alert">{err("reward")}</p>{/if}
    <label class="field">
      <span class="field-label">{t("cr.tag.whenTheTagTriggers")}</span>
      <select value={tag.reward.kind} onchange={(e) => setReward(e.currentTarget.value as TagReward["kind"])}>
        {#each TAG_REWARD_KINDS as kind (kind.id)}
          <option value={kind.id}>{listLabel("tagReward", kind)}</option>
        {/each}
      </select>
    </label>
    {#if tag.reward.kind === "dollars"}
      <label class="field">
        <span class="field-label">{t("cr.tag.dollars1To50")}</span>
        <input type="number" min="1" max="50" step="1" value={tag.reward.amount} oninput={(e) => { if (tag.reward.kind === "dollars") { tag.reward.amount = Number(e.currentTarget.value); touch(); } }} />
      </label>
    {:else if tag.reward.kind === "booster"}
      <ItemRefField label={t("cr.tag.pack")} kind="booster" {mod} value={tag.reward.pack} onchange={(next) => { if (next && tag.reward.kind === "booster") { tag.reward.pack = next; touch(); } }} />
    {:else if tag.reward.kind === "free_reroll"}
      <label class="field">
        <span class="field-label">{t("cr.tag.freeRerolls1To5")}</span>
        <input type="number" min="1" max="5" step="1" value={tag.reward.count} oninput={(e) => { if (tag.reward.kind === "free_reroll") { tag.reward.count = Number(e.currentTarget.value); touch(); } }} />
      </label>
    {:else if tag.reward.kind === "create"}
      <label class="field">
        <span class="field-label">{t("cr.consumable.set")}</span>
        <select
          value={tag.reward.set}
          onchange={(e) => {
            if (tag.reward.kind !== "create") return;
            tag.reward.set = e.currentTarget.value;
            tag.reward.item = null;
            touch();
          }}
        >
          {#each CREATE_SETS as set (set)}
            <option value={set}>{setLabel(set)}</option>
          {/each}
          {#each mod.consumable_types as type (type.key)}
            <option value={type.key}>{type.name}</option>
          {/each}
        </select>
      </label>
      <ItemRefField
        label={t("cr.tag.specificCardOptional")}
        kind={tag.reward.set === "Joker" ? "joker" : "consumable"}
        {mod}
        value={tag.reward.item}
        allowEmpty
        emptyLabel={t("cr.tag.randomFromTheSet")}
        onchange={(next) => { if (tag.reward.kind === "create") { tag.reward.item = next; touch(); } }}
      />
      {#if !tag.reward.item}
        <label class="field">
          <span class="field-label">{t("cr.joker.rarity")}</span>
          <select
            value={tag.reward.rarity === undefined ? "" : String(tag.reward.rarity)}
            onchange={(e) => {
              if (tag.reward.kind !== "create") return;
              const raw = e.currentTarget.value;
              if (!raw) delete tag.reward.rarity;
              else if (raw === "1" || raw === "2" || raw === "3" || raw === "4") tag.reward.rarity = Number(raw) as 1 | 2 | 3 | 4;
              else tag.reward.rarity = raw;
              touch();
            }}
          >
            <option value="">{t("cr.tag.any")}</option>
            {#each RARITIES as rarity (rarity.id)}
              <option value={String(rarity.id)}>{rarityName(rarity.id, rarity.label)}</option>
            {/each}
            {#each mod.rarities as rarity (rarity.key)}
              <option value={rarity.key}>{rarity.name}</option>
            {/each}
          </select>
        </label>
      {/if}
    {/if}
  </section>

  <DescriptionField
    auto={tag.description_auto}
    {lines}
    description={tag.description}
    error={err("description")}
    emptyHint={t("cr.tag.theRewardLineShowsUp")}
    onauto={(on) => {
      tag.description_auto = on;
      if (on) tag.description = describeTag(tag, mod);
      ondirty();
    }}
    ontext={(next) => { tag.description = next; ondirty(); }}
  />
</EditorFrame>

<style>
  .section-card,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field {
    gap: 5px;
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .field-error {
    color: var(--red-text);
    font-size: 0.78rem;
    font-weight: 700;
  }

  @media (max-width: 720px) {
    .grid {
      grid-template-columns: 1fr;
    }
  }
</style>
