<script lang="ts">
  // First-run welcome guide: find the game, set up Lovely + Steamodded,
  // pick starter mods, and a short tour of the tabs. Every step can be skipped.
  import { tick } from "svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import Thumb from "./Thumb.svelte";
  import { h, type HelpKey } from "./help-strings";
  import { backdropClose, modal } from "./modal";
  import { modKey } from "./shortcuts";
  import { app } from "./state.svelte";
  import type { InstalledMod, ModEntry } from "./types";

  let {
    tabs,
    onclose,
  }: {
    tabs: { id: string; label: string; icon: IconName }[];
    onclose: () => void;
  } = $props();

  type StepId = "hello" | "game" | "loader" | "starter" | "tour";
  const STEPS: StepId[] = ["hello", "game", "loader", "starter", "tour"];

  // Popular mods that keep the game feeling like Balatro. Missing ids are just left out.
  const STARTERS: { group: "qol" | "content"; ids: string[] }[] = [
    {
      group: "qol",
      ids: ["builtin:jokerdisplay", "bmi:SleepyG11@HandyBalatro", "bmi:Eremel@Galdur", "bmi:stupxd@Cartomancer"],
    },
    {
      group: "content",
      ids: ["bmi:Firch@Bunco", "gh:Balatro-Paperback/paperback", "bmi:Neato@NeatoJokers", "bmi:Larswijn@CardSleeves"],
    },
  ];
  const SMODS_ID = "bmi:Steamodded@smods";

  let step = $state(0);
  let bodyEl = $state<HTMLElement | null>(null);
  const current = $derived(STEPS[step]);
  const isLast = $derived(step === STEPS.length - 1);

  async function go(to: number) {
    step = Math.max(0, Math.min(STEPS.length - 1, to));
    await tick();
    // Move focus to the new step's heading so screen readers read it out.
    bodyEl?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
    bodyEl?.scrollTo({ top: 0 });
  }

  // ---- step: game folder ----
  const status = $derived(app.status);
  const platform = $derived(status?.paths.platform ?? "windows");
  let gameDir = $state(app.settings?.game_dir ?? "");
  let savingDir = $state(false);
  let dirMsg = $state<{ tone: "ok" | "err"; text: string } | null>(null);

  async function useFolder(path: string | null) {
    if (!app.settings || savingDir) return;
    savingDir = true;
    dirMsg = null;
    try {
      await app.saveSettings({ ...app.settings, game_dir: path?.trim() || null });
      await Promise.all([app.refreshStatus(), app.refreshInstalled()]);
      dirMsg = app.status?.game_found
        ? { tone: "ok", text: h("welcome.game.saved") }
        : { tone: "err", text: h("welcome.game.stillMissing") };
    } catch (e) {
      app.toastError(e);
    } finally {
      savingDir = false;
    }
  }

  // ---- step: lovely + steamodded ----
  const lovelyInstalled = $derived(!!status?.lovely?.installed);
  const lovelyVersion = $derived(status?.lovely?.version ?? null);
  const launchOption = $derived(status?.lovely?.launch_option ?? null);
  const smodsEntry = $derived(app.findByModId("steamodded") ?? app.byId.get(SMODS_ID));
  const smodsInstalled = $derived(hasSmods(app.installed));
  const smodsBusy = $derived(!!(smodsEntry && app.busy[smodsEntry.id]));
  let copied = $state(false);

  function hasSmods(list: readonly InstalledMod[]): boolean {
    return list.some((m) => {
      const folder = m.folder.toLowerCase();
      const title = m.marker?.title.toLowerCase() ?? "";
      return (
        m.marker?.id === SMODS_ID ||
        folder.startsWith("smods") ||
        folder.startsWith("steamodded") ||
        title === "steamodded" ||
        title === "smods"
      );
    });
  }

  async function installSmods() {
    if (!smodsEntry) {
      app.toast(h("welcome.loader.notInIndex"), "info");
      return;
    }
    // Quiet: the row turns green, and a toast would cover the guide's buttons.
    await app.install(smodsEntry.id, { quiet: true });
  }

  async function installLovely() {
    const before = new Set(app.toasts.map((t) => t.id));
    await app.installLovely();
    // Same here: drop the success toast (errors stay), the row already says it worked.
    for (const t of app.toasts) if (!before.has(t.id) && t.tone !== "err") app.dismissToast(t.id);
  }

  async function copyLaunch() {
    if (!launchOption) return;
    try {
      await navigator.clipboard.writeText(launchOption);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      // the text is selectable as a fallback
    }
  }

  // ---- step: starter mods ----
  const starterGroups = $derived(
    STARTERS.map((g) => ({
      group: g.group,
      mods: g.ids.map((id) => app.byId.get(id)).filter((m): m is ModEntry => !!m),
    })).filter((g) => g.mods.length > 0),
  );
  let picked = $state<string[]>([]);
  let installingStarters = $state(false);
  let starterProgress = $state<{ current: number; total: number } | null>(null);
  let starterDone = $state<number | null>(null);

  const isInstalled = (m: ModEntry) => app.state(m) !== "none";
  const pickable = $derived(picked.filter((id) => {
    const m = app.byId.get(id);
    return m && !isInstalled(m);
  }));
  const pickedNeedSmods = $derived(
    !smodsInstalled &&
      pickable.some((id) => app.byId.get(id)?.requires.some((r) => r === SMODS_ID || /steamodded|smods/i.test(r))),
  );

  function togglePick(id: string, on: boolean) {
    picked = on ? [...picked, id] : picked.filter((p) => p !== id);
  }

  async function installStarters() {
    const queue = [...pickable];
    if (!queue.length || installingStarters) return;
    installingStarters = true;
    starterDone = null;
    let ok = 0;
    try {
      for (let i = 0; i < queue.length; i++) {
        const m = app.byId.get(queue[i]);
        starterProgress = { current: i + 1, total: queue.length };
        app.batch = { label: "Installing starter mods", current: i + 1, total: queue.length, currentItem: m?.title };
        if (await app.install(queue[i], { quiet: true, skipRefresh: true })) ok += 1;
      }
      await app.refreshInstalled();
    } finally {
      app.batch = null;
      installingStarters = false;
      starterProgress = null;
    }
    starterDone = ok;
    picked = [];
  }

  // ---- step: tour ----
  const TOUR: Record<string, HelpKey> = {
    browse: "welcome.tour.browse",
    installed: "welcome.tour.installed",
    modpacks: "welcome.tour.modpacks",
    create: "welcome.tour.create",
    settings: "welcome.tour.settings",
  };

  const busy = $derived(savingDir || installingStarters || app.lovelyBusy || smodsBusy);
  const canClose = () => !installingStarters;
  /** Steps that aren't finished offer "Skip this step" instead of "Next". */
  const canSkip = $derived(
    (current === "game" && !status?.game_found) ||
      (current === "loader" && !(lovelyInstalled && smodsInstalled)) ||
      (current === "starter" && starterDone === null),
  );

  const stepLabel: Record<StepId, HelpKey> = {
    hello: "welcome.step.hello",
    game: "welcome.step.game",
    loader: "welcome.step.loader",
    starter: "welcome.step.starter",
    tour: "welcome.step.tour",
  };

  /** A step counts as done once what it sets up is in place. */
  function stepDone(id: StepId): boolean {
    if (id === "game") return !!status?.game_found;
    if (id === "loader") return lovelyInstalled && smodsInstalled;
    return STEPS.indexOf(id) < step;
  }
</script>

<div class="modal-backdrop welcome-backdrop" role="presentation" use:backdropClose={{ onclose, canClose }}>
  <div
    class="modal-sheet welcome"
    role="dialog"
    aria-modal="true"
    aria-label={h("welcome.dialog")}
    tabindex="-1"
    use:modal={{ onclose, canClose }}
  >
    <div class="rail">
      <div class="brand">
        <img src="/icon.svg" alt="" width="36" height="36" />
        <span>Balatro Mod Menu</span>
      </div>
      <ol class="steps">
        {#each STEPS as id, i (id)}
          <li>
            <button
              type="button"
              class="step-btn"
              class:on={i === step}
              class:done={i !== step && stepDone(id)}
              aria-current={i === step ? "step" : undefined}
              disabled={installingStarters}
              onclick={() => go(i)}
            >
              <span class="dot" aria-hidden="true">
                {#if i !== step && stepDone(id)}<Icon name="check" size={12} />{:else}{i + 1}{/if}
              </span>
              <span class="step-name">{h(stepLabel[id])}</span>
            </button>
          </li>
        {/each}
      </ol>
      <button type="button" class="skip-all" disabled={installingStarters} onclick={onclose}>
        {h("welcome.skip")}
      </button>
    </div>

    <div class="main">
      <button type="button" class="close btn ghost sm icon-only" aria-label={h("welcome.close")} title="Esc" disabled={installingStarters} onclick={onclose}>
        <Icon name="x" size={16} />
      </button>

      <div class="body" bind:this={bodyEl}>
        <p class="eyebrow">{h("welcome.stepOf", { n: step + 1, total: STEPS.length })}</p>

        {#if current === "hello"}
          <h2 tabindex="-1">{h("welcome.hello.title")}</h2>
          <p class="lead">{h("welcome.hello.body")}</p>
          <ul class="checklist">
            <li><Icon name="search" size={16} />{h("welcome.hello.point1")}</li>
            <li><Icon name="zap" size={16} />{h("welcome.hello.point2")}</li>
            <li><Icon name="package" size={16} />{h("welcome.hello.point3")}</li>
            <li><Icon name="sparkles" size={16} />{h("welcome.hello.point4")}</li>
          </ul>
          <p class="note"><Icon name="info" size={14} />{h("welcome.hello.safe")}</p>
        {:else if current === "game"}
          <h2 tabindex="-1">{h("welcome.game.title")}</h2>
          {#if status?.game_found}
            <div class="status ok" role="status">
              <Icon name="check-circle" size={20} />
              <div>
                <strong>{h("welcome.game.found")}</strong>
                <code class="path">{status.paths.game_dir}</code>
              </div>
            </div>
            <p class="muted-text">{h("welcome.game.foundBody")}</p>
          {:else}
            <div class="status warn" role="status">
              <Icon name="alert-triangle" size={20} />
              <div>
                <strong>{h("welcome.game.missing")}</strong>
                <span>{h("welcome.game.missingBody")}</span>
              </div>
            </div>
          {/if}
          <form
            class="dir-form"
            onsubmit={(e) => {
              e.preventDefault();
              void useFolder(gameDir);
            }}
          >
            <label class="field">
              <span class="field-label">{h("welcome.game.field")}</span>
              <input
                type="text"
                class="mono"
                bind:value={gameDir}
                placeholder={status?.paths.game_dir ?? "…/steamapps/common/Balatro"}
                aria-describedby="welcome-dir-hint"
                spellcheck="false"
                autocomplete="off"
              />
              <small id="welcome-dir-hint" class="hint">{h(`welcome.game.hint.${platform}` as HelpKey)}</small>
            </label>
            <div class="row-actions">
              <button type="submit" class="btn blue sm" disabled={savingDir || !gameDir.trim()}>
                {#if savingDir}<span class="spinner" aria-hidden="true"></span>{h("welcome.game.checking")}{:else}{h("welcome.game.useThis")}{/if}
              </button>
              {#if app.settings?.game_dir}
                <button
                  type="button"
                  class="btn ghost sm"
                  disabled={savingDir}
                  onclick={() => {
                    gameDir = "";
                    void useFolder(null);
                  }}
                >
                  <Icon name="rotate-ccw" size={13} />{h("welcome.game.reset")}
                </button>
              {/if}
            </div>
            <div class="live" aria-live="polite">
              {#if dirMsg}<p class="msg {dirMsg.tone}">{dirMsg.text}</p>{/if}
            </div>
          </form>
        {:else if current === "loader"}
          <h2 tabindex="-1">{h("welcome.loader.title")}</h2>
          <p class="lead">{h("welcome.loader.body")}</p>
          <ul class="deps">
            <li class="dep">
              <span class="dep-icon" class:ok={lovelyInstalled} aria-hidden="true">
                <Icon name={lovelyInstalled ? "check" : "zap"} size={18} />
              </span>
              <div class="dep-text">
                <strong>{h("welcome.loader.lovely")}</strong>
                <span>{h("welcome.loader.lovelyWhat")}</span>
              </div>
              {#if lovelyInstalled}
                <span class="pill ok">
                  {lovelyVersion ? h("welcome.loader.installedVersion", { version: lovelyVersion }) : h("welcome.loader.installed")}
                </span>
              {:else if !status?.game_found}
                <span class="pill warn">{h("welcome.loader.needGame")}</span>
              {:else}
                <button type="button" class="btn gold sm" disabled={app.lovelyBusy} aria-busy={app.lovelyBusy} onclick={installLovely}>
                  {#if app.lovelyBusy}<span class="spinner" aria-hidden="true"></span>{h("welcome.loader.installing")}{:else}<Icon name="download" size={13} />{h("welcome.loader.install")}{/if}
                </button>
              {/if}
            </li>
            <li class="dep">
              <span class="dep-icon" class:ok={smodsInstalled} aria-hidden="true">
                <Icon name={smodsInstalled ? "check" : "package"} size={18} />
              </span>
              <div class="dep-text">
                <strong>{h("welcome.loader.smods")}</strong>
                <span>{h("welcome.loader.smodsWhat")}</span>
              </div>
              {#if smodsInstalled}
                <span class="pill ok">{h("welcome.loader.installed")}</span>
              {:else if !status?.game_found}
                <span class="pill warn">{h("welcome.loader.needGame")}</span>
              {:else}
                <button type="button" class="btn gold sm" disabled={smodsBusy} aria-busy={smodsBusy} onclick={installSmods}>
                  {#if smodsBusy}<span class="spinner" aria-hidden="true"></span>{h("welcome.loader.installing")}{:else}<Icon name="download" size={13} />{h("welcome.loader.install")}{/if}
                </button>
              {/if}
            </li>
          </ul>
          {#if lovelyInstalled && launchOption}
            <div class="launch">
              <p>{h("welcome.loader.launchOption", { platform: status?.paths.proton ? "Proton" : platform === "macos" ? "macOS" : "Linux" })}</p>
              <div class="launch-row">
                <code>{launchOption}</code>
                <button type="button" class="btn ghost sm" onclick={copyLaunch}>
                  <Icon name={copied ? "check" : "copy"} size={13} />{copied ? h("welcome.loader.copied") : h("welcome.loader.copy")}
                </button>
              </div>
              <small class="hint">{h("welcome.loader.launchHow")}</small>
            </div>
          {/if}
          <div aria-live="polite">
            {#if lovelyInstalled && smodsInstalled}
              <p class="msg ok"><Icon name="check-circle" size={15} />{h("welcome.loader.allSet")}</p>
            {/if}
          </div>
        {:else if current === "starter"}
          <h2 tabindex="-1">{h("welcome.starter.title")}</h2>
          <p class="lead">{h("welcome.starter.body")}</p>
          {#if !app.index && app.loadingIndex}
            <p class="muted-text"><span class="spinner" aria-hidden="true"></span> {h("welcome.starter.loading")}</p>
          {:else if !starterGroups.length}
            <p class="muted-text">{h("welcome.starter.empty")}</p>
          {:else}
            {#each starterGroups as g (g.group)}
              <fieldset class="starter-group" disabled={installingStarters}>
                <legend>{h(g.group === "qol" ? "welcome.starter.group.qol" : "welcome.starter.group.content")}</legend>
                <div class="starter-grid">
                  {#each g.mods as m (m.id)}
                    {@const done = isInstalled(m)}
                    <label class="starter" class:checked={picked.includes(m.id) || done} class:done>
                      <input
                        type="checkbox"
                        checked={picked.includes(m.id) || done}
                        disabled={done}
                        onchange={(e) => togglePick(m.id, e.currentTarget.checked)}
                      />
                      <span class="thumb"><Thumb src={m.thumbnail_url} title={m.title} category={m.categories[0]} /></span>
                      <span class="starter-text">
                        <strong>{m.title}</strong>
                        <span class="summary">{m.summary}</span>
                      </span>
                      {#if done}<span class="pill ok small">{h("welcome.starter.installed")}</span>{/if}
                    </label>
                  {/each}
                </div>
              </fieldset>
            {/each}
            <div class="starter-actions">
              <button type="button" class="btn blue" disabled={!pickable.length || installingStarters || !status?.game_found} aria-busy={installingStarters} onclick={installStarters}>
                {#if installingStarters && starterProgress}
                  <span class="spinner" aria-hidden="true"></span>{h("welcome.starter.installing", starterProgress)}
                {:else if pickable.length}
                  <Icon name="download" size={14} />{h("welcome.starter.installSelected", { count: pickable.length })}
                {:else}
                  {h("welcome.starter.pickSome")}
                {/if}
              </button>
              <div aria-live="polite" class="starter-status">
                {#if pickedNeedSmods}<small class="hint">{h("welcome.starter.needsSmods")}</small>{/if}
                {#if starterDone !== null && starterDone > 0}
                  <p class="msg ok"><Icon name="check-circle" size={15} />{h("welcome.starter.done", { count: starterDone })}</p>
                {/if}
              </div>
            </div>
          {/if}
        {:else}
          <h2 tabindex="-1">{h("welcome.tour.title")}</h2>
          <p class="lead">{h("welcome.tour.body")}</p>
          <ul class="tour">
            {#each tabs as t, i (t.id)}
              <li>
                <span class="tour-icon" aria-hidden="true"><Icon name={t.icon} size={18} /></span>
                <div>
                  <strong>{t.label} <kbd>{modKey}+{i + 1}</kbd></strong>
                  <span>{h(TOUR[t.id] ?? "welcome.tour.browse")}</span>
                </div>
              </li>
            {/each}
          </ul>
          <p class="note play"><Icon name="play" size={14} />{h("welcome.tour.play")}</p>
          <p class="note">
            <Icon name="zap" size={14} />
            <span>
              {#each h("welcome.tour.keys", { key: "\u0000" }).split("\u0000") as part, i (i)}
                {#if i > 0}<kbd>?</kbd>{/if}{part}
              {/each}
            </span>
          </p>
        {/if}
      </div>

      <div class="foot">
        {#if step > 0}
          <button type="button" class="btn ghost" disabled={busy} onclick={() => go(step - 1)}>
            <Icon name="chevron-left" size={14} />{h("welcome.back")}
          </button>
        {/if}
        <span class="spacer"></span>
        {#if canSkip}
          <button type="button" class="btn ghost" disabled={busy} onclick={() => go(step + 1)}>{h("welcome.skipStep")}</button>
        {/if}
        {#if isLast}
          <button type="button" class="btn red" onclick={onclose}>{h("welcome.finish")}<Icon name="chevron-right" size={14} /></button>
        {:else if !canSkip}
          <button type="button" class="btn red" disabled={busy} data-autofocus onclick={() => go(step + 1)}>
            {h("welcome.next")}<Icon name="chevron-right" size={14} />
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .welcome {
    width: min(900px, 100%);
    height: min(640px, 100%);
    display: grid;
    grid-template-columns: 220px 1fr;
    overflow: hidden;
    padding: 0;
  }
  .rail {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 22px 16px 16px;
    background:
      radial-gradient(120% 60% at 0% 0%, rgb(229 72 77 / 0.14), transparent 60%),
      radial-gradient(120% 60% at 100% 100%, rgb(75 156 245 / 0.12), transparent 60%),
      var(--bg-subtle);
    border-right: 1px solid var(--line);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 800;
    line-height: 1.2;
  }
  .brand img {
    filter: drop-shadow(0 2px 4px rgb(0 0 0 / 0.45));
  }
  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
  }
  .step-btn {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-2);
    font: inherit;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
  }
  .step-btn:hover:not(:disabled) {
    background: var(--surface-elevated);
    color: var(--text);
  }
  .step-btn.on {
    background: var(--panel);
    border-color: var(--line-hi);
    color: var(--text);
  }
  .step-btn:disabled {
    cursor: default;
  }
  .dot {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    flex: none;
    border-radius: 50%;
    border: 1px solid var(--line-strong);
    font-size: 0.75rem;
    color: var(--text-2);
  }
  .step-btn.on .dot {
    background: var(--fill-red);
    border-color: var(--fill-red);
    color: #fff;
  }
  .step-btn.done .dot {
    background: var(--green-soft);
    border-color: var(--green-border);
    color: var(--green-text);
  }
  .skip-all {
    align-self: flex-start;
    background: none;
    border: none;
    color: var(--text-2);
    text-decoration: underline;
    text-underline-offset: 3px;
    font: inherit;
    font-size: 0.85rem;
    cursor: pointer;
    padding: 4px 6px;
    border-radius: var(--radius-xs);
  }
  .skip-all:hover:not(:disabled) {
    color: var(--text);
  }

  .main {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .close {
    position: absolute;
    top: 12px;
    right: 12px;
    z-index: 1;
  }
  .body {
    flex: 1;
    overflow-y: auto;
    padding: 26px 30px 12px;
  }
  .eyebrow {
    margin: 0 0 6px;
    font-size: 0.75rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
    font-weight: 700;
  }
  h2 {
    margin: 0 0 8px;
    font-size: 1.45rem;
    line-height: 1.2;
    outline: none;
  }
  .lead {
    margin: 0 0 18px;
    color: var(--text-2);
    max-width: 56ch;
  }
  .muted-text {
    color: var(--text-2);
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .checklist {
    list-style: none;
    margin: 0 0 18px;
    padding: 0;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .checklist li {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    background: var(--panel);
    border: 1px solid var(--line);
    font-weight: 600;
  }
  .checklist li :global(.bmm-icon) {
    color: var(--gold);
    flex: none;
  }
  .note {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--text-2);
    font-size: 0.88rem;
    margin: 10px 0 0;
  }
  .note :global(.bmm-icon) {
    margin-top: 3px;
    flex: none;
  }
  .note.play :global(.bmm-icon) {
    color: var(--green);
  }

  .status {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 14px 16px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    margin: 8px 0 10px;
  }
  .status div {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .status.ok {
    background: var(--green-soft);
    border-color: var(--green-border);
  }
  .status.ok > :global(.bmm-icon) {
    color: var(--green-text);
  }
  .status.warn {
    background: var(--gold-soft);
    border-color: var(--gold-border);
  }
  .status.warn > :global(.bmm-icon) {
    color: var(--gold-text);
  }
  .status span {
    color: var(--text-2);
  }
  .path {
    font-family: var(--font-mono);
    font-size: 0.82rem;
    color: var(--text-2);
    word-break: break-all;
  }
  .dir-form {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 6px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .field-label {
    font-weight: 600;
    font-size: 0.9rem;
  }
  .hint {
    color: var(--muted);
    font-size: 0.8rem;
  }
  .row-actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .msg {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 6px 0 0;
    font-weight: 600;
    font-size: 0.9rem;
  }
  .msg.ok {
    color: var(--green-text);
  }
  .msg.err {
    color: var(--red-text);
  }

  .deps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .dep {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border-radius: var(--radius-md);
    background: var(--panel);
    border: 1px solid var(--line);
  }
  .dep-icon {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    flex: none;
    border-radius: var(--radius-sm);
    background: var(--gold-soft);
    border: 1px solid var(--gold-border);
    color: var(--gold-text);
  }
  .dep-icon.ok {
    background: var(--green-soft);
    border-color: var(--green-border);
    color: var(--green-text);
  }
  .dep-text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .dep-text span {
    color: var(--text-2);
    font-size: 0.88rem;
  }
  .dep > .pill,
  .dep > .btn {
    flex: none;
  }
  .launch {
    margin-top: 14px;
    padding: 12px 14px;
    border-radius: var(--radius-md);
    border: 1px solid var(--blue-border);
    background: var(--blue-soft);
  }
  .launch p {
    margin: 0 0 8px;
  }
  .launch-row {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-bottom: 6px;
  }
  .launch code {
    flex: 1;
    padding: 6px 10px;
    border-radius: var(--radius-xs);
    background: var(--bg);
    font-family: var(--font-mono);
    font-size: 0.82rem;
    user-select: all;
    overflow-x: auto;
  }

  .starter-group {
    border: none;
    margin: 0 0 14px;
    padding: 0;
    min-width: 0;
  }
  .starter-group legend {
    padding: 0;
    margin-bottom: 8px;
    font-size: 0.75rem;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    font-weight: 700;
    color: var(--muted);
  }
  .starter-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: 8px;
  }
  .starter {
    position: relative;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    background: var(--panel);
    border: 1px solid var(--line);
    cursor: pointer;
    transition: border-color var(--dur-fast) var(--ease-out), background-color var(--dur-fast) var(--ease-out);
  }
  .starter:hover {
    border-color: var(--line-strong);
  }
  .starter.checked {
    border-color: var(--blue-border);
    background: linear-gradient(0deg, var(--blue-soft), var(--blue-soft)), var(--panel);
  }
  .starter.done {
    cursor: default;
    border-color: var(--green-border);
    background: linear-gradient(0deg, var(--green-soft), var(--green-soft)), var(--panel);
  }
  .starter:has(input:focus-visible) {
    box-shadow: var(--focus-ring);
  }
  .starter input {
    flex: none;
    width: 17px;
    height: 17px;
    accent-color: var(--blue);
  }
  .thumb {
    width: 44px;
    height: 44px;
    flex: none;
    border-radius: var(--radius-sm);
    overflow: hidden;
    display: block;
  }
  .thumb :global(> *) {
    width: 100%;
    height: 100%;
  }
  .starter-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .summary {
    color: var(--text-2);
    font-size: 0.8rem;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .pill.small {
    position: absolute;
    top: 6px;
    right: 8px;
    font-size: 0.68rem;
  }
  .starter-actions {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
    margin-top: 4px;
  }
  .starter-status {
    display: flex;
    flex-direction: column;
  }

  .tour {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .tour li {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 10px 14px;
    border-radius: var(--radius-md);
    background: var(--panel);
    border: 1px solid var(--line);
  }
  .tour li div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .tour li span:not(.tour-icon) {
    color: var(--text-2);
    font-size: 0.88rem;
  }
  .tour-icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    flex: none;
    border-radius: var(--radius-sm);
    background: var(--red-soft);
    border: 1px solid var(--red-border);
    color: var(--red-text);
  }
  kbd {
    display: inline-grid;
    place-items: center;
    min-width: 1.3rem;
    height: 1.25rem;
    padding: 0 5px;
    margin: 0 3px;
    border-radius: 5px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    background: var(--surface-elevated);
    color: var(--text);
    font: 600 0.72rem var(--font-sans);
    vertical-align: 1px;
  }

  .foot {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 14px 30px 18px;
    border-top: 1px solid var(--line);
  }
  .spacer {
    flex: 1;
  }

  @media (max-width: 760px) {
    .welcome {
      grid-template-columns: 1fr;
      grid-template-rows: auto minmax(0, 1fr);
      height: 100%;
    }
    .rail {
      flex-direction: row;
      align-items: center;
      padding: 12px 14px;
      border-right: none;
      border-bottom: 1px solid var(--line);
    }
    .brand span,
    .skip-all {
      display: none;
    }
    /* keep the step names for screen readers, just not on screen */
    .step-name {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
      white-space: nowrap;
    }
    .steps {
      flex-direction: row;
      justify-content: center;
    }
    .step-btn {
      width: auto;
      padding: 4px;
    }
    .checklist {
      grid-template-columns: 1fr;
    }
    .body {
      padding: 20px 18px 10px;
    }
    .foot {
      padding: 12px 18px 14px;
    }
  }
</style>
