<script lang="ts">
  // Lovely setup card. `full` adds update/reinstall/remove (settings page);
  // the compact one sits on the home screen until lovely is ready to go.
  import Icon, { type IconName } from "./Icon.svelte";
  import { app } from "./state.svelte";

  let { full = false }: { full?: boolean } = $props();

  const st = $derived(app.status?.lovely);
  let confirmRemove = $state(false);
  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => () => {
    if (copiedTimer) clearTimeout(copiedTimer);
  });

  const tone = $derived<"nogame" | "missing" | "update" | "ok">(app.lovely);

  const iconName = $derived<IconName>(
    tone === "nogame" ? "alert-triangle" : tone === "ok" ? "check-circle" : "zap",
  );

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      if (copiedTimer) clearTimeout(copiedTimer);
      copiedTimer = setTimeout(() => {
        copied = false;
        copiedTimer = null;
      }, 2000);
    } catch {
      app.toast("Couldn't copy automatically — select the command and copy it manually.", "err");
    }
  }
</script>

<div class="card {tone}" class:embedded={full}>
  <div class="head">
    <div class="medallion" aria-hidden="true">
      <Icon name={iconName} size={22} />
    </div>
    <div class="text">
      {#if tone === "nogame"}
        <div class="title-row">
          <strong>Lovely injector</strong>
          <span class="pill warn">Game folder needed</span>
        </div>
        <p>Find Balatro first (set the game folder below), then you can install Lovely in one click.</p>
      {:else if tone === "missing"}
        <div class="title-row">
          <strong>Install Lovely to make mods work</strong>
          <span class="pill err">Required</span>
        </div>
        <p>Lovely is the lightweight injector that lets Balatro load mods. One click installs it into your game folder, and you can remove it anytime.</p>
      {:else}
        <div class="title-row">
          <strong>Lovely is installed</strong>
          {#if st?.version}
            <span class="pill ok mono">{st.version}</span>
          {/if}
          {#if tone === "update" && app.lovelyLatest}
            <span class="pill warn">Update {app.lovelyLatest}</span>
          {/if}
        </div>
        <p>
          {#if tone === "update"}
            A newer version ({app.lovelyLatest}) is available.
          {:else if !st?.version}
            Installed outside Balatro Mod Menu, so its version can't be read. Reinstall to get the latest release.
          {:else}
            You're up to date and ready to load mods.
          {/if}
        </p>
      {/if}
    </div>

    <div class="actions">
      {#if tone === "missing"}
        <button
          type="button"
          class="btn red"
          class:loading={app.lovelyBusy}
          disabled={app.lovelyBusy}
          aria-busy={app.lovelyBusy}
          onclick={() => app.installLovely()}
        >
          {#if app.lovelyBusy}
            <span class="spinner" aria-hidden="true"></span>
            <span>Installing...</span>
          {:else}
            <Icon name="download" size={15} />
            <span>Install Lovely</span>
          {/if}
        </button>
      {:else if tone === "update"}
        <button
          type="button"
          class="btn gold"
          class:loading={app.lovelyBusy}
          disabled={app.lovelyBusy}
          aria-busy={app.lovelyBusy}
          onclick={() => app.installLovely()}
        >
          {#if app.lovelyBusy}
            <span class="spinner" aria-hidden="true"></span>
            <span>Updating...</span>
          {:else}
            <Icon name="refresh" size={15} />
            <span>Update to {app.lovelyLatest}</span>
          {/if}
        </button>
      {:else if tone === "ok" && full}
        <button
          type="button"
          class="btn ghost sm"
          class:loading={app.lovelyBusy}
          disabled={app.lovelyBusy}
          aria-busy={app.lovelyBusy}
          onclick={() => app.installLovely()}
        >
          {#if app.lovelyBusy}
            <span class="spinner" aria-hidden="true"></span>
            <span>Installing...</span>
          {:else}
            <Icon name="rotate-ccw" size={14} />
            <span>Reinstall</span>
          {/if}
        </button>
      {/if}

      {#if full && st?.installed}
        {#if confirmRemove}
          <button
            type="button"
            class="btn red sm"
            disabled={app.lovelyBusy}
            onclick={() => {
              confirmRemove = false;
              app.uninstallLovely();
            }}
          >
            Confirm remove
          </button>
          <button type="button" class="btn ghost sm" onclick={() => (confirmRemove = false)}>
            Cancel
          </button>
        {:else}
          <button
            type="button"
            class="btn danger sm"
            disabled={app.lovelyBusy}
            onclick={() => (confirmRemove = true)}
          >
            <Icon name="trash" size={14} />
            <span>Remove</span>
          </button>
        {/if}
      {/if}
    </div>
  </div>

  {#if st?.installed && (st.launch_option || st.note)}
    <div class="step">
      {#if st.note}<p>{st.note}</p>{/if}
      {#if st.launch_option}
        <div class="copy">
          <code class="mono">{st.launch_option}</code>
          <button type="button" class="btn blue sm" onclick={() => copy(st.launch_option!)}>
            <Icon name={copied ? "check" : "copy"} size={14} />
            <span>{copied ? "Copied" : "Copy"}</span>
          </button>
        </div>
        <small>Steam → right-click Balatro → Properties → Launch Options</small>
      {/if}
    </div>
  {/if}
</div>

<style>
  .card {
    --lc-accent: var(--green);
    --lc-soft: var(--green-soft);
    --lc-border: var(--green-border);
    --lc-ink: var(--green-text);

    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: 15px 18px;
    box-shadow: var(--shadow-card);
  }

  .card.embedded {
    background: var(--bg-2);
    border-radius: var(--radius-md);
    box-shadow: none;
  }

  .card.missing {
    --lc-accent: var(--red);
    --lc-soft: var(--red-soft);
    --lc-border: var(--red-border);
    --lc-ink: var(--red-text);
    background: linear-gradient(120deg, rgb(229 72 77 / 0.16), var(--panel) 68%);
    border-color: var(--red-border);
  }

  .card.update,
  .card.nogame {
    --lc-accent: var(--gold);
    --lc-soft: var(--gold-soft);
    --lc-border: var(--gold-border);
    --lc-ink: var(--gold-text);
    background: linear-gradient(120deg, rgb(242 185 59 / 0.13), var(--panel) 68%);
    border-color: var(--gold-border);
  }

  .head {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }

  .medallion {
    width: 44px;
    height: 44px;
    border-radius: var(--radius-md);
    background: var(--lc-soft);
    border: 1px solid var(--lc-border);
    color: var(--lc-ink);
    display: grid;
    place-items: center;
    flex: none;
  }

  .text {
    flex: 1 1 240px;
    min-width: 0;
  }

  .title-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .title-row strong {
    font-size: 0.96rem;
    font-weight: 700;
    color: var(--text);
  }

  .text p {
    margin: 3px 0 0;
    color: var(--text-2);
    font-size: 0.87rem;
    line-height: 1.45;
  }

  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: flex-end;
    align-items: center;
  }

  .step {
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    font-size: 0.87rem;
  }

  .step p {
    margin: 0 0 8px;
    color: var(--text-2);
  }

  .copy {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  code {
    flex: 1;
    min-width: 0;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    padding: 0.45rem 0.7rem;
    font-size: 0.84rem;
    color: var(--text);
    overflow-x: auto;
    white-space: nowrap;
  }

  small {
    color: var(--muted);
    display: block;
    margin-top: 6px;
    font-size: 0.78rem;
  }
</style>
