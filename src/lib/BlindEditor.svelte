<script lang="ts">
  import ArtEditor from "./ArtEditor.svelte";
  import BlindCard from "./BlindCard.svelte";
  import DescriptionField from "./DescriptionField.svelte";
  import EditorFrame from "./EditorFrame.svelte";
  import { BLIND_DEBUFF_KINDS, POKER_HANDS, RANKS, SUITS, artSize, cssHex, defaultDebuff, describeBlind, rankShort, type FieldError } from "./creator";
  import type { Blind, BlindDebuff, PokerHand, SuitName } from "./types";

  interface Props {
    modId: string;
    index: number;
    blind: Blind;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { modId, index, blind, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  const size = artSize("blind");
  const lines = $derived(describeBlind(blind));

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `blinds[${index}].${suffix}` || fieldError.field.startsWith(`blinds[${index}].${suffix}`) ? fieldError.message : null;
  }

  function touch() {
    if (blind.description_auto) blind.description = describeBlind(blind);
    ondirty();
  }

  function setHex(raw: string) {
    blind.colour = raw.replace(/^#/, "").replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
    touch();
  }

  function patchDebuff(i: number, next: BlindDebuff) {
    blind.debuffs = blind.debuffs.map((item, index) => (index === i ? next : item));
    touch();
  }

  function toggleRank(i: number, debuff: Extract<BlindDebuff, { kind: "ranks" }>, rank: number) {
    const has = debuff.ranks.includes(rank);
    if (has && debuff.ranks.length === 1) return;
    const ranks = has ? debuff.ranks.filter((item) => item !== rank) : [...debuff.ranks, rank].sort((a, b) => a - b);
    patchDebuff(i, { kind: "ranks", ranks });
  }

  function toggleHand(i: number, debuff: Extract<BlindDebuff, { kind: "hand_types" }>, hand: PokerHand) {
    const has = debuff.hands.includes(hand);
    if (has && debuff.hands.length === 1) return;
    const hands = has ? debuff.hands.filter((item) => item !== hand) : [...debuff.hands, hand];
    patchDebuff(i, { ...debuff, hands });
  }
</script>

<EditorFrame title={blind.name || "Blind"} backLabel="Blinds" {onback} {onremove}>
  {#snippet preview()}
    <BlindCard {blind} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">Basics</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">Name</span>
        <input value={blind.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { blind.name = e.currentTarget.value; touch(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Key</span>
        <input
          value={blind.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== blind.key) onrename(blind.key, next);
            blind.key = next;
            ondirty();
          }}
        />
        <span class="hint">Unique across this mod's items.</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Chip multiplier (1 to 10)</span>
        <input type="number" min="1" max="10" step="1" value={blind.chips_mult} oninput={(e) => { blind.chips_mult = Math.round(Number(e.currentTarget.value) || 0); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">Reward (0 to 20)</span>
        <input type="number" min="0" max="20" step="1" value={blind.dollars} oninput={(e) => { blind.dollars = Math.round(Number(e.currentTarget.value) || 0); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">Minimum ante</span>
        <input type="number" min="1" max="16" step="1" value={blind.boss.min_ante} oninput={(e) => { blind.boss.min_ante = Math.round(Number(e.currentTarget.value) || 1); touch(); }} />
      </label>
      <label class="field">
        <span class="field-label">Maximum ante</span>
        <input
          type="number"
          min="1"
          max="16"
          step="1"
          placeholder="No max"
          value={blind.boss.max_ante ?? ""}
          oninput={(e) => {
            const raw = e.currentTarget.value.trim();
            blind.boss.max_ante = raw === "" ? null : Math.round(Number(raw) || 0);
            touch();
          }}
        />
      </label>
      <label class="field">
        <span class="field-label">Colour</span>
        <span class="hex">
          <input type="color" aria-label="Blind colour" value={cssHex(blind.colour, "C46A2B")} oninput={(e) => setHex(e.currentTarget.value)} />
          <input value={blind.colour} maxlength="6" spellcheck="false" aria-label="Blind colour hex" oninput={(e) => setHex(e.currentTarget.value)} />
        </span>
      </label>
      <label class="check">
        <input type="checkbox" checked={blind.boss.showdown} onchange={(e) => { blind.boss.showdown = e.currentTarget.checked; touch(); }} />
        Showdown boss
      </label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">Art</h3>
    <p class="hint">One {size.px}×{size.py} frame. The installed mod repeats it into the blind animation.</p>
    <ArtEditor {modId} item={blind} {artUrl} px={size.px} py={size.py} {onart} {ondirty} {onsave} />
  </section>

  <section class="section-card">
    <h3 class="section-title">Debuffs</h3>
    {#if err("debuffs")}<p class="field-error" role="alert">{err("debuffs")}</p>{/if}
    {#each blind.debuffs as debuff, i (i)}
      <div class="debuff">
        <div class="row">
          <select
            aria-label="Debuff"
            value={debuff.kind}
            onchange={(e) => patchDebuff(i, defaultDebuff(e.currentTarget.value as BlindDebuff["kind"]))}
          >
            {#each BLIND_DEBUFF_KINDS as kind (kind.id)}
              <option value={kind.id}>{kind.label}</option>
            {/each}
          </select>
          <button type="button" class="btn danger sm" onclick={() => { blind.debuffs = blind.debuffs.filter((_, index) => index !== i); touch(); }}>Remove</button>
        </div>
        {#if debuff.kind === "suit"}
          <select aria-label="Suit" value={debuff.suit} onchange={(e) => patchDebuff(i, { kind: "suit", suit: e.currentTarget.value as SuitName })}>
            {#each SUITS as suit (suit)}
              <option value={suit}>{suit}</option>
            {/each}
          </select>
        {:else if debuff.kind === "ranks"}
          <div class="checks">
            {#each RANKS as rank (rank)}
              <label><input type="checkbox" checked={debuff.ranks.includes(rank)} onchange={() => toggleRank(i, debuff, rank)} /> {rankShort(rank)}</label>
            {/each}
          </div>
        {:else if debuff.kind === "hand_types"}
          <select aria-label="Hand mode" value={debuff.mode} onchange={(e) => patchDebuff(i, { ...debuff, mode: e.currentTarget.value === "only" ? "only" : "banned" })}>
            <option value="banned">These hands don't score</option>
            <option value="only">Only these hands score</option>
          </select>
          <div class="checks">
            {#each POKER_HANDS as hand (hand)}
              <label><input type="checkbox" checked={debuff.hands.includes(hand)} onchange={() => toggleHand(i, debuff, hand)} /> {hand}</label>
            {/each}
          </div>
        {:else if debuff.kind === "max_cards" || debuff.kind === "min_cards"}
          <label class="field">
            <span class="field-label">Cards (1 to 5)</span>
            <input type="number" min="1" max="5" step="1" value={debuff.n} oninput={(e) => patchDebuff(i, { ...debuff, n: Math.round(Number(e.currentTarget.value) || 1) })} />
          </label>
        {:else if debuff.kind === "hand_size"}
          <label class="field">
            <span class="field-label">Change (-1 to -3)</span>
            <input type="number" min="-3" max="-1" step="1" value={debuff.delta} oninput={(e) => patchDebuff(i, { kind: "hand_size", delta: Math.round(Number(e.currentTarget.value) || -1) })} />
          </label>
        {:else if debuff.kind === "lose_dollars_per_card"}
          <label class="field">
            <span class="field-label">Dollars per card (1 to 20)</span>
            <input type="number" min="1" max="20" step="1" value={debuff.amount} oninput={(e) => patchDebuff(i, { kind: "lose_dollars_per_card", amount: Math.round(Number(e.currentTarget.value) || 1) })} />
          </label>
        {/if}
      </div>
    {/each}
    <button type="button" class="btn ghost sm" onclick={() => { blind.debuffs = [...blind.debuffs, defaultDebuff("suit")]; touch(); }}>Add debuff</button>
  </section>

  <DescriptionField
    auto={blind.description_auto}
    {lines}
    description={blind.description}
    error={err("description")}
    emptyHint="Add a debuff and the description will show up here."
    onauto={(on) => {
      blind.description_auto = on;
      if (on) blind.description = describeBlind(blind);
      ondirty();
    }}
    ontext={(next) => { blind.description = next; ondirty(); }}
  />
</EditorFrame>

<style>
  .section-card,
  .field,
  .debuff {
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

  .hex,
  .row,
  .checks {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .hex input[type="color"] {
    width: 42px;
    height: 36px;
    padding: 2px;
    flex: none;
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .hex input:not([type="color"]) {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono);
    text-transform: uppercase;
  }

  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
  }

  .checks label {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 0.82rem;
  }

  .debuff {
    padding: var(--space-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    background: var(--bg-2);
  }
</style>
