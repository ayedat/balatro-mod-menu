<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel } from "./creatorLabels";
  import ArtEditor from "./ArtEditor.svelte";
  import DescriptionField from "./DescriptionField.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import ItemRefField from "./ItemRefField.svelte";
  import VoucherCard from "./VoucherCard.svelte";
  import { VOUCHER_EFFECT_KINDS, artSize, defaultVoucherEffect, describeVoucher, type FieldError } from "./creator";
  import type { CreatorMod, Voucher, VoucherEffect } from "./types";

  interface Props {
    mod: CreatorMod;
    modId: string;
    index: number;
    voucher: Voucher;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { mod, modId, index, voucher, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  const size = artSize("voucher");
  const lines = $derived(describeVoucher(voucher, mod));

  function err(suffix: string): string | null {
    if (!fieldError?.field.startsWith(`vouchers[${index}]`)) return null;
    return fieldError.field === `vouchers[${index}].${suffix}` || fieldError.field.startsWith(`vouchers[${index}].${suffix}`)
      ? fieldError.message
      : null;
  }

  function touch() {
    if (voucher.description_auto) voucher.description = describeVoucher(voucher, mod);
    ondirty();
  }

  function setKind(i: number, kind: VoucherEffect["kind"]) {
    voucher.effects[i] = defaultVoucherEffect(kind);
    touch();
  }

  function amountBounds(effect: Exclude<VoucherEffect, { kind: "shop_discount" }>): { min: number; max: number; label: string } {
    if (effect.kind === "dollars") return { min: -100, max: 200, label: t("cr.action.dollars") };
    if (effect.kind === "interest_cap") return { min: 0, max: 50, label: t("cr.voucherEffect.interest_cap") };
    if (effect.kind === "reroll_discount") return { min: 1, max: 5, label: t("cr.voucher.dollarsCheaper") };
    return { min: -2, max: 5, label: t("cr.effect.amount") };
  }
</script>

<EditorFrame title={voucher.name || t("cr.kind.voucher")} backLabel={t("cr.challenge.vouchers")} {onback} {onremove}>
  {#snippet preview()}
    <VoucherCard {voucher} {mod} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={voucher.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { voucher.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={voucher.key}
          spellcheck="false"
          autocapitalize="off"
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== voucher.key) onrename(voucher.key, next);
            voucher.key = next;
            ondirty();
          }}
        />
        <span class="hint">{t("cr.blind.uniqueAcrossThisModS")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.voucher.cost1To50")}</span>
        <input
          type="number"
          min="1"
          max="50"
          step="1"
          value={voucher.cost}
          oninput={(e) => {
            const n = Number(e.currentTarget.value);
            voucher.cost = Number.isFinite(n) ? n : 0;
            touch();
          }}
        />
        {#if err("cost")}<span class="field-error" role="alert">{err("cost")}</span>{/if}
      </label>
    </div>
    <ItemRefField
      label={t("cr.voucher.requires")}
      kind="voucher"
      {mod}
      value={voucher.requires}
      allowEmpty
      emptyLabel={t("cr.seal.nothing")}
      excludeKey={voucher.key}
      onchange={(next) => { voucher.requires = next; touch(); }}
    />
    {#if err("requires")}<span class="field-error" role="alert">{err("requires")}</span>{/if}
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.art")}</h3>
    <p class="hint">{t("cr.voucher.sameSizeAsAJoker", { px: size.px, py: size.py })}</p>
    <ArtEditor {modId} item={voucher} {artUrl} px={size.px} py={size.py} {onart} {ondirty} {onsave} />
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.enhancement.effects")}</h3>
    {#if err("effects")}<p class="field-error" role="alert">{err("effects")}</p>{/if}
    {#each voucher.effects as effect, i (i)}
      <div class="effect">
        <label class="field">
          <span class="field-label">{t("cr.rule.effect")}</span>
          <select value={effect.kind} onchange={(e) => setKind(i, e.currentTarget.value as VoucherEffect["kind"])}>
            {#each VOUCHER_EFFECT_KINDS as kind (kind.id)}
              <option value={kind.id}>{listLabel("voucherEffect", kind)}</option>
            {/each}
          </select>
        </label>
        {#if effect.kind === "shop_discount"}
          <label class="field">
            <span class="field-label">{t("cr.voucher.percentOff1To90")}</span>
            <input type="number" min="1" max="90" step="1" value={effect.percent} oninput={(e) => { effect.percent = Number(e.currentTarget.value); touch(); }} />
          </label>
        {:else}
          {@const bounds = amountBounds(effect)}
          <label class="field">
            <span class="field-label">{t("cr.common.labelRange", { label: bounds.label, min: bounds.min, max: bounds.max })}</span>
            <input type="number" min={bounds.min} max={bounds.max} step="1" value={effect.amount} oninput={(e) => { effect.amount = Number(e.currentTarget.value); touch(); }} />
          </label>
        {/if}
        <button type="button" class="btn ghost sm" onclick={() => { voucher.effects = voucher.effects.filter((_, index) => index !== i); touch(); }}>{t("cr.blind.remove")}</button>
      </div>
    {/each}
    <button type="button" class="btn ghost sm" onclick={() => { voucher.effects = [...voucher.effects, defaultVoucherEffect("hand_size")]; touch(); }}>{t("cr.effect.addEffect")}</button>
  </section>

  <DescriptionField
    auto={voucher.description_auto}
    {lines}
    description={voucher.description}
    error={err("description")}
    emptyHint={t("cr.joker.addAnEffectAndThe")}
    onauto={(on) => {
      voucher.description_auto = on;
      if (on) voucher.description = describeVoucher(voucher, mod);
      ondirty();
    }}
    ontext={(next) => { voucher.description = next; ondirty(); }}
  />
</EditorFrame>

<style>
  .section-card,
  .field,
  .effect {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field {
    gap: 5px;
  }

  .effect {
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--bg-2);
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
