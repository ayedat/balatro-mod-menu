<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api, errText, onShareProgress } from "./api";
  import { backdropClose, modal } from "./modal";
  import { app } from "./state.svelte";
  import Icon from "./Icon.svelte";
  import {
    installLink,
    renderIcon,
    renderThumbnail,
    suggestRepoName,
    suggestTsName,
    tokenUrl,
    tsVersion,
    validRepoName,
    validTsName,
    type DeviceCode,
    type PublishResult,
    type ShareStatus,
    type ThunderstoreResult,
  } from "./share";
  import type { CreatorMod } from "./types";

  interface Props {
    mod: CreatorMod;
    onclose: () => void;
  }

  let { mod, onclose }: Props = $props();

  let tab = $state<"github" | "thunderstore">("github");
  let status = $state<ShareStatus | null>(null);
  let loadError = $state<string | null>(null);
  let art = $state<Record<string, string | null>>({});
  let thumb = $state<string | null>(null);
  let icon = $state<string | null>(null);

  // github
  let repo = $state("");
  let notes = $state("");
  let device = $state<DeviceCode | null>(null);
  let deviceNote = $state<string | null>(null);
  let pasting = $state(false);
  let token = $state("");
  let busy = $state<string | null>(null);
  let steps = $state<string[]>([]);
  let result = $state<PublishResult | null>(null);
  let pollTimer: ReturnType<typeof setTimeout> | null = null;
  let stopProgress: (() => void) | null = null;

  // thunderstore
  let tsTeam = $state("");
  let tsToken = $state("");
  let tsName = $state("");
  let tsWebsite = $state("");
  let tsSmods = $state(true);
  let tsResult = $state<ThunderstoreResult | null>(null);

  const repoOk = $derived(validRepoName(repo));
  const tsNameOk = $derived(validTsName(tsName));
  const tsVer = $derived(tsVersion(mod.version));
  const shared = $derived(status?.shared ?? null);
  const republishSameVersion = $derived(!!shared?.github_version && shared.github_version === mod.version);
  const smodsEntry = $derived(app.byId.get("ts:Steamodded-smods"));
  const smodsDep = $derived.by(() => {
    const v = smodsEntry?.version ? tsVersion(smodsEntry.version) : null;
    return `Steamodded-smods-${v ?? "1.0.0"}`;
  });
  const itemCount = $derived(mod.jokers.length + mod.consumables.length);

  onMount(() => {
    void load();
    void onShareProgress((line) => (steps = [...steps, line])).then((stop) => (stopProgress = stop));
  });

  onDestroy(() => {
    if (pollTimer) clearTimeout(pollTimer);
    stopProgress?.();
  });

  async function load() {
    try {
      status = await api.shareStatus(mod.id);
      const fromUrl = status.shared?.github_repo?.split("/").pop();
      repo = fromUrl || suggestRepoName(mod.name);
      tsName = status.shared?.thunderstore_package?.split("-").slice(1).join("-") || suggestTsName(mod.name);
      tsWebsite = status.shared?.github_repo ?? "";
      tsTeam = status.thunderstore_team ?? "";
    } catch (e) {
      loadError = errText(e);
    }
    const keys = [...mod.jokers, ...mod.consumables].filter((i) => i.has_art).map((i) => i.key);
    const pairs = await Promise.all(
      keys.slice(0, 5).map(async (k) => [k, await api.creatorGetArt(mod.id, k).catch(() => null)] as const),
    );
    art = Object.fromEntries(pairs);
    try {
      thumb = await renderThumbnail(mod, art);
      icon = await renderIcon(mod, art);
    } catch {
      // previews are nice to have; publishing works without a thumbnail
    }
  }

  function close() {
    if (busy === "publish" || busy === "ts") return;
    onclose();
  }

  // ----- github sign-in -----

  async function startDevice() {
    deviceNote = null;
    busy = "device";
    try {
      device = await api.shareGithubDeviceStart();
      void api.openUrl(device.verification_uri).catch(() => {});
      schedulePoll(device.interval);
    } catch (e) {
      app.toastError(e, "Couldn't start github sign-in");
      busy = null;
    }
  }

  function schedulePoll(seconds: number) {
    pollTimer = setTimeout(() => void poll(seconds), Math.max(5, seconds) * 1000);
  }

  async function poll(interval: number) {
    if (!device) return;
    try {
      const r = await api.shareGithubDevicePoll(device.device_code);
      if (r.status === "pending") return schedulePoll(interval);
      if (r.status === "slow_down") return schedulePoll(r.interval);
      device = null;
      busy = null;
      if (r.status === "done") {
        status = await api.shareStatus(mod.id);
        app.toast(`Signed in to github as ${r.login}`, "ok");
      } else {
        deviceNote = r.status === "expired" ? "The code ran out. Try again." : "Sign-in was cancelled on github.";
      }
    } catch (e) {
      device = null;
      busy = null;
      app.toastError(e, "github sign-in failed");
    }
  }

  function cancelDevice() {
    if (pollTimer) clearTimeout(pollTimer);
    device = null;
    busy = null;
  }

  async function saveToken() {
    busy = "token";
    try {
      status = { ...(await api.shareGithubToken(token)), shared: status?.shared ?? null };
      token = "";
      pasting = false;
      app.toast(`Signed in to github as ${status.github_login}`, "ok");
    } catch (e) {
      app.toastError(e, "That token didn't work");
    } finally {
      busy = null;
    }
  }

  async function signOut() {
    await api.shareGithubSignOut().catch((e) => app.toastError(e));
    status = await api.shareStatus(mod.id);
  }

  async function copy(text: string, what: string) {
    try {
      await navigator.clipboard.writeText(text);
      app.toast(`Copied ${what}`, "ok");
    } catch {
      app.toast("Couldn't copy automatically", "err");
    }
  }

  // ----- publish -----

  async function publish() {
    if (!repoOk || busy) return;
    busy = "publish";
    steps = [];
    result = null;
    try {
      result = await api.sharePublish({ id: mod.id, repo, thumbnail_png: thumb, notes: notes.trim() || null });
      status = await api.shareStatus(mod.id);
      tsWebsite ||= result.repo_url;
    } catch (e) {
      app.toastError(e, "Couldn't publish");
      if (errText(e).includes("sign-in expired")) status = await api.shareStatus(mod.id);
    } finally {
      busy = null;
    }
  }

  // ----- thunderstore -----

  function tsRequest() {
    return {
      id: mod.id,
      name: tsName,
      icon_png: icon ?? "",
      website_url: tsWebsite.trim(),
      dependencies: tsSmods ? [smodsDep] : [],
    };
  }

  async function tsSignIn() {
    busy = "ts-auth";
    try {
      status = { ...(await api.shareThunderstoreSignIn(tsTeam, tsToken)), shared: status?.shared ?? null };
      tsToken = "";
    } catch (e) {
      app.toastError(e);
    } finally {
      busy = null;
    }
  }

  async function tsSignOut() {
    await api.shareThunderstoreSignOut().catch((e) => app.toastError(e));
    status = await api.shareStatus(mod.id);
  }

  async function tsExport() {
    busy = "ts-zip";
    try {
      const r = await api.shareThunderstoreExport(tsRequest());
      app.toast("Saved the Thunderstore package", { tone: "ok", detail: r.path });
    } catch (e) {
      app.toastError(e, "Couldn't make the package");
    } finally {
      busy = null;
    }
  }

  async function tsUpload() {
    busy = "ts";
    steps = [];
    tsResult = null;
    try {
      tsResult = await api.shareThunderstorePublish(tsRequest());
      status = await api.shareStatus(mod.id);
    } catch (e) {
      app.toastError(e, "Couldn't upload to Thunderstore");
    } finally {
      busy = null;
    }
  }
</script>

<div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: close }}>
  <div
    class="modal-sheet share-sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby="share-title"
    use:modal={{ onclose: close, canClose: () => busy !== "publish" && busy !== "ts" }}
  >
    <header class="dialog-head">
      <h2 id="share-title">Share {mod.name}</h2>
      <button type="button" class="btn ghost sm icon-only" aria-label="Close" onclick={close}>
        <Icon name="x" size={16} />
      </button>
    </header>

    <div class="tabs" role="tablist" aria-label="Where to share">
      <button type="button" role="tab" class="tab" aria-selected={tab === "github"} onclick={() => (tab = "github")}>
        <Icon name="github" size={15} /> GitHub
      </button>
      <button
        type="button"
        role="tab"
        class="tab"
        aria-selected={tab === "thunderstore"}
        onclick={() => (tab = "thunderstore")}
      >
        <Icon name="package" size={15} /> Thunderstore
      </button>
    </div>

    {#if loadError}
      <p class="banner err" role="alert">{loadError}</p>
    {/if}

    {#if itemCount === 0}
      <p class="banner warn">This mod has nothing in it yet. Add a joker or a card before sharing.</p>
    {/if}

    {#if tab === "github"}
      <p class="lead">
        Puts your mod in a public GitHub repo with a ready-to-install release. Anyone using Balatro Mod Menu finds it under
        <strong>Browse › Community creations</strong>, and can remix it in their own Create tab.
      </p>

      {#if !status}
        <p class="hint" role="status">Loading...</p>
      {:else if !status.github_login}
        <section class="card">
          <h3 class="section-title">Sign in to GitHub</h3>
          {#if device}
            <p>Enter this code on the GitHub page that just opened:</p>
            <div class="code-row">
              <code class="user-code">{device.user_code}</code>
              <button type="button" class="btn ghost sm" onclick={() => void copy(device!.user_code, "the code")}>
                <Icon name="copy" size={14} /> Copy
              </button>
              <button type="button" class="btn ghost sm" onclick={() => void api.openUrl(device!.verification_uri)}>
                <Icon name="external-link" size={14} /> Open GitHub
              </button>
            </div>
            <p class="hint" role="status"><span class="spinner" aria-hidden="true"></span> Waiting for GitHub...</p>
            <div class="row"><button type="button" class="btn ghost sm" onclick={cancelDevice}>Cancel</button></div>
          {:else if pasting || !status.device_flow}
            <p>
              Make a token with the <code>public_repo</code> box ticked, then paste it here. It's saved on this computer only.
            </p>
            <div class="row">
              <button type="button" class="btn ghost sm" onclick={() => void api.openUrl(tokenUrl())}>
                <Icon name="external-link" size={14} /> Make a token on GitHub
              </button>
            </div>
            <label class="field">
              <span class="field-label">Token</span>
              <input type="password" autocomplete="off" spellcheck="false" bind:value={token} placeholder="ghp_..." />
            </label>
            <div class="row">
              <button type="button" class="btn blue" disabled={!token.trim() || !!busy} onclick={() => void saveToken()}>
                {#if busy === "token"}<span class="spinner" aria-hidden="true"></span>{/if}
                Sign in
              </button>
              {#if status.device_flow}
                <button type="button" class="btn ghost" onclick={() => (pasting = false)}>Use a code instead</button>
              {/if}
            </div>
          {:else}
            <p>You'll get a short code to enter on github.com. The app only asks to make and update public repos.</p>
            {#if deviceNote}<p class="field-error" role="alert">{deviceNote}</p>{/if}
            <div class="row">
              <button type="button" class="btn blue" disabled={!!busy} onclick={() => void startDevice()}>
                <Icon name="github" size={16} /> Sign in with GitHub
              </button>
              <button type="button" class="btn ghost" onclick={() => (pasting = true)}>Paste a token instead</button>
            </div>
          {/if}
        </section>
      {:else}
        <div class="who">
          <span class="pill gh"><Icon name="github" size={13} /> {status.github_login}</span>
          <button type="button" class="btn ghost sm" disabled={!!busy} onclick={() => void signOut()}>Sign out</button>
        </div>

        {#if result}
          <section class="card done" role="status">
            <h3 class="section-title"><Icon name="check-circle" size={16} /> {result.created ? "Published" : "Updated"}</h3>
            <p>
              {mod.name}
              {result.version} is live.
              {#if result.unchanged}Nothing changed in the files, so only the release was remade.{/if}
              It shows up in Community creations within a minute, and in everyone's full list after the next index run (every
              6 hours).
            </p>
            <div class="row">
              <button type="button" class="btn ghost sm" onclick={() => void api.openUrl(result!.repo_url)}>
                <Icon name="external-link" size={14} /> Open repo
              </button>
              <button type="button" class="btn ghost sm" onclick={() => void copy(result!.repo_url, "the repo link")}>
                <Icon name="link" size={14} /> Copy link
              </button>
              <button
                type="button"
                class="btn ghost sm"
                title="Opens Balatro Mod Menu and installs it"
                onclick={() => void copy(installLink(result!.repo_url), "the install link")}
              >
                <Icon name="download" size={14} /> Copy install link
              </button>
            </div>
          </section>
        {/if}

        <div class="grid">
          <div class="fields">
            <label class="field">
              <span class="field-label">Repo name</span>
              <span class="prefixed">
                <span class="prefix">github.com/{status.github_login}/</span>
                <input
                  bind:value={repo}
                  spellcheck="false"
                  aria-invalid={!repoOk || undefined}
                  disabled={!!shared?.github_repo || busy === "publish"}
                />
              </span>
              {#if !repoOk}
                <span class="field-error" role="alert">Letters, numbers, - _ and . only</span>
              {:else if shared?.github_repo}
                <span class="hint">Already shared here. Publishing again updates it.</span>
              {/if}
            </label>
            <label class="field">
              <span class="field-label">What's new <span class="opt">(optional)</span></span>
              <textarea rows="3" bind:value={notes} placeholder="Added two jokers, made Snowball cheaper..."></textarea>
            </label>
            {#if republishSameVersion}
              <p class="banner warn">
                You already shared version {mod.version}. Bump the version in Mod settings so people who installed it get the
                update.
              </p>
            {/if}
          </div>
          <figure class="preview">
            {#if thumb}
              <img src={`data:image/png;base64,${thumb}`} alt="Card for Browse" width="320" height="180" />
            {:else}
              <div class="ph" aria-hidden="true"></div>
            {/if}
            <figcaption>How it looks in Browse</figcaption>
          </figure>
        </div>

        {#if busy === "publish" || (steps.length && !result && tab === "github")}
          <ol class="steps" aria-live="polite">
            {#each steps as s, i (i)}
              <li>{s}</li>
            {/each}
          </ol>
        {/if}

        <div class="row end">
          <button
            type="button"
            class="btn red"
            disabled={!repoOk || !!busy || itemCount === 0}
            onclick={() => void publish()}
          >
            {#if busy === "publish"}<span class="spinner" aria-hidden="true"></span>{/if}
            <Icon name="upload" size={16} />
            {shared?.github_repo ? `Update to ${mod.version}` : "Publish to GitHub"}
          </button>
        </div>
      {/if}
    {:else}
      <p class="lead">
        Thunderstore is where r2modman and Gale users get mods. Download a ready package to upload yourself, or upload it from
        here with a team token.
      </p>

      <div class="grid">
        <div class="fields">
          <label class="field">
            <span class="field-label">Package name</span>
            <input bind:value={tsName} spellcheck="false" aria-invalid={!tsNameOk || undefined} />
            {#if !tsNameOk}<span class="field-error" role="alert">Letters, numbers and _ only</span>{/if}
          </label>
          <label class="field">
            <span class="field-label">Website <span class="opt">(optional)</span></span>
            <input bind:value={tsWebsite} placeholder="https://github.com/you/your-mod" spellcheck="false" />
            <span class="hint">Publish to GitHub first to fill this in, and the README gets your card art.</span>
          </label>
          <label class="check">
            <input type="checkbox" bind:checked={tsSmods} />
            <span>Needs Steamodded <code>{smodsDep}</code></span>
          </label>
          {#if !tsVer}
            <p class="banner warn">Thunderstore needs a plain version like 1.0.0. Change it in Mod settings.</p>
          {/if}
        </div>
        <figure class="preview icon">
          {#if icon}
            <img src={`data:image/png;base64,${icon}`} alt="Package icon" width="128" height="128" />
          {:else}
            <div class="ph square" aria-hidden="true"></div>
          {/if}
          <figcaption>Icon (256×256)</figcaption>
        </figure>
      </div>

      <div class="row">
        <button
          type="button"
          class="btn ghost"
          disabled={!tsNameOk || !tsVer || !icon || !!busy || itemCount === 0}
          onclick={() => void tsExport()}
        >
          {#if busy === "ts-zip"}<span class="spinner" aria-hidden="true"></span>{/if}
          <Icon name="download" size={16} /> Download package zip
        </button>
        <button type="button" class="btn ghost sm" onclick={() => void api.openUrl("https://thunderstore.io/c/balatro/create/")}>
          <Icon name="external-link" size={14} /> Thunderstore upload page
        </button>
      </div>

      <section class="card">
        <h3 class="section-title">Upload from here</h3>
        {#if status?.thunderstore_team}
          <div class="who">
            <span class="pill ts"><Icon name="package" size={13} /> {status.thunderstore_team}</span>
            <button type="button" class="btn ghost sm" disabled={!!busy} onclick={() => void tsSignOut()}>Forget token</button>
          </div>
          {#if tsResult}
            <p role="status">
              <Icon name="check-circle" size={14} /> Uploaded {tsResult.version}. Thunderstore may take a little while to list it.
              <button type="button" class="btn ghost sm" onclick={() => void api.openUrl(tsResult!.package_url)}>Open</button>
            </p>
          {/if}
          {#if busy === "ts" || (steps.length && !tsResult && tab === "thunderstore")}
            <ol class="steps" aria-live="polite">
              {#each steps as s, i (i)}
                <li>{s}</li>
              {/each}
            </ol>
          {/if}
          <div class="row">
            <button
              type="button"
              class="btn red"
              disabled={!tsNameOk || !tsVer || !icon || !!busy || itemCount === 0}
              onclick={() => void tsUpload()}
            >
              {#if busy === "ts"}<span class="spinner" aria-hidden="true"></span>{/if}
              <Icon name="upload" size={16} /> Upload {tsVer ?? ""} to Thunderstore
            </button>
          </div>
        {:else}
          <p>
            Make a team on Thunderstore, add a service account to it and paste its token here. It's saved on this computer only.
          </p>
          <div class="row">
            <button type="button" class="btn ghost sm" onclick={() => void api.openUrl("https://thunderstore.io/settings/teams/")}>
              <Icon name="external-link" size={14} /> Thunderstore teams
            </button>
          </div>
          <div class="two">
            <label class="field">
              <span class="field-label">Team</span>
              <input bind:value={tsTeam} spellcheck="false" placeholder="YourTeam" />
            </label>
            <label class="field">
              <span class="field-label">Service account token</span>
              <input type="password" autocomplete="off" bind:value={tsToken} placeholder="tss_..." />
            </label>
          </div>
          <div class="row">
            <button
              type="button"
              class="btn blue"
              disabled={!tsTeam.trim() || !tsToken.trim() || !!busy}
              onclick={() => void tsSignIn()}
            >
              Save
            </button>
          </div>
        {/if}
      </section>
    {/if}
  </div>
</div>

<style>
  .share-sheet {
    width: min(720px, 100%);
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .dialog-head {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .dialog-head h2 {
    flex: 1;
    margin: 0;
    font-size: 1.15rem;
  }

  .tabs {
    display: flex;
    gap: var(--space-2);
    border-bottom: 1px solid var(--line);
  }

  .tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    background: none;
    border: 0;
    border-bottom: 2px solid transparent;
    color: var(--text-2, inherit);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    margin-bottom: -1px;
  }

  .tab[aria-selected="true"] {
    color: var(--text-1, inherit);
    border-bottom-color: var(--red);
  }

  .lead,
  .card p {
    margin: 0;
    line-height: 1.5;
    color: var(--text-2, inherit);
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    background: var(--bg-1, transparent);
  }

  .card.done {
    border-color: color-mix(in srgb, var(--green) 55%, transparent);
  }

  .card h3 {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .row.end {
    justify-content: flex-end;
  }

  .who {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .code-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .user-code {
    font-size: 1.6rem;
    letter-spacing: 0.15em;
    padding: 6px 14px;
    border-radius: var(--radius-md);
    background: var(--bg-3, rgb(0 0 0 / 0.3));
    border: 1px solid var(--line-hi);
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: var(--space-4);
    align-items: start;
  }

  .fields {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-weight: 600;
    font-size: 0.85rem;
  }

  .opt {
    font-weight: 400;
    opacity: 0.7;
  }

  .field-error {
    color: var(--red);
    font-size: 0.82rem;
  }

  .hint {
    font-size: 0.82rem;
    opacity: 0.75;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }

  .prefixed {
    display: flex;
    align-items: stretch;
    min-width: 0;
  }

  .prefix {
    display: inline-flex;
    align-items: center;
    padding: 0 8px;
    font-size: 0.82rem;
    opacity: 0.75;
    border: 1px solid var(--line);
    border-right: 0;
    border-radius: var(--radius-md) 0 0 var(--radius-md);
    white-space: nowrap;
    max-width: 45%;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .prefixed input {
    flex: 1;
    min-width: 0;
    border-top-left-radius: 0;
    border-bottom-left-radius: 0;
  }

  .preview {
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: center;
  }

  .preview img,
  .ph {
    width: 240px;
    height: 135px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    image-rendering: auto;
  }

  .preview.icon img,
  .ph.square {
    width: 128px;
    height: 128px;
  }

  .ph {
    background: var(--bg-3, rgb(0 0 0 / 0.2));
  }

  figcaption {
    font-size: 0.78rem;
    opacity: 0.7;
  }

  .steps {
    margin: 0;
    padding-left: 1.2rem;
    font-size: 0.88rem;
    opacity: 0.85;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  @media (max-width: 620px) {
    .grid,
    .two {
      grid-template-columns: 1fr;
    }
  }
</style>
