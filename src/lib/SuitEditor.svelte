<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { api, errText } from "./api";
  import { cssHex, renderJokerArt, stripDataUrl, type FieldError } from "./creator";
  import EditorFrame from "./EditorFrame.svelte";
  import SuitCard from "./SuitCard.svelte";
  import { app } from "./state.svelte";
  import type { CustomSuit, PoolMode } from "./types";

  interface Props {
    modId: string;
    index: number;
    suit: CustomSuit;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string | null) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { modId, index, suit, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  let iconError = $state<string | null>(null);
  let busy = $state(false);

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `suits[${index}].${suffix}` || fieldError.field.startsWith(`suits[${index}].${suffix}`) ? fieldError.message : null;
  }

  function setHex(which: "lc_colour" | "hc_colour", value: string) {
    suit[which] = value.replace(/^#/, "").replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
    ondirty();
  }

  async function onIcon(file: File | undefined) {
    if (!file) return;
    const ok = ["image/png", "image/jpeg", "image/gif", "image/webp"];
    if (file.type && !ok.includes(file.type)) {
      app.toast("Upload a png, jpg, gif, or webp.", "err");
      return;
    }
    const url = URL.createObjectURL(file);
    busy = true;
    try {
      const img = new Image();
      await new Promise<void>((resolve, reject) => {
        img.onload = () => resolve();
        img.onerror = () => reject(new Error(t("cr.toast.couldntReadImage")));
        img.src = url;
      });
      const png1 = renderJokerArt(18, 18, img, img.naturalWidth, img.naturalHeight, { bg: "111111", fg: "ffffff", glyph: suit.glyph || "★" });
      const png2 = renderJokerArt(36, 36, img, img.naturalWidth, img.naturalHeight, { bg: "111111", fg: "ffffff", glyph: suit.glyph || "★" });
      onart(png2);
      const saved = await onsave();
      if (!saved) return;
      await api.creatorSetArt(modId, suit.key, stripDataUrl(png1), stripDataUrl(png2));
      suit.has_icon = true;
      iconError = null;
      ondirty();
    } catch (e) {
      iconError = errText(e);
      app.toastError(e, t("cr.toast.couldntSaveIcon"));
    } finally {
      busy = false;
      URL.revokeObjectURL(url);
    }
  }

  function clearIcon() {
    suit.has_icon = false;
    onart(null);
    ondirty();
  }
</script>

<EditorFrame title={suit.name || t("cr.kind.suit")} backLabel={t("cr.creatorMod.suitsRanks")} {onback} {onremove}>
  {#snippet preview()}
    <SuitCard {suit} iconUrl={suit.has_icon ? artUrl : null} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <p class="hint">{t("cr.suit.theModDrawsTheCard")}</p>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={suit.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { suit.name = e.currentTarget.value; ondirty(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={suit.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== suit.key) onrename(suit.key, next);
            suit.key = next;
            ondirty();
          }}
        />
        <span class="hint">{t("cr.suit.uniqueAcrossThisModS")}</span>
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.art.glyph")}</span>
        <input value={suit.glyph} maxlength="8" aria-invalid={err("glyph") ? true : undefined} oninput={(e) => { suit.glyph = e.currentTarget.value; ondirty(); }} />
        {#if err("glyph")}<span class="field-error" role="alert">{err("glyph")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.rank.inThePool")}</span>
        <select value={suit.in_pool} onchange={(e) => { suit.in_pool = e.currentTarget.value as PoolMode; ondirty(); }}>
          <option value="always">{t("cr.rank.always")}</option>
          <option value="deck_only">{t("cr.rank.onlyWhenADeckOr")}</option>
        </select>
      </label>
      <label class="field">
        <span class="field-label">{t("cr.suit.lowContrast")}</span>
        <span class="hex">
          <input type="color" aria-label={t("cr.suit.lowContrastColour")} value={cssHex(suit.lc_colour, "C4A035")} oninput={(e) => setHex("lc_colour", e.currentTarget.value)} />
          <input value={suit.lc_colour} maxlength="6" spellcheck="false" aria-label={t("cr.suit.lowContrastHex")} oninput={(e) => setHex("lc_colour", e.currentTarget.value)} />
        </span>
        {#if err("lc_colour")}<span class="field-error" role="alert">{err("lc_colour")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.suit.highContrast")}</span>
        <span class="hex">
          <input type="color" aria-label={t("cr.suit.highContrastColour")} value={cssHex(suit.hc_colour, "FFE08A")} oninput={(e) => setHex("hc_colour", e.currentTarget.value)} />
          <input value={suit.hc_colour} maxlength="6" spellcheck="false" aria-label={t("cr.suit.highContrastHex")} oninput={(e) => setHex("hc_colour", e.currentTarget.value)} />
        </span>
        {#if err("hc_colour")}<span class="field-error" role="alert">{err("hc_colour")}</span>{/if}
      </label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.suit.icon")}</h3>
    <p class="hint">{t("cr.suit.optional1818ImageLeave")}</p>
    {#if suit.has_icon && artUrl}
      <img class="icon" src={artUrl} alt={t("cr.suit.uploadedSuitIcon")} width="36" height="36" />
    {/if}
    <label class="field">
      <span class="field-label">{t("cr.art.upload")}</span>
      <input
        type="file"
        accept="image/png,image/jpeg,image/gif,image/webp"
        disabled={busy}
        onchange={(e) => {
          const file = e.currentTarget.files?.[0];
          e.currentTarget.value = "";
          void onIcon(file);
        }}
      />
    </label>
    {#if suit.has_icon}
      <button type="button" class="btn ghost sm" onclick={clearIcon}>{t("cr.suit.useTheGeneratedIcon")}</button>
    {/if}
    {#if iconError}<p class="field-error" role="alert">{iconError}</p>{/if}
  </section>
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

  .hex {
    display: flex;
    gap: 8px;
    align-items: center;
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

  .icon {
    width: 36px;
    height: 36px;
    image-rendering: pixelated;
    background: #111;
    border-radius: 4px;
  }
</style>
