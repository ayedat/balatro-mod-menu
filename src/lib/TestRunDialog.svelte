<script module lang="ts">
  /** Which item the user was looking at when they pressed Test in game. */
  export type TestFocus = { kind: string; key: string } | null;
</script>

<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "./api";
  import { backdropClose, modal } from "./modal";
  import { app } from "./state.svelte";
  import Icon from "./Icon.svelte";
  import { isSteamoddedInstalled } from "./creator";
  import { VANILLA_ITEMS } from "./vanillaItems";
  import type { CreatorMod, TestPlan } from "./types";

  interface Props {
    mod: CreatorMod;
    focus: TestFocus;
    onclose: () => void;
    onlaunched?: () => void;
  }

  let { mod, focus, onclose, onlaunched }: Props = $props();

  type ListKey = "jokers" | "consumables" | "vouchers" | "tags" | "boosters" | "enhancements" | "seals" | "editions";

  // Editor kinds that map onto a list here.
  const KIND_LIST: Record<string, ListKey> = {
    joker: "jokers",
    card: "consumables",
    voucher: "vouchers",
    tag: "tags",
    booster: "boosters",
    enhancement: "enhancements",
    seal: "seals",
    edition: "editions",
  };

  const groups: { list: ListKey; label: string; hint?: string }[] = [
    { list: "jokers", label: "Jokers", hint: "In your joker slots. Slots grow if needed." },
    { list: "consumables", label: "Cards", hint: "In your consumable slots." },
    { list: "vouchers", label: "Vouchers", hint: "Already redeemed." },
    { list: "tags", label: "Tags", hint: "Added at the start." },
    { list: "boosters", label: "Booster packs", hint: "The first one opens right away. Others show up in the first shop." },
    { list: "enhancements", label: "Enhancements", hint: "Put on half of your deck." },
    { list: "seals", label: "Seals", hint: "Put on half of your deck." },
    { list: "editions", label: "Editions", hint: "Put on half of your deck." },
  ];

  const STAKES = ["White", "Red", "Green", "Black", "Blue", "Purple", "Orange", "Gold"];

  function items(list: ListKey | "decks" | "challenges" | "blinds"): { key: string; name: string }[] {
    const all = (mod[list] ?? []) as { key: string; name: string }[];
    return all.map((it) => ({ key: it.key, name: it.name || it.key }));
  }

  function initialPicks(): Record<ListKey, string[]> {
    const picks: Record<ListKey, string[]> = {
      jokers: [],
      consumables: [],
      vouchers: [],
      tags: [],
      boosters: [],
      enhancements: [],
      seals: [],
      editions: [],
    };
    const f = untrack(() => focus);
    const list = f ? KIND_LIST[f.kind] : undefined;
    if (f && list) {
      picks[list] = [f.key];
    } else if (!f || !["deck", "challenge", "blind"].includes(f.kind)) {
      picks.jokers = items("jokers").map((i) => i.key);
      picks.consumables = items("consumables").map((i) => i.key);
    }
    return picks;
  }

  // The dialog is opened fresh each time, so the first focus is all that matters.
  const start = untrack(() => focus);
  let picks = $state(initialPicks());
  let deck = $state(start?.kind === "deck" ? `mod:${start.key}` : "vanilla:b_red");
  let challenge = $state(start?.kind === "challenge" ? start.key : "");
  let blind = $state(start?.kind === "blind" ? start.key : "");
  let stake = $state(1);
  let dollars = $state(0);
  let busy = $state(false);

  const visibleGroups = $derived(groups.filter((g) => items(g.list).length > 0));
  const decks = $derived(items("decks"));
  const challenges = $derived(items("challenges"));
  const blinds = $derived(items("blinds"));
  const runnable = $derived(visibleGroups.length > 0 || decks.length > 0 || challenges.length > 0 || blinds.length > 0);
  const steamMissing = $derived(!isSteamoddedInstalled(app.installed));
  const noMods = $derived(!app.status?.paths.mods_dir);
  const picked = $derived(Object.values(picks).reduce((n, l) => n + l.length, 0));
  const menuOnly = $derived(!runnable);

  function toggle(list: ListKey, key: string, on: boolean) {
    const cur = picks[list].filter((k) => k !== key);
    picks[list] = on ? [...cur, key] : cur;
  }

  function setAll(list: ListKey, on: boolean) {
    picks[list] = on ? items(list).map((i) => i.key) : [];
  }

  function buildPlan(): TestPlan {
    const [source, key] = deck.split(":") as ["vanilla" | "mod", string];
    return {
      ...$state.snapshot(picks),
      deck: challenge ? null : { source, key },
      challenge: challenge || null,
      blind: blind || null,
      stake,
      dollars: Math.max(0, Math.min(100000, Math.round(Number(dollars) || 0))),
      menu_only: menuOnly,
    };
  }

  async function launch() {
    if (busy) return;
    busy = true;
    try {
      await api.creatorTestRun(mod.id, buildPlan());
      await app.refreshInstalled();
      app.toast(menuOnly ? `Opening Balatro with ${mod.name}` : `Starting a test run of ${mod.name}`, {
        tone: "ok",
        detail: "Saving is paused in the game until you close it.",
      });
      onlaunched?.();
      onclose();
    } catch (e) {
      app.toastError(e, "Couldn't start the test run");
    } finally {
      busy = false;
    }
  }
</script>

<div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose }}>
  <div
    class="modal-sheet test-sheet"
    role="dialog"
    aria-modal="true"
    aria-labelledby="test-title"
    use:modal={{ onclose, canClose: () => !busy }}
  >
    <header class="dialog-head">
      <h2 id="test-title">Test {mod.name || "this mod"} in game</h2>
      <button type="button" class="btn ghost sm icon-only" aria-label="Close" onclick={onclose}>
        <Icon name="x" size={16} />
      </button>
    </header>

    <p class="lead">
      {#if menuOnly}
        This mod has nothing to hand out in a run, so this installs it and opens Balatro to the main menu.
      {:else}
        Installs the mod and starts Balatro straight into a new run with what you pick here.
      {/if}
    </p>

    {#if noMods}
      <p class="banner warn">Set the Mods folder in Settings first.</p>
    {:else if steamMissing}
      <p class="banner warn">Steamodded doesn't look installed. The test run needs it, so install it from the Create tab first.</p>
    {/if}

    {#if !menuOnly}
      {#if visibleGroups.length > 0}
        <section class="picks" aria-label="Start with">
          <h3 class="section-title">Start with</h3>
          {#each visibleGroups as g (g.list)}
            <fieldset class="group">
              <legend>
                {g.label}
                {#if items(g.list).length > 1}
                  <button type="button" class="link" onclick={() => setAll(g.list, picks[g.list].length < items(g.list).length)}>
                    {picks[g.list].length < items(g.list).length ? "All" : "None"}
                  </button>
                {/if}
              </legend>
              {#if g.hint}<p class="hint">{g.hint}</p>{/if}
              <div class="checks">
                {#each items(g.list) as it (it.key)}
                  <label class="check">
                    <input
                      type="checkbox"
                      checked={picks[g.list].includes(it.key)}
                      onchange={(e) => toggle(g.list, it.key, e.currentTarget.checked)}
                    />
                    <span>{it.name}</span>
                  </label>
                {/each}
              </div>
            </fieldset>
          {/each}
        </section>
      {/if}

      <section class="grid" aria-label="Run setup">
        {#if challenges.length > 0}
          <label class="field">
            <span class="field-label">Challenge</span>
            <select bind:value={challenge}>
              <option value="">None</option>
              {#each challenges as c (c.key)}
                <option value={c.key}>{c.name}</option>
              {/each}
            </select>
          </label>
        {/if}
        <label class="field">
          <span class="field-label">Deck</span>
          <select bind:value={deck} disabled={!!challenge}>
            {#each decks as d (d.key)}
              <option value={`mod:${d.key}`}>{d.name} (yours)</option>
            {/each}
            {#each VANILLA_ITEMS.deck as d (d.key)}
              <option value={`vanilla:${d.key}`}>{d.name}</option>
            {/each}
          </select>
        </label>
        {#if blinds.length > 0}
          <label class="field">
            <span class="field-label">Ante 1 boss</span>
            <select bind:value={blind}>
              <option value="">Random</option>
              {#each blinds as b (b.key)}
                <option value={b.key}>{b.name}</option>
              {/each}
            </select>
          </label>
        {/if}
        <label class="field">
          <span class="field-label">Stake</span>
          <select bind:value={stake} disabled={!!challenge}>
            {#each STAKES as s, i (s)}
              <option value={i + 1}>{s} Stake</option>
            {/each}
          </select>
        </label>
        <label class="field">
          <span class="field-label">Extra money</span>
          <input type="number" min="0" max="100000" step="1" bind:value={dollars} />
        </label>
      </section>
    {/if}

    <p class="hint safe">
      <Icon name="info" size={14} />
      Your saves aren't touched. The game doesn't save anything while a test run is open, and the test helper is removed
      the next time you press Play.
    </p>

    <div class="row end">
      <button type="button" class="btn ghost" onclick={onclose} disabled={busy}>Cancel</button>
      <button
        type="button"
        class="btn gold"
        disabled={busy || noMods || (!menuOnly && picked === 0 && !challenge && !blind && deck === "vanilla:b_red")}
        onclick={() => void launch()}
      >
        {#if busy}<span class="spinner" aria-hidden="true"></span>{/if}
        <Icon name="play" size={16} />
        {menuOnly ? "Install and open Balatro" : "Install and start run"}
      </button>
    </div>
  </div>
</div>

<style>
  .test-sheet {
    width: min(640px, 100%);
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    max-height: calc(100vh - 48px);
    overflow-y: auto;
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

  .lead {
    margin: 0;
    opacity: 0.85;
  }

  .picks {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .section-title {
    margin: 0;
    font-size: 0.95rem;
  }

  .group {
    border: 1px solid var(--line);
    border-radius: var(--radius, 8px);
    padding: var(--space-3);
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  legend {
    font-weight: 600;
    font-size: 0.85rem;
    padding: 0 4px;
    display: inline-flex;
    gap: var(--space-2);
    align-items: center;
  }

  .link {
    background: none;
    border: 0;
    padding: 0;
    color: var(--blue);
    cursor: pointer;
    font-size: 0.8rem;
  }

  .checks {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
  }

  .check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(170px, 1fr));
    gap: var(--space-3);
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

  .hint {
    font-size: 0.82rem;
    opacity: 0.75;
    margin: 0;
  }

  .hint.safe {
    display: flex;
    gap: 6px;
    align-items: flex-start;
  }

  .row {
    display: flex;
    gap: var(--space-2);
  }

  .row.end {
    justify-content: flex-end;
  }
</style>
