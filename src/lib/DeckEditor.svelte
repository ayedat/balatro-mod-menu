<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import ArtEditor from "./ArtEditor.svelte";
  import DeckCard from "./DeckCard.svelte";
  import DescriptionField from "./DescriptionField.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import ItemRefField from "./ItemRefField.svelte";
  import ItemRefList from "./ItemRefList.svelte";
  import SuitRankPicker from "./SuitRankPicker.svelte";
  import { artSize, describeDeck, type FieldError } from "./creator";
  import type { CreatorMod, Deck } from "./types";

  interface Props {
    mod: CreatorMod;
    modId: string;
    index: number;
    deck: Deck;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { mod, modId, index, deck, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();

  const size = artSize("deck");

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `decks[${index}].${suffix}` ? fieldError.message : null;
  }

  const lines = $derived(describeDeck(deck, mod));

  function touch() {
    if (deck.description_auto) deck.description = describeDeck(deck, mod);
    ondirty();
  }

  function setNum(key: "dollars" | "hands" | "discards" | "hand_size" | "joker_slots" | "consumable_slots", raw: string) {
    const n = Number(raw);
    deck.start[key] = raw.trim() === "" || !Number.isFinite(n) ? 0 : n;
    touch();
  }
</script>

<EditorFrame title={deck.name || t("cr.kind.deck")} backLabel={t("cr.creatorMod.decks")} {onback} {onremove}>
  {#snippet preview()}
    <DeckCard {deck} {mod} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={deck.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { deck.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={deck.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== deck.key) onrename(deck.key, next);
            deck.key = next;
            ondirty();
          }}
        />
        <span class="hint">{t("cr.blind.uniqueAcrossThisModS")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.art")}</h3>
    <p class="hint">{t("cr.deck.cardBackPxPy", { px: size.px, py: size.py })}</p>
    <ArtEditor {modId} item={deck} {artUrl} px={size.px} py={size.py} {onart} {ondirty} {onsave} />
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.deck.startingTweaks")}</h3>
    <p class="hint">{t("cr.deck.theseAreAddedToA")}</p>
    {#if err("start")}<p class="field-error" role="alert">{err("start")}</p>{/if}
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.deck.extraDollars10To100")}</span>
        <input type="number" min="-10" max="100" step="1" value={deck.start.dollars} aria-invalid={err("start.dollars") ? true : undefined} oninput={(e) => setNum("dollars", e.currentTarget.value)} />
        {#if err("start.dollars")}<span class="field-error" role="alert">{err("start.dollars")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.deck.hands3To5")}</span>
        <input type="number" min="-3" max="5" step="1" value={deck.start.hands} oninput={(e) => setNum("hands", e.currentTarget.value)} />
        {#if err("start.hands")}<span class="field-error" role="alert">{err("start.hands")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.deck.discards3To5")}</span>
        <input type="number" min="-3" max="5" step="1" value={deck.start.discards} oninput={(e) => setNum("discards", e.currentTarget.value)} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.deck.handSize3To5")}</span>
        <input type="number" min="-3" max="5" step="1" value={deck.start.hand_size} oninput={(e) => setNum("hand_size", e.currentTarget.value)} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.deck.jokerSlots2To5")}</span>
        <input type="number" min="-2" max="5" step="1" value={deck.start.joker_slots} oninput={(e) => setNum("joker_slots", e.currentTarget.value)} />
      </label>
      <label class="field">
        <span class="field-label">{t("cr.deck.consumableSlots2To5")}</span>
        <input type="number" min="-2" max="5" step="1" value={deck.start.consumable_slots} oninput={(e) => setNum("consumable_slots", e.currentTarget.value)} />
      </label>
      <ItemRefField
        label={t("cr.deck.everyStartingCard")}
        kind="enhancement"
        {mod}
        value={deck.start.enhancement}
        allowEmpty
        emptyLabel={t("cr.deck.unchanged")}
        onchange={(value) => {
          deck.start.enhancement = value;
          touch();
        }}
      />
    </div>
    <SuitRankPicker
      suits={deck.start.suits}
      ranks={deck.start.ranks}
      modSuits={mod.suits}
      modRanks={mod.ranks}
      onsuit={(suits) => { deck.start.suits = suits; touch(); }}
      onrank={(ranks) => { deck.start.ranks = ranks; touch(); }}
    />
    <ItemRefList label={t("cr.deck.startingJokers")} kind="joker" {mod} items={deck.start.jokers} onchange={(items) => { deck.start.jokers = items; touch(); }} />
    <ItemRefList label={t("cr.challenge.startingCards")} kind="consumable" {mod} items={deck.start.consumables} onchange={(items) => { deck.start.consumables = items; touch(); }} />
    <ItemRefList label={t("cr.challenge.startingVouchers")} kind="voucher" {mod} items={deck.start.vouchers} onchange={(items) => { deck.start.vouchers = items; touch(); }} />
  </section>

  <DescriptionField
    auto={deck.description_auto}
    {lines}
    description={deck.description}
    error={err("description")}
    emptyHint={t("cr.deck.addAStartingTweakAnd")}
    onauto={(on) => {
      deck.description_auto = on;
      if (on) deck.description = describeDeck(deck, mod);
      ondirty();
    }}
    ontext={(next) => { deck.description = next; ondirty(); }}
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
