<script lang="ts">
  import Icon, { type IconName } from "./Icon.svelte";
  import { api } from "./api";
  import { app } from "./state.svelte";
  import { t, type TKey } from "./i18n/index.svelte";
  import { requestOpenCreator } from "./share";
  import { ui } from "./ui.svelte";
  import type { CrashCause, CrashCulprit, CrashEvidence, CrashFix } from "./types";

  let showLog = $state(false);
  let working = $state<string | null>(null);
  let copied = $state<"log" | "report" | null>(null);

  const c = $derived(app.crash);
  const culprits = $derived<CrashCulprit[]>(
    c?.culprits ?? (c?.suspects ?? []).map((folder) => ({
      folder,
      title: titleOf(folder),
      version: null,
      enabled: true,
      evidence: ["stack"] as CrashEvidence[],
      creation: null,
    })),
  );
  const top = $derived(culprits[0]);
  const cause = $derived<CrashCause>(c?.cause ?? (culprits.length ? { kind: "mod_bug" } : { kind: "unknown" }));

  function titleOf(folder: string) {
    const m = app.installed.find((i) => i.folder === folder);
    return m?.marker?.title ?? folder;
  }
  const nameOf = (folder: string) => culprits.find((x) => x.folder === folder)?.title ?? titleOf(folder);

  /** One plain sentence on what went wrong. */
  const headline = $derived.by(() => {
    const mod = top ? top.title : "";
    switch (cause.kind) {
      case "duplicate_steamodded":
        return t("crash.why.duplicate");
      case "needs_talisman":
        return t(mod ? "crash.why.needsTalisman" : "crash.why.needsTalismanNoMod", { mod });
      case "big_numbers":
        return t(mod ? "crash.why.bigNumbers" : "crash.why.bigNumbersNoMod", { mod });
      case "old_steamodded":
        return t(mod ? "crash.why.oldSmods" : "crash.why.oldSmodsNoMod", {
          mod,
          needed: cause.needed.replace(/^>=\s*/, ""),
          have: cause.have ?? "?",
        });
      case "missing_dependency":
        return t(mod ? "crash.why.missingDep" : "crash.why.missingDepNoMod", {
          mod,
          names: cause.names.join(", "),
          count: cause.names.length,
        });
      case "missing_module":
        return t("crash.why.missingModule", { mod: mod || "?", module: cause.module });
      case "broken_patch":
        return t(mod ? "crash.why.brokenPatch" : "crash.why.brokenPatchNoMod", { mod, file: cause.file });
      case "missing_file":
        return t("crash.why.missingFile", { mod: mod || "?", file: cause.file || "?" });
      case "out_of_memory":
        return t("crash.why.memory");
      case "mod_bug":
        return mod ? (top?.creation ? t("crash.why.creationBug", { mod }) : t("crash.why.modBug", { mod })) : t("crash.noSuspect");
      default:
        return t("crash.noSuspect");
    }
  });

  const EVIDENCE: Record<CrashEvidence, TKey> = {
    error: "crash.ev.error",
    stack: "crash.ev.stack",
    patch: "crash.ev.patch",
    requirement: "crash.ev.requirement",
  };

  type Action = { key: string; label: string; icon: IconName; run: () => Promise<unknown> | void };

  function smodsEntry() {
    return app.findByModId("steamodded");
  }

  /** Turn the backend's suggestions into buttons that can actually work right now. */
  const actions = $derived.by((): Action[] => {
    const out: Action[] = [];
    const fixes: CrashFix[] =
      c?.fixes ?? (top ? [{ kind: "update", folder: top.folder }, { kind: "disable", folder: top.folder }] : []);
    for (const f of fixes) {
      switch (f.kind) {
        case "update": {
          const m = app.installedByFolder.get(f.folder);
          if (m?.marker && app.updates.some((u) => u.folder === f.folder)) {
            const id = m.marker.id;
            out.push({ key: `u:${f.folder}`, icon: "refresh", label: t("crash.fix.update", { name: nameOf(f.folder) }), run: () => app.install(id) });
          }
          break;
        }
        case "reinstall": {
          const m = app.installedByFolder.get(f.folder);
          if (m?.marker) {
            const id = m.marker.id;
            out.push({ key: `r:${f.folder}`, icon: "rotate-ccw", label: t("crash.fix.reinstall", { name: nameOf(f.folder) }), run: () => app.install(id) });
          }
          break;
        }
        case "disable": {
          const m = app.installedByFolder.get(f.folder);
          if (m?.enabled) {
            out.push({ key: `d:${f.folder}`, icon: "minus", label: t("crash.turnOff", { name: nameOf(f.folder) }), run: () => disable(f.folder) });
          }
          break;
        }
        case "reinstall_creation":
          out.push({
            key: `rc:${f.id}`,
            icon: "rotate-ccw",
            label: t("crash.fix.rebuild", { name: nameOf(f.folder) }),
            run: async () => {
              await api.creatorInstall(f.id);
              await app.refreshInstalled();
              app.toast(t("crash.fix.rebuilt", { name: nameOf(f.folder) }), "ok");
              app.dismissCrash();
            },
          });
          break;
        case "edit_creation":
          out.push({
            key: `ec:${f.id}`,
            icon: "sparkles",
            label: t("crash.fix.openCreate"),
            run: () => requestOpenCreator(f.id),
          });
          break;
        case "install": {
          const entry = app.findByModId(f.name);
          if (!entry) break;
          const have = app.installedById.get(entry.id);
          if (have && !have.enabled) {
            out.push({ key: `on:${have.folder}`, icon: "plus", label: t("crash.fix.turnOn", { name: entry.title }), run: () => app.setEnabled(have.folder, true) });
          } else if (!have) {
            out.push({ key: `i:${entry.id}`, icon: "download", label: t("crash.fix.install", { name: entry.title }), run: () => app.install(entry.id) });
          }
          break;
        }
        case "update_steamodded": {
          const entry = smodsEntry();
          if (entry) {
            out.push({ key: "smods", icon: "refresh", label: t("crash.fix.updateSmods"), run: () => app.install(entry.id) });
          }
          break;
        }
        case "health_check":
          out.push({ key: "health", icon: "shield-alert", label: t("crash.fix.healthCheck"), run: () => ui.requestHealthCheck() });
          break;
      }
    }
    // never two buttons doing the same thing
    const seen = new Set<string>();
    return out.filter((a) => (seen.has(a.key) ? false : (seen.add(a.key), true)));
  });

  async function disable(folder: string) {
    const ok = await app.setEnabled(folder, false);
    if (ok) {
      app.toast(t("crash.turnedOff", { name: nameOf(folder) }), "ok");
      app.dismissCrash();
    }
  }

  async function runAction(a: Action) {
    if (working) return;
    working = a.key;
    try {
      await a.run();
    } catch (e) {
      app.toastError(e);
    } finally {
      working = null;
    }
  }

  /** Markdown a player can paste into a mod's issue tracker or discord. */
  const report = $derived.by(() => {
    if (!c) return "";
    const lines = ["**Balatro crash report**", ""];
    if (top) lines.push(`- Mod: ${top.title}${top.version ? ` ${top.version}` : ""}`);
    if (c.game_version) lines.push(`- Balatro: ${c.game_version}`);
    if (c.smods_version) lines.push(`- Steamodded: ${c.smods_version}`);
    if (c.lovely_version) lines.push(`- Lovely: ${c.lovely_version}`);
    const others = app.installed.filter((m) => m.enabled).map((m) => m.marker ? `${m.marker.title} ${m.marker.version}` : m.folder);
    if (others.length) lines.push(`- Mods on: ${others.join(", ")}`);
    if (c.message) lines.push("", `Error: \`${c.location ? `${c.location}: ` : ""}${c.message}\``);
    lines.push("", "```", c.excerpt, "```");
    return lines.join("\n");
  });

  async function copy(kind: "log" | "report", text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = kind;
      app.toast(t(kind === "log" ? "crash.copied" : "crash.reportCopied"), "ok");
      setTimeout(() => (copied = null), 2000);
    } catch {
      app.toast(t("crash.copyFailed"), "err");
    }
  }
</script>

{#if c}
  <div class="banner err crash" role="alert">
    <div class="top">
      <span class="glyph" aria-hidden="true">
        <Icon name="shield-alert" size={18} />
      </span>

      <div class="body">
        <strong>{t("crash.title")}</strong>
        <p class="headline">{headline}</p>
        {#if c.message}
          <p class="message mono" title={c.location ?? ""}>{c.message}</p>
        {/if}
        {#if culprits.length}
          <ul class="culprits" aria-label={t("crash.suspects")}>
            {#each culprits.slice(0, 3) as m, i (m.folder)}
              <li class:main={i === 0}>
                <span class="suspect">{m.title}</span>
                {#if m.version}<span class="ver">{m.version}</span>{/if}
                {#if m.creation}<span class="chip mine">{t("crash.ev.yours")}</span>{/if}
                {#each m.evidence as ev (ev)}
                  <span class="chip">{t(EVIDENCE[ev])}</span>
                {/each}
                {#if !m.enabled}<span class="chip off">{t("crash.ev.off")}</span>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>

      <button
        type="button"
        class="dismiss"
        aria-label={t("crash.dismiss")}
        title={t("common.dismiss")}
        onclick={() => app.dismissCrash()}
      >
        <Icon name="x" size={16} />
      </button>
    </div>

    <div class="row">
      {#each actions as a, i (a.key)}
        <button
          type="button"
          class="btn sm {i === 0 ? 'red' : 'ghost'}"
          class:loading={working === a.key}
          disabled={!!working}
          onclick={() => runAction(a)}
        >
          {#if working === a.key}
            <span class="spinner" aria-hidden="true"></span>
          {:else}
            <Icon name={a.icon} size={14} />
          {/if}
          <span>{a.label}</span>
        </button>
      {/each}

      <button type="button" class="btn ghost sm" onclick={() => copy("report", report)}>
        <Icon name={copied === "report" ? "check" : "copy"} size={14} />
        <span>{copied === "report" ? t("common.copied") : t("crash.copyReport")}</span>
      </button>

      <button
        type="button"
        class="btn ghost sm toggle-log"
        class:open={showLog}
        aria-expanded={showLog}
        onclick={() => (showLog = !showLog)}
      >
        <span>{showLog ? t("crash.hideLog") : t("crash.showLog")}</span>
        <Icon name="chevron-down" size={14} />
      </button>
    </div>

    {#if showLog}
      <div class="log-box">
        <div class="log-head">
          <span class="section-title">{t("crash.excerpt")}</span>
          <button
            type="button"
            class="btn ghost sm"
            onclick={() => copy("log", c.excerpt)}
          >
            <Icon name={copied === "log" ? "check" : "copy"} size={14} />
            <span>{copied === "log" ? t("common.copied") : t("crash.copyError")}</span>
          </button>
        </div>
        {#if c.game_version || c.smods_version || c.lovely_version}
          <p class="versions">
            {#if c.game_version}<span>Balatro {c.game_version}</span>{/if}
            {#if c.smods_version}<span>Steamodded {c.smods_version}</span>{/if}
            {#if c.lovely_version}<span>Lovely {c.lovely_version}</span>{/if}
          </p>
        {/if}
        {#if c.failed_patches?.length}
          <p class="versions">
            {t("crash.failedPatches", {
              list: c.failed_patches
                .slice(0, 5)
                .map((p) => `${p.folder ? nameOf(p.folder) : "?"} → ${p.target}`)
                .join(", "),
            })}
          </p>
        {/if}
        <pre class="mono">{c.excerpt}</pre>
      </div>
    {/if}
  </div>
{/if}

<style>
  .crash {
    margin: 14px 20px 0;
    flex-direction: column;
    align-items: stretch;
    gap: 10px;
    padding: 14px 16px;
    box-shadow: var(--shadow-card);
  }

  .top {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  .glyph {
    width: 34px;
    height: 34px;
    border-radius: var(--radius-sm);
    background: var(--red-soft);
    border: 1px solid var(--red-border);
    color: var(--red-text);
    display: grid;
    place-items: center;
    flex: none;
    margin-top: 1px;
  }

  .body {
    flex: 1;
    min-width: 0;
  }

  .body strong {
    display: block;
    color: var(--text);
    font-size: 0.94rem;
  }

  .body p {
    margin: 3px 0 0;
    color: var(--text-2);
    font-size: 0.87rem;
    line-height: 1.45;
  }

  .suspect {
    font-weight: 700;
    color: var(--red-text);
  }

  .headline {
    color: var(--text) !important;
  }

  .message {
    font-size: 0.78rem !important;
    color: var(--muted) !important;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .culprits {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 0.84rem;
  }

  .culprits li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--text-2);
  }

  .culprits li:not(.main) .suspect {
    color: var(--text-2);
    font-weight: 600;
  }

  .ver {
    color: var(--muted);
    font-size: 0.78rem;
  }

  .chip {
    font-size: 0.72rem;
    padding: 1px 7px;
    border-radius: 999px;
    border: 1px solid var(--line);
    color: var(--muted);
  }

  .chip.mine {
    border-color: var(--red-border);
    color: var(--red-text);
  }

  .chip.off {
    font-style: italic;
  }

  .versions {
    margin: 0;
    padding: 8px 12px 0;
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    font-size: 0.76rem;
    color: var(--muted);
  }

  .dismiss {
    flex: none;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    margin: -4px -4px 0 0;
    transition:
      background-color var(--dur-fast) var(--ease-out),
      color var(--dur-fast) var(--ease-out);
  }

  .dismiss:hover {
    background: rgb(255 255 255 / 0.08);
    color: var(--text);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
    padding-left: 46px;
  }

  .toggle-log :global(.bmm-icon) {
    transition: transform var(--dur-fast) var(--ease-out);
  }

  .toggle-log.open :global(.bmm-icon) {
    transform: rotate(180deg);
  }

  .log-box {
    margin-left: 46px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
  }

  .log-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 12px;
    background: var(--bg-2);
    border-bottom: 1px solid var(--line);
  }

  pre {
    margin: 0;
    padding: 12px;
    max-height: 260px;
    overflow: auto;
    font-size: 0.78rem;
    line-height: 1.5;
    color: var(--text-2);
    white-space: pre-wrap;
    word-break: break-word;
  }

  @media (max-width: 960px) {
    .crash {
      margin-left: 14px;
      margin-right: 14px;
    }
  }

  @media (max-width: 620px) {
    .row,
    .log-box {
      padding-left: 0;
      margin-left: 0;
    }
  }
</style>
