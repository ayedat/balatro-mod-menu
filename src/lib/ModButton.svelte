<script lang="ts">
  import Icon from "./Icon.svelte";
  import { app } from "./state.svelte";
  import type { ModEntry } from "./types";
  import { t } from "./i18n/index.svelte";

  interface Props {
    mod: ModEntry;
    wide?: boolean;
    size?: "sm" | "md" | "lg";
  }

  let { mod, wide = false, size = "md" }: Props = $props();

  const st = $derived(app.state(mod));
  const busy = $derived(!!app.busy[mod.id]);
  const blocked = $derived(!app.status?.paths.mods_dir);
  const busyText = $derived(
    app.busyLabel[mod.id] ?? (st === "update" ? t("common.updating") : t("common.installing")),
  );

  const label = $derived(
    busy
      ? busyText
      : st === "installed"
        ? t("common.installed")
        : st === "update"
          ? t("common.update")
          : t("common.install"),
  );

  const ariaLabel = $derived(
    busy
      ? `${busyText} ${mod.title}`
      : st === "installed"
        ? t("modBtn.installedAria", { title: mod.title })
        : st === "update"
          ? t("modBtn.updateAria", { title: mod.title, version: mod.version ?? "" })
          : t("modBtn.installAria", { title: mod.title }),
  );

  const toneClass = $derived(
    st === "installed" ? "installed-state" : st === "update" ? "gold" : "red",
  );

  const sizeClass = $derived(wide ? "lg" : size === "sm" ? "sm" : size === "lg" ? "lg" : "");
  const iconSize = $derived(wide || size === "lg" ? 16 : 14);
</script>

<button
  type="button"
  class="btn mod-btn {toneClass} {sizeClass}"
  class:wide
  class:loading={busy}
  disabled={busy || st === "installed" || blocked}
  aria-busy={busy}
  aria-label={ariaLabel}
  title={blocked ? t("modBtn.setModsFirst") : ""}
  onclick={(e) => {
    e.stopPropagation();
    app.install(mod.id);
  }}
>
  {#if busy}
    <span class="spinner" aria-hidden="true"></span>
  {:else if st === "installed"}
    <Icon name="check" size={iconSize} />
  {:else if st === "update"}
    <Icon name="refresh" size={iconSize} />
  {:else}
    <Icon name="download" size={iconSize} />
  {/if}
  <span>{label}</span>
</button>

<style>
  .mod-btn {
    min-width: 96px;
  }

  .mod-btn.sm {
    min-width: 82px;
  }

  .mod-btn.wide {
    width: 100%;
    min-width: 0;
  }

  .mod-btn.installed-state {
    background: var(--green-soft);
    border-color: var(--green-border);
    color: var(--green-text);
    box-shadow: none;
    opacity: 0.92;
    cursor: default;
  }
</style>
