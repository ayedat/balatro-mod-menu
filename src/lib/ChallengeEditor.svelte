<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel, tl } from "./creatorLabels";
  import ChallengeCard from "./ChallengeCard.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import ItemRefField from "./ItemRefField.svelte";
  import ItemRefList from "./ItemRefList.svelte";
  import SuitRankPicker from "./SuitRankPicker.svelte";
  import { CHALLENGE_RULES, type FieldError } from "./creator";
  import type { Challenge, ChallengeEdition, ChallengeModifiers, CreatorMod } from "./types";

  interface Props {
    mod: CreatorMod;
    index: number;
    challenge: Challenge;
    fieldError: FieldError | null;
    ondirty: () => void;
    onremove: () => void;
    onback: () => void;
  }

  let { mod, index, challenge, fieldError, ondirty, onremove, onback }: Props = $props();

  const editions: { id: ChallengeEdition; label: string }[] = [
    { id: "foil", label: "Foil" },
    { id: "holo", label: "Holographic" },
    { id: "polychrome", label: "Polychrome" },
    { id: "negative", label: "Negative" },
  ];

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    const field = `challenges[${index}].${suffix}`;
    return fieldError.field === field || fieldError.field.startsWith(`${field}.`) || fieldError.field.startsWith(`${field}[`) ? fieldError.message : null;
  }

  function setMod(key: keyof ChallengeModifiers, raw: string) {
    const trimmed = raw.trim();
    challenge.modifiers[key] = trimmed === "" || !Number.isFinite(Number(trimmed)) ? null : Number(trimmed);
    ondirty();
  }

  function toggleRule(id: string, on: boolean) {
    challenge.rules = on ? [...challenge.rules.filter((rule) => rule.id !== id), { id }] : challenge.rules.filter((rule) => rule.id !== id);
    ondirty();
  }
</script>

<EditorFrame title={challenge.name || t("cr.kind.challenge")} backLabel={t("cr.creatorMod.challenges")} {onback} {onremove}>
  {#snippet preview()}
    <ChallengeCard {challenge} {mod} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={challenge.name} oninput={(e) => { challenge.name = e.currentTarget.value; ondirty(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input value={challenge.key} spellcheck="false" autocapitalize="off" oninput={(e) => { challenge.key = e.currentTarget.value.toLowerCase(); ondirty(); }} />
        <span class="hint">{t("cr.challenge.challengesHaveNoArtSo")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
    </div>
    <ItemRefField label={t("cr.challenge.deck")} kind="deck" {mod} value={challenge.deck} onchange={(next) => { if (next) { challenge.deck = next; ondirty(); } }} />
    {#if err("deck")}<span class="field-error" role="alert">{err("deck")}</span>{/if}
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.challenge.rules")}</h3>
    <p class="hint">{t("cr.challenge.theseAreTheOnOff")}</p>
    {#if err("rules")}<p class="field-error" role="alert">{err("rules")}</p>{/if}
    <div class="rules">
      {#each CHALLENGE_RULES as rule (rule.id)}
        <label>
          <input type="checkbox" checked={challenge.rules.some((item) => item.id === rule.id)} onchange={(e) => toggleRule(rule.id, e.currentTarget.checked)} />
          <span>
            <strong>{listLabel("chRule", rule)}</strong>
            <span class="hint">{tl(`cr.chRule.${rule.id}.detail`, rule.detail)}</span>
          </span>
        </label>
      {/each}
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.challenge.startingNumbers")}</h3>
    <p class="hint">{t("cr.challenge.leaveABoxEmptyTo")}</p>
    <div class="grid">
      {#each [
        ["dollars", t("cr.action.dollars"), "0", "400"],
        ["hands", t("cr.voucherEffect.hands"), "0", "12"],
        ["discards", t("cr.voucherEffect.discards"), "0", "12"],
        ["hand_size", t("cr.voucherEffect.hand_size"), "1", "20"],
        ["joker_slots", t("cr.voucherEffect.joker_slots"), "0", "20"],
        ["consumable_slots", t("cr.voucherEffect.consumable_slots"), "0", "10"],
        ["reroll_cost", t("cr.challenge.rerollCost"), "0", "20"],
      ] as pair (pair[0])}
        <label class="field">
          <span class="field-label">{t("cr.common.labelRange", { label: pair[1], min: pair[2], max: pair[3] })}</span>
          <input
            type="number"
            min={pair[2]}
            max={pair[3]}
            step="1"
            placeholder={t("cr.challenge.deckDefault")}
            value={challenge.modifiers[pair[0] as keyof ChallengeModifiers] ?? ""}
            oninput={(e) => setMod(pair[0] as keyof ChallengeModifiers, e.currentTarget.value)}
          />
          {#if err(`modifiers.${pair[0]}`)}<span class="field-error" role="alert">{err(`modifiers.${pair[0]}`)}</span>{/if}
        </label>
      {/each}
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.challenge.startingCards")}</h3>
    {#each challenge.jokers as entry, i (i)}
      <div class="joker">
        <ItemRefField label={t("cr.challenge.joker")} kind="joker" {mod} value={entry.item} onchange={(next) => { if (next) { entry.item = next; ondirty(); } }} />
        <label class="check"><input type="checkbox" checked={entry.eternal} onchange={(e) => { entry.eternal = e.currentTarget.checked; ondirty(); }} /> {t("cr.challenge.eternal")}</label>
        <label class="field">
          <span class="field-label">{t("cr.action.edition")}</span>
          <select
            value={entry.edition ?? ""}
            onchange={(e) => {
              const raw = e.currentTarget.value;
              entry.edition = raw === "" ? null : (raw as ChallengeEdition);
              ondirty();
            }}
          >
            <option value="">{t("cr.challenge.none")}</option>
            {#each editions as edition (edition.id)}
              <option value={edition.id}>{listLabel("editionLook", edition)}</option>
            {/each}
          </select>
        </label>
        <button type="button" class="btn ghost sm" onclick={() => { challenge.jokers = challenge.jokers.filter((_, index) => index !== i); ondirty(); }}>{t("cr.blind.remove")}</button>
      </div>
    {/each}
    <ItemRefField
      label={t("cr.challenge.addJoker")}
      kind="joker"
      {mod}
      value={null}
      emptyLabel={t("cr.challenge.chooseAJoker")}
      onchange={(next) => {
        if (!next) return;
        challenge.jokers = [...challenge.jokers, { item: next, eternal: false, edition: null }];
        ondirty();
      }}
    />
    <ItemRefList label={t("cr.challenge.startingConsumables")} kind="consumable" {mod} items={challenge.consumables} onchange={(items) => { challenge.consumables = items; ondirty(); }} />
    <ItemRefList label={t("cr.challenge.startingVouchers")} kind="voucher" {mod} items={challenge.vouchers} onchange={(items) => { challenge.vouchers = items; ondirty(); }} />
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.challenge.banned")}</h3>
    <ItemRefList label={t("cr.challenge.jokers")} kind="joker" {mod} items={challenge.banned.jokers} onchange={(items) => { challenge.banned.jokers = items; ondirty(); }} />
    <ItemRefList label={t("cr.challenge.consumables")} kind="consumable" {mod} items={challenge.banned.consumables} onchange={(items) => { challenge.banned.consumables = items; ondirty(); }} />
    <ItemRefList label={t("cr.challenge.vouchers")} kind="voucher" {mod} items={challenge.banned.vouchers} onchange={(items) => { challenge.banned.vouchers = items; ondirty(); }} />
    <ItemRefList label={t("cr.challenge.tags")} kind="tag" {mod} items={challenge.banned.tags} onchange={(items) => { challenge.banned.tags = items; ondirty(); }} />
    <ItemRefList label={t("cr.challenge.blinds")} kind="blind" {mod} items={challenge.banned.blinds} onchange={(items) => { challenge.banned.blinds = items; ondirty(); }} />
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.challenge.deckLimits")}</h3>
    {#if err("suits") || err("ranks")}<p class="field-error" role="alert">{err("suits") || err("ranks")}</p>{/if}
    <SuitRankPicker
      suits={challenge.suits}
      ranks={challenge.ranks}
      modSuits={mod.suits}
      modRanks={mod.ranks}
      onsuit={(suits) => { challenge.suits = suits; ondirty(); }}
      onrank={(ranks) => { challenge.ranks = ranks; ondirty(); }}
    />
  </section>
</EditorFrame>

<style>
  .section-card,
  .field,
  .joker {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .field {
    gap: 5px;
  }

  .joker {
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--bg-2);
  }

  .grid,
  .rules {
    display: grid;
    gap: var(--space-3);
  }

  .grid {
    grid-template-columns: 1fr 1fr;
  }

  .rules label,
  .check {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    font-weight: 700;
  }

  .rules label span {
    display: flex;
    flex-direction: column;
    gap: 2px;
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
    font-weight: 600;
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
