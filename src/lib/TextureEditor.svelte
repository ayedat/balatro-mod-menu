<script lang="ts">
  import { api, errText } from "./api";
  import { renderJokerArt, stripDataUrl, type FieldError } from "./creator";
  import EditorFrame from "./EditorFrame.svelte";
  import TextureCard from "./TextureCard.svelte";
  import { app } from "./state.svelte";
  import type { AtlasInfo, TexturePatch } from "./types";

  interface Props {
    modId: string;
    index: number;
    patch: TexturePatch;
    artUrl: string | null;
    fieldError: FieldError | null;
    ondirty: () => void;
    onart: (url: string | null) => void;
    onsave: () => Promise<boolean>;
    onrename: (from: string, to: string) => void;
    onremove: () => void;
    onback: () => void;
  }

  let { modId, index, patch, artUrl, fieldError, ondirty, onart, onsave, onrename, onremove, onback }: Props = $props();
  let atlases = $state<AtlasInfo[]>([]);
  let atlasError = $state<string | null>(null);
  let sheet = $state<string | null>(null);
  let sheetError = $state<string | null>(null);
  let busy = $state(false);

  const info = $derived(atlases.find((atlas) => atlas.key === patch.atlas) ?? null);
  const cols = $derived(info && info.cols > 0 ? Array.from({ length: info.cols }, (_, i) => i) : []);
  const rows = $derived(info && info.rows > 0 ? Array.from({ length: info.rows }, (_, i) => i) : []);
  const choices = $derived.by(() => {
    if (!patch.atlas || atlases.some((atlas) => atlas.key === patch.atlas)) return atlases;
    return [{ key: patch.atlas, path: `${patch.atlas}.png`, px: 0, py: 0, cols: 0, rows: 0 }, ...atlases];
  });

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `textures[${index}].${suffix}` || fieldError.field.startsWith(`textures[${index}].${suffix}`) ? fieldError.message : null;
  }

  $effect(() => {
    let cancelled = false;
    void api.creatorListAtlases().then((list) => {
      if (!cancelled) atlases = list;
    }).catch((e) => {
      if (!cancelled) atlasError = errText(e);
    });
    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    const key = patch.atlas;
    if (!key) {
      sheet = null;
      return;
    }
    let cancelled = false;
    sheetError = null;
    void api.creatorAtlasImage(key).then((url) => {
      if (!cancelled) sheet = url;
    }).catch((e) => {
      if (!cancelled) {
        sheet = null;
        sheetError = errText(e);
      }
    });
    return () => {
      cancelled = true;
    };
  });

  function pickCell(x: number, y: number) {
    patch.x = x;
    patch.y = y;
    ondirty();
  }

  async function onFile(file: File | undefined) {
    if (!file || !info || info.px < 1 || info.py < 1) return;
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
        img.onerror = () => reject(new Error("Couldn't read that image"));
        img.src = url;
      });
      const png1 = renderJokerArt(info.px, info.py, img, img.naturalWidth, img.naturalHeight, { bg: "111111", fg: "ffffff", glyph: "?" });
      const png2 = renderJokerArt(info.px * 2, info.py * 2, img, img.naturalWidth, img.naturalHeight, { bg: "111111", fg: "ffffff", glyph: "?" });
      onart(png2);
      const saved = await onsave();
      if (!saved) return;
      await api.creatorSetArt(modId, patch.key, stripDataUrl(png1), stripDataUrl(png2));
      patch.has_art = true;
      ondirty();
    } catch (e) {
      app.toastError(e, "Couldn't save that sprite");
    } finally {
      busy = false;
      URL.revokeObjectURL(url);
    }
  }
</script>

<EditorFrame title={patch.atlas || "Texture"} backLabel="Textures" {onback} {onremove}>
  {#snippet preview()}
    <TextureCard {patch} {artUrl} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">Atlas</h3>
    <p class="hint">Click a cell on your game's atlas, then upload a sprite at that cell's size. It is drawn over the original.</p>
    {#if atlasError}
      <p class="field-error" role="alert">{atlasError}</p>
    {:else}
      <label class="field">
        <span class="field-label">Atlas</span>
        <select
          value={patch.atlas}
          onchange={(e) => {
            patch.atlas = e.currentTarget.value;
            const next = atlases.find((atlas) => atlas.key === patch.atlas);
            if (next) {
              patch.x = Math.min(patch.x, Math.max(0, next.cols - 1));
              patch.y = Math.min(patch.y, Math.max(0, next.rows - 1));
            }
            ondirty();
          }}
        >
          {#each choices as atlas (atlas.key)}
            <option value={atlas.key}>{atlas.key}{atlas.px ? ` · ${atlas.px}×${atlas.py}` : ""}</option>
          {/each}
        </select>
        {#if err("atlas")}<span class="field-error" role="alert">{err("atlas")}</span>{/if}
      </label>
      <p class="hint">Cell {patch.x}, {patch.y}{info ? ` · upload ${info.px}×${info.py}` : ""}</p>
      {#if sheetError}
        <p class="field-error" role="alert">{sheetError}</p>
      {:else if sheet && info && info.cols > 0}
        <div class="sheet" style:aspect-ratio={`${info.px * info.cols} / ${info.py * info.rows}`}>
          <img class="base" src={sheet} alt="{patch.atlas} atlas" />
          {#if patch.has_art && artUrl}
            <img
              class="overlay"
              src={artUrl}
              alt=""
              style:left={`${(patch.x / info.cols) * 100}%`}
              style:top={`${(patch.y / info.rows) * 100}%`}
              style:width={`${100 / info.cols}%`}
              style:height={`${100 / info.rows}%`}
            />
          {/if}
          <div class="cells">
            {#each rows as y (y)}
              {#each cols as x (x)}
                <button
                  type="button"
                  class="cell"
                  class:on={patch.x === x && patch.y === y}
                  style:left={`${(x / info.cols) * 100}%`}
                  style:top={`${(y / info.rows) * 100}%`}
                  style:width={`${100 / info.cols}%`}
                  style:height={`${100 / info.rows}%`}
                  aria-label="Cell {x}, {y}"
                  aria-pressed={patch.x === x && patch.y === y}
                  onclick={() => pickCell(x, y)}
                ></button>
              {/each}
            {/each}
          </div>
        </div>
      {:else if !atlasError}
        <p class="hint">Loading the atlas…</p>
      {/if}
    {/if}
  </section>

  <section class="section-card">
    <h3 class="section-title">Replacement</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">Key</span>
        <input
          value={patch.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== patch.key) onrename(patch.key, next);
            patch.key = next;
            ondirty();
          }}
        />
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">Sprite</span>
        <input
          type="file"
          accept="image/png,image/jpeg,image/gif,image/webp"
          disabled={busy || !info || info.px < 1}
          onchange={(e) => {
            const file = e.currentTarget.files?.[0];
            e.currentTarget.value = "";
            void onFile(file);
          }}
        />
        <span class="hint">{info && info.px > 0 ? `Scaled to ${info.px}×${info.py}, and double that for the sharp copy.` : "The atlas has to load before an upload has a size."}</span>
      </label>
    </div>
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

  .sheet {
    position: relative;
    width: min(100%, 640px);
    background: #111;
    border-radius: 8px;
    overflow: hidden;
  }

  .base,
  .overlay {
    position: absolute;
    image-rendering: pixelated;
  }

  .base {
    inset: 0;
    width: 100%;
    height: 100%;
  }

  .overlay {
    pointer-events: none;
    z-index: 1;
  }

  .cells {
    position: absolute;
    inset: 0;
    z-index: 2;
  }

  .cell {
    position: absolute;
    padding: 0;
    border: 1px solid rgb(255 255 255 / 0.28);
    background: transparent;
    cursor: pointer;
  }

  .cell.on {
    border-color: #ffd56a;
    box-shadow: inset 0 0 0 2px #ffd56a;
  }
</style>
