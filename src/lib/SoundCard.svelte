<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { listLabel } from "./creatorLabels";
  import { MUSIC_WHENS, VANILLA_SOUNDS } from "./creator";
  import type { SoundAsset } from "./types";

  interface Props {
    sound: SoundAsset;
    compact?: boolean;
  }

  let { sound, compact = false }: Props = $props();
  const detail = $derived.by(() => {
    if (sound.kind === "music") {
      const when = MUSIC_WHENS.find((item) => item.id === sound.when);
      return when ? `${t("cr.sound.music")} · ${listLabel("musicWhen", when)}` : t("cr.sound.music");
    }
    const replaced = VANILLA_SOUNDS.find((item) => item.id === sound.replaces);
    return replaced ? t("cr.sound.replacesName", { name: listLabel("sfx", replaced) }) : t("cr.sound.replacesASound");
  });
</script>

<article class="card" class:compact>
  <div class="mark" aria-hidden="true">{sound.kind === "music" ? "♪" : "🔊"}</div>
  <h3 class="name">{sound.name || t("cr.unnamed.sound")}</h3>
  <p class="kind">{detail}</p>
  <p class="kind">{t("cr.sound.fileVolPitch", { file: sound.has_file ? t("cr.sound.fileReady") : t("cr.sound.noFileYet"), volume: sound.volume, pitch: sound.pitch })}</p>
</article>

<style>
  .card {
    width: 196px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 12px 12px 14px;
    border-radius: 16px;
    border: 2px solid #8a7a4a;
    background:
      radial-gradient(120% 80% at 50% 0%, rgb(255 255 255 / 0.05), transparent 55%),
      linear-gradient(180deg, #262218, #14120e);
    box-shadow: var(--shadow-card);
    color: var(--text);
    text-align: center;
  }

  .compact {
    width: 168px;
  }

  .mark {
    width: 72px;
    height: 72px;
    display: grid;
    place-items: center;
    border-radius: 12px;
    background: #1c2430;
    font-size: 2rem;
  }

  .name {
    margin: 4px 0 0;
    font-size: 1rem;
  }

  .kind {
    margin: 0;
    color: var(--muted);
    font-size: 0.75rem;
    font-weight: 700;
  }
</style>
