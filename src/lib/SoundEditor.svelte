<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel } from "./creatorLabels";
  import { onDestroy } from "svelte";
  import { api, errText } from "./api";
  import { MUSIC_WHENS, VANILLA_SOUNDS, type FieldError } from "./creator";
  import EditorFrame from "./EditorFrame.svelte";
  import Icon from "./Icon.svelte";
  import SoundCard from "./SoundCard.svelte";
  import { app } from "./state.svelte";
  import type { MusicWhen, SoundAsset, SoundKind } from "./types";

  interface Props {
    modId: string;
    index: number;
    sound: SoundAsset;
    fieldError: FieldError | null;
    ondirty: () => void;
    onrename: (from: string, to: string) => void;
    onsave: () => Promise<boolean>;
    onremove: () => void;
    onback: () => void;
  }

  const MAX_BYTES = 20 * 1024 * 1024;

  let { modId, index, sound, fieldError, ondirty, onrename, onsave, onremove, onback }: Props = $props();
  let clip = $state<string | null>(null);
  let busy = $state(false);
  let soundError = $state<string | null>(null);
  let audio: HTMLAudioElement | null = null;

  function err(suffix: string): string | null {
    if (!fieldError) return null;
    return fieldError.field === `sounds[${index}].${suffix}` || fieldError.field.startsWith(`sounds[${index}].${suffix}`) ? fieldError.message : null;
  }

  $effect(() => {
    const id = modId;
    const key = sound.key;
    const has = sound.has_file;
    if (!has) {
      clip = null;
      return;
    }
    let cancelled = false;
    void api.creatorGetSound(id, key).then((url) => {
      if (!cancelled && url) clip = url;
    }).catch(() => {});
    return () => {
      cancelled = true;
    };
  });

  onDestroy(() => {
    audio?.pause();
  });

  function setKind(kind: SoundKind) {
    sound.kind = kind;
    if (kind === "music") {
      sound.replaces = null;
      sound.when = sound.when ?? "shop";
    } else {
      sound.when = null;
      sound.replaces = sound.replaces ?? "chips1";
    }
    ondirty();
  }

  function play() {
    if (!clip) return;
    audio?.pause();
    audio = new Audio(clip);
    audio.volume = Math.min(1, Math.max(0, sound.volume));
    audio.playbackRate = Math.min(2, Math.max(0.5, sound.pitch));
    void audio.play().catch((e) => app.toastError(e, t("cr.toast.couldntPlaySound")));
  }

  function extension(file: File): "ogg" | "wav" | null {
    const name = file.name.toLowerCase();
    if (name.endsWith(".ogg") || file.type === "audio/ogg") return "ogg";
    if (name.endsWith(".wav") || file.type === "audio/wav" || file.type === "audio/wave" || file.type === "audio/x-wav") return "wav";
    return null;
  }

  async function onFile(file: File | undefined) {
    if (!file) return;
    const ext = extension(file);
    if (!ext) {
      app.toast("Upload an .ogg or .wav file.", "err");
      return;
    }
    if (file.size > MAX_BYTES) {
      app.toast("That sound is larger than 20 MB.", "err");
      return;
    }
    busy = true;
    try {
      const data = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(String(reader.result ?? ""));
        reader.onerror = () => reject(new Error(t("cr.toast.couldntReadFile")));
        reader.readAsDataURL(file);
      });
      const saved = await onsave();
      if (!saved) return;
      await api.creatorSetSound(modId, sound.key, data, ext);
      sound.has_file = true;
      clip = data;
      soundError = null;
      ondirty();
    } catch (e) {
      soundError = errText(e);
      app.toastError(e, t("cr.toast.couldntSaveSound"));
    } finally {
      busy = false;
    }
  }
</script>

<EditorFrame title={sound.name || t("cr.kind.sound")} backLabel={t("cr.creatorMod.sounds")} {onback} {onremove}>
  {#snippet preview()}
    <SoundCard {sound} />
  {/snippet}

  <section class="section-card">
    <h3 class="section-title">{t("cr.blind.basics")}</h3>
    <div class="grid">
      <label class="field">
        <span class="field-label">{t("cr.blind.name")}</span>
        <input value={sound.name} aria-invalid={err("name") ? true : undefined} oninput={(e) => { sound.name = e.currentTarget.value; ondirty(); }} />
        {#if err("name")}<span class="field-error" role="alert">{err("name")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.blind.key")}</span>
        <input
          value={sound.key}
          spellcheck="false"
          autocapitalize="off"
          aria-invalid={err("key") ? true : undefined}
          oninput={(e) => {
            const next = e.currentTarget.value.toLowerCase();
            if (next !== sound.key) onrename(sound.key, next);
            sound.key = next;
            ondirty();
          }}
        />
        {#if err("key")}<span class="field-error" role="alert">{err("key")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.sound.kind")}</span>
        <select value={sound.kind} onchange={(e) => setKind(e.currentTarget.value as SoundKind)}>
          <option value="replace">{t("cr.sound.replaceASound")}</option>
          <option value="music">{t("cr.sound.music")}</option>
        </select>
      </label>
      {#if sound.kind === "replace"}
        <label class="field">
          <span class="field-label">{t("cr.sound.replaces")}</span>
          <select value={sound.replaces ?? "chips1"} aria-invalid={err("replaces") ? true : undefined} onchange={(e) => { sound.replaces = e.currentTarget.value; ondirty(); }}>
            {#each VANILLA_SOUNDS as item (item.id)}
              <option value={item.id}>{listLabel("sfx", item)}</option>
            {/each}
          </select>
          {#if err("replaces")}<span class="field-error" role="alert">{err("replaces")}</span>{/if}
        </label>
      {:else}
        <label class="field">
          <span class="field-label">{t("cr.sound.plays")}</span>
          <select value={sound.when ?? "shop"} aria-invalid={err("when") ? true : undefined} onchange={(e) => { sound.when = e.currentTarget.value as MusicWhen; ondirty(); }}>
            {#each MUSIC_WHENS as item (item.id)}
              <option value={item.id}>{listLabel("musicWhen", item)}</option>
            {/each}
          </select>
          <span class="hint">{t("cr.sound.theGamePicksThisTrack")}</span>
          {#if err("when")}<span class="field-error" role="alert">{err("when")}</span>{/if}
        </label>
      {/if}
      <label class="field">
        <span class="field-label">{t("cr.sound.volume0To1")}</span>
        <input type="number" min="0" max="1" step="0.1" value={sound.volume} oninput={(e) => { sound.volume = Math.min(1, Math.max(0, Number(e.currentTarget.value) || 0)); ondirty(); }} />
        {#if err("volume")}<span class="field-error" role="alert">{err("volume")}</span>{/if}
      </label>
      <label class="field">
        <span class="field-label">{t("cr.sound.pitch05To2")}</span>
        <input type="number" min="0.5" max="2" step="0.1" value={sound.pitch} oninput={(e) => { sound.pitch = Math.min(2, Math.max(0.5, Number(e.currentTarget.value) || 1)); ondirty(); }} />
        {#if err("pitch")}<span class="field-error" role="alert">{err("pitch")}</span>{/if}
      </label>
    </div>
  </section>

  <section class="section-card">
    <h3 class="section-title">{t("cr.sound.file")}</h3>
    <p class="hint">{t("cr.sound.oggOrWavUpTo")}</p>
    <div class="row">
      <label class="field">
        <span class="field-label">{t("cr.art.upload")}</span>
        <input
          type="file"
          accept=".ogg,.wav,audio/ogg,audio/wav,audio/wave"
          disabled={busy}
          onchange={(e) => {
            const file = e.currentTarget.files?.[0];
            e.currentTarget.value = "";
            void onFile(file);
          }}
        />
      </label>
      <button type="button" class="btn ghost sm" disabled={!clip} onclick={play}>
        <Icon name="play" size={16} /> {t("cr.sound.play")}
      </button>
    </div>
    {#if soundError}<p class="field-error" role="alert">{soundError}</p>{/if}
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

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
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
</style>
