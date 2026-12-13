<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { onMount, untrack } from "svelte";
  import { api, errText } from "./api";
  import { cssHex, renderJokerArt, stripDataUrl } from "./creator";
  import { app } from "./state.svelte";
  interface ArtTarget {
    key: string;
    placeholder: { bg: string; fg: string; glyph: string };
    has_art: boolean;
  }

  interface Props {
    modId: string;
    item: ArtTarget;
    artUrl: string | null;
    px?: number;
    py?: number;
    onart: (url: string) => void;
    ondirty: () => void;
    /** Writes the project first. Art is stored by key on the saved mod, so a new or renamed item has to be in that file before the upload. */
    onsave: () => Promise<boolean>;
  }

  let { modId, item, artUrl, px = 71, py = 95, onart, ondirty, onsave }: Props = $props();

  let mode = $state<"upload" | "placeholder">(untrack(() => (item.has_art ? "upload" : "placeholder")));
  let bg = $state(untrack(() => item.placeholder.bg));
  let fg = $state(untrack(() => item.placeholder.fg));
  let glyph = $state(untrack(() => item.placeholder.glyph));
  let source = $state<HTMLImageElement | null>(null);
  let sourceW = $state(0);
  let sourceH = $state(0);
  let saving = $state(false);
  let artError = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function colors() {
    return { bg, fg, glyph: glyph.trim() || "?" };
  }

  function drawn(width: number, height: number): string {
    const useImage = mode === "upload" && source !== null && sourceW > 0 && sourceH > 0;
    return renderJokerArt(width, height, useImage ? source : null, useImage ? sourceW : 0, useImage ? sourceH : 0, colors());
  }

  function preview() {
    try {
      onart(drawn(px * 2, py * 2));
      artError = null;
    } catch (e) {
      artError = errText(e);
    }
  }

  async function persist() {
    if (timer) {
      clearTimeout(timer);
      timer = undefined;
    }
    if (mode === "upload" && !source) return;
    saving = true;
    try {
      const png1 = drawn(px, py);
      const png2 = drawn(px * 2, py * 2);
      onart(png2);
      item.placeholder = colors();
      const saved = await onsave();
      if (!saved) return;
      await api.creatorSetArt(modId, item.key, stripDataUrl(png1), stripDataUrl(png2));
      item.has_art = true;
      artError = null;
      ondirty();
    } catch (e) {
      artError = errText(e);
      app.toastError(e, t("cr.toast.couldntSaveArt"));
    } finally {
      saving = false;
    }
  }

  function schedule() {
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      void persist();
    }, 400);
  }

  function touchPlaceholder() {
    item.placeholder = colors();
    if (mode !== "placeholder") return;
    preview();
    schedule();
  }

  function setHex(which: "bg" | "fg", value: string) {
    const next = value.replace(/^#/, "").replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
    if (which === "bg") bg = next;
    else fg = next;
    touchPlaceholder();
  }

  function choosePlaceholder() {
    mode = "placeholder";
    source = null;
    sourceW = 0;
    sourceH = 0;
    item.placeholder = colors();
    preview();
    void persist();
  }

  async function onFile(file: File | undefined) {
    if (!file) return;
    const ok = ["image/png", "image/jpeg", "image/gif", "image/webp"];
    if (file.type && !ok.includes(file.type)) {
      app.toast("Upload a png, jpg, gif, or webp.", "err");
      return;
    }
    const url = URL.createObjectURL(file);
    try {
      const img = new Image();
      await new Promise<void>((resolve, reject) => {
        img.onload = () => resolve();
        img.onerror = () => reject(new Error(t("cr.toast.couldntReadImage")));
        img.src = url;
      });
      mode = "upload";
      source = img;
      sourceW = img.naturalWidth;
      sourceH = img.naturalHeight;
      preview();
      await persist();
    } catch (e) {
      artError = errText(e);
      app.toastError(e, t("cr.toast.couldntReadImage"));
    } finally {
      URL.revokeObjectURL(url);
    }
  }

  onMount(() => {
    if (!item.has_art) {
      mode = "placeholder";
      preview();
      void persist();
    }
    return () => {
      if (!timer) return;
      clearTimeout(timer);
      timer = undefined;
      if (mode === "upload" && !source) return;
      try {
        const png1 = drawn(px, py);
        const png2 = drawn(px * 2, py * 2);
        item.placeholder = colors();
        void (async () => {
          const saved = await onsave();
          if (!saved) return;
          item.has_art = true;
          await api.creatorSetArt(modId, item.key, stripDataUrl(png1), stripDataUrl(png2));
        })();
      } catch {
        // The debounced save didn't land; the next edit will try again.
      }
    };
  });
</script>

<div class="art-editor">
  <div class="modes" role="radiogroup" aria-label={t("cr.art.artSource")}>
    <label class="mode">
      <input type="radio" name="art-{item.key}" value="upload" checked={mode === "upload"} onchange={() => (mode = "upload")} />
      {t("cr.art.upload")}
    </label>
    <label class="mode">
      <input
        type="radio"
        name="art-{item.key}"
        value="placeholder"
        checked={mode === "placeholder"}
        onchange={choosePlaceholder}
      />
      {t("cr.art.placeholder")}
    </label>
  </div>

  <div class="preview" style:width={px === py ? "96px" : "142px"} style:aspect-ratio="{px} / {py}" style:background={cssHex(bg)} style:color={cssHex(fg)}>
    {#if artUrl}
      <img src={artUrl} alt={t("cr.art.artPreview")} />
    {:else}
      <span>{glyph.trim() || "?"}</span>
    {/if}
  </div>

  {#if mode === "upload"}
    <label class="field">
      <span class="field-label">{t("cr.art.imageFile")}</span>
      <input
        type="file"
        accept="image/png,image/jpeg,image/gif,image/webp"
        onchange={(e) => {
          const file = e.currentTarget.files?.[0];
          e.currentTarget.value = "";
          void onFile(file);
        }}
      />
      <span class="hint">{t("cr.art.fileHint", { px, py, px2: px * 2, py2: py * 2 })}</span>
    </label>
  {:else}
    <div class="swatches">
      <label class="field">
        <span class="field-label">{t("cr.art.background")}</span>
        <span class="hex">
          <input type="color" aria-label={t("cr.art.backgroundColour")} value={cssHex(bg)} oninput={(e) => setHex("bg", e.currentTarget.value)} />
          <input
            value={bg}
            maxlength="6"
            spellcheck="false"
            autocapitalize="characters"
            aria-label={t("cr.art.backgroundHex")}
            oninput={(e) => setHex("bg", e.currentTarget.value)}
          />
        </span>
      </label>
      <label class="field">
        <span class="field-label">{t("cr.art.foreground")}</span>
        <span class="hex">
          <input type="color" aria-label={t("cr.art.foregroundColour")} value={cssHex(fg)} oninput={(e) => setHex("fg", e.currentTarget.value)} />
          <input
            value={fg}
            maxlength="6"
            spellcheck="false"
            autocapitalize="characters"
            aria-label={t("cr.art.foregroundHex")}
            oninput={(e) => setHex("fg", e.currentTarget.value)}
          />
        </span>
      </label>
      <label class="field">
        <span class="field-label">{t("cr.art.glyph")}</span>
        <input
          value={glyph}
          maxlength="8"
          aria-label={t("cr.art.placeholderGlyph")}
          oninput={(e) => {
            glyph = e.currentTarget.value;
            touchPlaceholder();
          }}
        />
      </label>
    </div>
  {/if}

  {#if saving}
    <p class="hint" role="status">{t("cr.art.savingArt")}</p>
  {/if}
  {#if artError}
    <p class="field-error" role="alert">{artError}</p>
  {/if}
</div>

<style>
  .art-editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .modes {
    display: flex;
    gap: var(--space-3);
  }

  .mode {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-weight: 700;
  }

  .preview {
    border-radius: 10px;
    border: 1px solid var(--line-hi);
    display: grid;
    place-items: center;
    overflow: hidden;
    font-size: 2.6rem;
    font-weight: 800;
  }

  .preview img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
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
    margin: 0;
    color: var(--red-text);
    font-size: 0.8rem;
    font-weight: 700;
  }

  .swatches {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: var(--space-3);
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
</style>
