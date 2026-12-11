<script lang="ts">
  // Lovely setup card. `full` adds update/reinstall/remove (settings page);
  // the compact one sits on the home screen until lovely is ready to go.
  import { app } from "./state.svelte";

  let { full = false }: { full?: boolean } = $props();

  const st = $derived(app.status?.lovely);
  let confirmRemove = $state(false);
  let copied = $state(false);
  let copiedTimer: ReturnType<typeof setTimeout> | null = null;

  $effect(() => () => {
    if (copiedTimer) clearTimeout(copiedTimer);
  });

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
      app.toast("couldn't copy, select the text and copy it yourself", "err");
    }
  }
</script>

<div class="card" class:missing={app.lovely === "missing"}>
  <div class="head">
    <div class="icon">⚡</div>
    <div class="text">
      {#if app.lovely === "nogame"}
        <strong>lovely injector</strong>
        <p>find the game first (set the game folder below), then you can install lovely here.</p>
      {:else if app.lovely === "missing"}
        <strong>install lovely to make mods work</strong>
        <p>lovely is the small loader that lets Balatro run mods. one click puts it in your game folder. you can remove it anytime.</p>
      {:else}
        <strong>lovely is installed {st?.version ?? ""}</strong>
        <p>
          {#if app.lovely === "update"}
            a newer version is out: {app.lovelyLatest}.
          {:else if !st?.version}
            installed some other way, so we can't tell the version. reinstall to get the newest.
          {:else}
            you're on the newest version.
          {/if}
        </p>
      {/if}
    </div>
    <div class="actions">
      {#if app.lovely === "missing"}
        <button class="btn red big" disabled={app.lovelyBusy} onclick={() => app.installLovely()}>
          {app.lovelyBusy ? "installing..." : "install lovely"}
        </button>
      {:else if app.lovely === "update"}
        <button class="btn gold" disabled={app.lovelyBusy} onclick={() => app.installLovely()}>
          {app.lovelyBusy ? "updating..." : `update to ${app.lovelyLatest}`}
        </button>
      {:else if app.lovely === "ok" && full}
        <button class="btn ghost sm" disabled={app.lovelyBusy} onclick={() => app.installLovely()}>
          {app.lovelyBusy ? "installing..." : "reinstall"}
        </button>
      {/if}
      {#if full && st?.installed}
        {#if confirmRemove}
          <button class="btn red sm" disabled={app.lovelyBusy} onclick={() => { confirmRemove = false; app.uninstallLovely(); }}>really remove?</button>
          <button class="btn ghost sm" onclick={() => (confirmRemove = false)}>cancel</button>
        {:else}
          <button class="btn ghost sm" disabled={app.lovelyBusy} onclick={() => (confirmRemove = true)}>remove</button>
        {/if}
      {/if}
    </div>
  </div>

  {#if st?.installed && (st.launch_option || st.note)}
    <div class="step">
      <p>{st.note}</p>
      {#if st.launch_option}
        <div class="copy">
          <code>{st.launch_option}</code>
          <button class="btn blue sm" onclick={() => copy(st.launch_option!)}>{copied ? "copied ✓" : "copy"}</button>
        </div>
        <small>steam → right-click Balatro → properties → launch options</small>
      {/if}
    </div>
  {/if}
</div>

<style>
  .card {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 14px;
    padding: 14px 16px;
  }
  .card.missing {
    background: linear-gradient(120deg, #3a1d22, var(--panel) 70%);
    border-color: #6b2a33;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .icon {
    font-size: 1.6rem;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: var(--bg-2);
    display: grid;
    place-items: center;
    flex: none;
  }
  .text {
    flex: 1;
    min-width: 0;
  }
  .text p {
    margin: 2px 0 0;
    color: var(--text-2);
    font-size: 0.88rem;
  }
  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }
  .big {
    padding: 0.7rem 1.3rem;
    font-size: 1rem;
  }
  .step {
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    font-size: 0.88rem;
  }
  .step p {
    margin: 0 0 8px;
  }
  .copy {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  code {
    flex: 1;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 0.45rem 0.7rem;
    font-size: 0.85rem;
    overflow-x: auto;
    white-space: nowrap;
  }
  small {
    color: var(--muted);
    display: block;
    margin-top: 6px;
  }
</style>
