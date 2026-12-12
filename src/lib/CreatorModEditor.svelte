<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { api, errText } from "./api";
  import { backdropClose, modal } from "./modal";
  import { app } from "./state.svelte";
  import Icon from "./Icon.svelte";
  import CardTypeEditor from "./CardTypeEditor.svelte";
  import ConsumableCard from "./ConsumableCard.svelte";
  import ConsumableEditor from "./ConsumableEditor.svelte";
  import JokerCard from "./JokerCard.svelte";
  import JokerEditor from "./JokerEditor.svelte";
  import RarityEditor from "./RarityEditor.svelte";
  import ShareDialog from "./ShareDialog.svelte";
  import {
    blankConsumable,
    blankConsumableType,
    blankJoker,
    blankRarity,
    cardTemplateChoices,
    consumableFromTemplate,
    cssHex,
    describeConsumable,
    describeJoker,
    jokerCountLabel,
    jokerFromTemplate,
    parseSaveError,
    takenItemKeys,
    templateChoices,
    withCreatorDefaults,
    type FieldError,
  } from "./creator";
  import type { CreatorBuild, CreatorMod, CreatorStatus } from "./types";

  interface Props {
    mod: CreatorMod;
    status: CreatorStatus | null;
    onback: () => void;
    onsaved: (mod: CreatorMod) => void;
    onstatus: (status: CreatorStatus) => void;
    ondeleted: () => void;
  }

  let { mod, status, onback, onsaved, onstatus, ondeleted }: Props = $props();

  let draft = $state(untrack(() => withCreatorDefaults(structuredClone($state.snapshot(mod)) as CreatorMod)));
  let section = $state<"jokers" | "cards" | "types" | "rarities">("jokers");
  let jokerIndex = $state<number | null>(null);
  let cardIndex = $state<number | null>(null);
  let typeIndex = $state<number | null>(null);
  let rarityIndex = $state<number | null>(null);
  let fieldError = $state<FieldError | null>(null);
  let saveState = $state<"idle" | "pending" | "saving" | "saved" | "error">("idle");
  let busy = $state<string | null>(null);
  let confirmingDelete = $state(false);
  let picking = $state(false);
  let pickingCards = $state(false);
  let codeOpen = $state(false);
  let codeBusy = $state(false);
  let code = $state<CreatorBuild | null>(null);
  let art = $state<Record<string, string | null>>({});
  let artMirror: Record<string, string | null> = {};
  let generation = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const templates = templateChoices();
  const cardTemplates = cardTemplateChoices();

  const editing = $derived(jokerIndex !== null ? draft.jokers[jokerIndex] : null);
  const editingCard = $derived(cardIndex !== null ? draft.consumables[cardIndex] : null);
  const editingType = $derived(typeIndex !== null ? draft.consumable_types[typeIndex] : null);
  const editingRarity = $derived(rarityIndex !== null ? draft.rarities[rarityIndex] : null);
  const installed = $derived(!!status?.installed);
  const outdated = $derived(!!status?.installed && !!status?.outdated);

  function currentPayload(): CreatorMod {
    const payload = structuredClone($state.snapshot(draft)) as CreatorMod;
    for (const joker of payload.jokers) {
      if (joker.description_auto) joker.description = describeJoker(joker);
    }
    for (const card of payload.consumables ?? []) {
      if (card.description_auto) card.description = describeConsumable(card);
    }
    return payload;
  }

  function setArt(key: string, url: string | null) {
    artMirror = { ...artMirror, [key]: url };
    art = artMirror;
  }

  function renameArt(from: string, to: string) {
    if (!from || from === to || !artMirror[from] || artMirror[to]) return;
    setArt(to, artMirror[from]);
  }

  async function persist(): Promise<boolean> {
    if (timer) {
      clearTimeout(timer);
      timer = undefined;
    }
    const gen = generation;
    const payload = currentPayload();
    saveState = "saving";
    try {
      const saved = await api.creatorSave(payload);
      if (generation !== gen) return persist();
      draft.updated_at = saved.updated_at;
      draft.created_at = saved.created_at;
      draft.badge_colour = saved.badge_colour;
      saved.jokers.forEach((remote, i) => {
        const local = draft.jokers[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (remote.stored) local.stored = remote.stored;
        if (local.description_auto) local.description = remote.description;
      });
      saved.consumables?.forEach((remote, i) => {
        const local = draft.consumables[i];
        if (!local || local.key !== remote.key) return;
        local.has_art = remote.has_art;
        local.placeholder = remote.placeholder;
        if (local.description_auto) local.description = remote.description;
      });
      saved.rarities?.forEach((remote, i) => {
        const local = draft.rarities[i];
        if (!local || local.key !== remote.key) return;
        local.badge_colour = remote.badge_colour;
        local.weight = remote.weight;
      });
      saved.consumable_types?.forEach((remote, i) => {
        const local = draft.consumable_types[i];
        if (!local || local.key !== remote.key) return;
        local.primary_colour = remote.primary_colour;
        local.secondary_colour = remote.secondary_colour;
        local.shop_rate = remote.shop_rate;
      });
      fieldError = null;
      saveState = "saved";
      onsaved(structuredClone($state.snapshot(draft)) as CreatorMod);
      try {
        const next = await api.creatorStatus(saved.id);
        if (generation === gen) onstatus(next);
      } catch {
        // The project saved; the badge can catch up on the next install.
      }
      if (generation !== gen) return persist();
      return true;
    } catch (e) {
      if (generation !== gen) return persist();
      fieldError = parseSaveError(errText(e));
      saveState = "error";
      return false;
    }
  }

  function markDirty() {
    generation += 1;
    saveState = "pending";
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      void persist();
    }, 450);
  }

  async function flush(): Promise<boolean> {
    return persist();
  }

  onDestroy(() => {
    if (!timer) return;
    clearTimeout(timer);
    timer = undefined;
    const payload = currentPayload();
    void api.creatorSave(payload).then((saved) => onsaved(saved)).catch(() => {});
  });

  $effect(() => {
    const id = draft.id;
    const wanted = [
      ...draft.jokers.map((joker) => ({ key: joker.key, has: joker.has_art })),
      ...(draft.consumables ?? []).map((card) => ({ key: card.key, has: card.has_art })),
    ];
    const signature = wanted.map((item) => `${item.key}:${item.has ? 1 : 0}`).join("|");
    void signature;
    let cancelled = false;
    void (async () => {
      const entries = await Promise.all(
        wanted.map(async (item) => {
          if (!item.has) return [item.key, null] as const;
          try {
            return [item.key, await api.creatorGetArt(id, item.key)] as const;
          } catch {
            return [item.key, null] as const;
          }
        }),
      );
      if (cancelled) return;
      const next: Record<string, string | null> = {};
      for (const [key, url] of entries) next[key] = url ?? artMirror[key] ?? null;
      artMirror = next;
      art = next;
    })();
    return () => {
      cancelled = true;
    };
  });

  function messageFor(field: string): string | null {
    if (!fieldError || fieldError.field !== field) return null;
    return fieldError.message;
  }

  function itemError(prefix: string, index: number): string | null {
    if (!fieldError?.field.startsWith(`${prefix}[${index}]`)) return null;
    return fieldError.message;
  }

  const bannerError = $derived.by(() => {
    if (!fieldError?.message) return null;
    if (!fieldError.field) return fieldError.message;
    if (["name", "author", "description", "version", "prefix", "badge_colour"].includes(fieldError.field)) return null;
    if (/^(jokers|consumables|rarities|consumable_types)\[\d+\]/.test(fieldError.field)) return null;
    return fieldError.message;
  });

  function focusItem(kind: "joker" | "card" | "type" | "rarity", index: number | null) {
    jokerIndex = kind === "joker" ? index : null;
    cardIndex = kind === "card" ? index : null;
    typeIndex = kind === "type" ? index : null;
    rarityIndex = kind === "rarity" ? index : null;
  }

  function addJoker(templateId: string | null) {
    const joker = templateId ? jokerFromTemplate(templateId, takenItemKeys(draft)) : blankJoker(takenItemKeys(draft));
    if (!joker) return;
    draft.jokers = [...draft.jokers, joker];
    focusItem("joker", draft.jokers.length - 1);
    picking = false;
    markDirty();
  }

  function addCard(templateId: string | null) {
    const card = templateId ? consumableFromTemplate(templateId, takenItemKeys(draft)) : blankConsumable(takenItemKeys(draft));
    if (!card) return;
    draft.consumables = [...(draft.consumables ?? []), card];
    focusItem("card", draft.consumables.length - 1);
    pickingCards = false;
    markDirty();
  }

  function addType() {
    const taken = new Set((draft.consumable_types ?? []).map((type) => type.key));
    draft.consumable_types = [...(draft.consumable_types ?? []), blankConsumableType(taken)];
    focusItem("type", draft.consumable_types.length - 1);
    markDirty();
  }

  function addRarity() {
    const taken = new Set((draft.rarities ?? []).map((rarity) => rarity.key));
    draft.rarities = [...(draft.rarities ?? []), blankRarity(taken)];
    focusItem("rarity", draft.rarities.length - 1);
    markDirty();
  }

  function removeCard(index: number) {
    draft.consumables = draft.consumables.filter((_, i) => i !== index);
    cardIndex = null;
    markDirty();
  }

  function removeType(index: number) {
    draft.consumable_types = draft.consumable_types.filter((_, i) => i !== index);
    typeIndex = null;
    markDirty();
  }

  function removeRarity(index: number) {
    draft.rarities = draft.rarities.filter((_, i) => i !== index);
    rarityIndex = null;
    markDirty();
  }

  function removeJoker(index: number) {
    draft.jokers = draft.jokers.filter((_, i) => i !== index);
    jokerIndex = null;
    markDirty();
  }

  async function leave() {
    if (!(await flush())) return;
    onback();
  }

  async function install() {
    if (busy) return;
    if (!(await flush())) return;
    busy = "install";
    try {
      const result = await api.creatorInstall(draft.id);
      await app.refreshInstalled();
      const next = await api.creatorStatus(draft.id);
      onstatus(next);
      app.toast(`Installed ${draft.name}`, { tone: "ok", detail: result.folder });
    } catch (e) {
      app.toastError(e, "Couldn't install");
    } finally {
      busy = null;
    }
  }

  async function uninstall() {
    if (busy) return;
    busy = "uninstall";
    try {
      await api.creatorUninstall(draft.id);
      await app.refreshInstalled();
      const next = await api.creatorStatus(draft.id);
      onstatus(next);
      app.toast(`Uninstalled ${draft.name}`, "info");
    } catch (e) {
      app.toastError(e, "Couldn't uninstall");
    } finally {
      busy = null;
    }
  }

  async function exportZip() {
    if (busy) return;
    if (!(await flush())) return;
    busy = "export";
    try {
      const result = await api.creatorExport(draft.id);
      app.toast(`Exported ${draft.name}`, { tone: "ok", detail: result.path });
    } catch (e) {
      app.toastError(e, "Couldn't export");
    } finally {
      busy = null;
    }
  }

  let sharing = $state(false);

  async function openShare() {
    if (busy) return;
    if (!(await flush())) return;
    sharing = true;
  }

  async function viewCode() {
    codeOpen = true;
    codeBusy = true;
    code = null;
    try {
      code = await api.creatorBuild(currentPayload());
    } catch (e) {
      codeOpen = false;
      app.toastError(e, "Couldn't build a preview");
    } finally {
      codeBusy = false;
    }
  }

  async function copyText(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      app.toast(`Copied ${label}`, "ok");
    } catch {
      app.toast("Couldn't copy automatically. Select the code and copy it.", "err");
    }
  }

  async function removeMod() {
    if (busy) return;
    confirmingDelete = false;
    busy = "delete";
    try {
      await api.creatorDelete(draft.id);
      await app.refreshInstalled();
      app.toast(`Deleted ${draft.name}`, "info");
      ondeleted();
    } catch (e) {
      app.toastError(e, "Couldn't delete");
      busy = null;
    }
  }
</script>

<div class="mod">
  <header class="sub-header">
    <button type="button" class="btn ghost sm" onclick={() => void leave()}>
      <Icon name="chevron-left" size={16} /> Mods
    </button>
    <div class="title-block">
      <h2>{draft.name || "New mod"}</h2>
      <p class="id">Project id {draft.id}</p>
    </div>
    {#if installed}
      <span class="pill {outdated ? 'warn' : 'ok'}">{outdated ? "Needs reinstall" : "Installed"}</span>
    {/if}
    <p class="save" role="status">
      {#if saveState === "pending" || saveState === "saving"}
        Saving...
      {:else if saveState === "saved"}
        Saved
      {:else if saveState === "error"}
        Not saved
      {/if}
    </p>
  </header>

  {#if bannerError}
    <p class="banner err" role="alert">{bannerError}</p>
  {/if}

  {#if !app.status?.paths.mods_dir}
    <p class="banner warn">Set the Mods folder in Settings before installing.</p>
  {/if}

  <div class="actions">
    <button type="button" class="btn red" disabled={!!busy} onclick={() => void install()}>
      {#if busy === "install"}<span class="spinner" aria-hidden="true"></span>{/if}
      <Icon name="download" size={16} />
      {installed ? "Reinstall" : "Install"}
    </button>
    <button type="button" class="btn ghost" disabled={!installed || !!busy} onclick={() => void uninstall()}>
      Uninstall
    </button>
    <button type="button" class="btn ghost" disabled={!!busy} onclick={() => void exportZip()}>
      <Icon name="upload" size={16} /> Export zip
    </button>
    <button type="button" class="btn blue" disabled={!!busy} onclick={() => void openShare()}>
      <Icon name="globe" size={16} /> Share
    </button>
    <button type="button" class="btn ghost" disabled={!!busy} onclick={() => void viewCode()}>
      <Icon name="copy" size={16} /> View code
    </button>
    {#if confirmingDelete}
      <div class="confirm" role="alertdialog" aria-label="Confirm deleting {draft.name}">
        <span>Delete {draft.name}? This uninstalls it too.</span>
        <div class="row">
          <button type="button" class="btn danger sm" disabled={!!busy} onclick={() => void removeMod()}>Delete</button>
          <button type="button" class="btn ghost sm" onclick={() => (confirmingDelete = false)}>Cancel</button>
        </div>
      </div>
    {:else}
      <button type="button" class="btn danger" disabled={!!busy} onclick={() => (confirmingDelete = true)}>
        <Icon name="trash" size={16} /> Delete
      </button>
    {/if}
  </div>

  {#if editing && jokerIndex !== null}
    <JokerEditor
      modId={draft.id}
      index={jokerIndex}
      joker={editing}
      rarities={draft.rarities}
      artUrl={art[editing.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editing.key, url)}
      onrename={renameArt}
      onremove={() => removeJoker(jokerIndex ?? 0)}
      onback={() => (jokerIndex = null)}
    />
  {:else if editingCard && cardIndex !== null}
    <ConsumableEditor
      modId={draft.id}
      index={cardIndex}
      card={editingCard}
      types={draft.consumable_types}
      artUrl={art[editingCard.key] ?? null}
      {fieldError}
      ondirty={markDirty}
      onart={(url) => setArt(editingCard.key, url)}
      onrename={renameArt}
      onremove={() => removeCard(cardIndex ?? 0)}
      onback={() => (cardIndex = null)}
    />
  {:else if editingType && typeIndex !== null}
    <CardTypeEditor
      index={typeIndex}
      type={editingType}
      cards={draft.consumables}
      {fieldError}
      ondirty={markDirty}
      onremove={() => removeType(typeIndex ?? 0)}
      onback={() => (typeIndex = null)}
    />
  {:else if editingRarity && rarityIndex !== null}
    <RarityEditor
      index={rarityIndex}
      rarity={editingRarity}
      jokers={draft.jokers}
      {fieldError}
      ondirty={markDirty}
      onremove={() => removeRarity(rarityIndex ?? 0)}
      onback={() => (rarityIndex = null)}
    />
  {:else}
    <section class="section-card" aria-labelledby="mod-fields">
      <h3 id="mod-fields" class="section-title">Mod</h3>
      <div class="grid">
        <label class="field">
          <span class="field-label">Name</span>
          <input
            value={draft.name}
            aria-invalid={messageFor("name") ? true : undefined}
            aria-describedby={messageFor("name") ? "mod-name-error" : undefined}
            oninput={(e) => {
              draft.name = e.currentTarget.value;
              markDirty();
            }}
          />
          {#if messageFor("name")}<span class="field-error" id="mod-name-error" role="alert">{messageFor("name")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">Author</span>
          <input
            value={draft.author}
            aria-invalid={messageFor("author") ? true : undefined}
            aria-describedby={messageFor("author") ? "mod-author-error" : undefined}
            oninput={(e) => {
              draft.author = e.currentTarget.value;
              markDirty();
            }}
          />
          {#if messageFor("author")}<span class="field-error" id="mod-author-error" role="alert">{messageFor("author")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">Version</span>
          <input
            value={draft.version}
            aria-invalid={messageFor("version") ? true : undefined}
            aria-describedby={messageFor("version") ? "mod-version-error" : undefined}
            oninput={(e) => {
              draft.version = e.currentTarget.value;
              markDirty();
            }}
          />
          {#if messageFor("version")}<span class="field-error" id="mod-version-error" role="alert">{messageFor("version")}</span>{/if}
        </label>
        <label class="field">
          <span class="field-label">Prefix</span>
          <input
            value={draft.prefix}
            spellcheck="false"
            autocapitalize="off"
            aria-invalid={messageFor("prefix") ? true : undefined}
            aria-describedby={messageFor("prefix") ? "mod-prefix-error" : "mod-prefix-hint"}
            oninput={(e) => {
              draft.prefix = e.currentTarget.value.toLowerCase();
              markDirty();
            }}
          />
          <span class="hint" id="mod-prefix-hint">2–10 lowercase letters or digits, starting with a letter.</span>
          {#if messageFor("prefix")}<span class="field-error" id="mod-prefix-error" role="alert">{messageFor("prefix")}</span>{/if}
        </label>
        <label class="field wide">
          <span class="field-label">Badge colour</span>
          <span class="hex">
            <input
              type="color"
              aria-label="Badge colour"
              value={cssHex(draft.badge_colour, "E5484D")}
              oninput={(e) => {
                draft.badge_colour = e.currentTarget.value.slice(1).toUpperCase();
                markDirty();
              }}
            />
            <input
              value={draft.badge_colour}
              maxlength="6"
              spellcheck="false"
              autocapitalize="characters"
              aria-label="Badge colour hex"
              aria-invalid={messageFor("badge_colour") ? true : undefined}
              aria-describedby={messageFor("badge_colour") ? "mod-badge-error" : undefined}
              oninput={(e) => {
                draft.badge_colour = e.currentTarget.value.replace(/[^0-9a-fA-F]/g, "").slice(0, 6).toUpperCase();
                markDirty();
              }}
            />
          </span>
          {#if messageFor("badge_colour")}<span class="field-error" id="mod-badge-error" role="alert">{messageFor("badge_colour")}</span>{/if}
        </label>
        <label class="field wide">
          <span class="field-label">Description</span>
          <textarea
            rows="3"
            value={draft.description}
            aria-invalid={messageFor("description") ? true : undefined}
            aria-describedby={messageFor("description") ? "mod-desc-error" : undefined}
            oninput={(e) => {
              draft.description = e.currentTarget.value;
              markDirty();
            }}
          ></textarea>
          {#if messageFor("description")}<span class="field-error" id="mod-desc-error" role="alert">{messageFor("description")}</span>{/if}
        </label>
      </div>
    </section>

    <div class="segments" role="tablist" aria-label="Mod sections">
      <button type="button" class="segment" role="tab" aria-selected={section === "jokers"} onclick={() => (section = "jokers")}>
        Jokers <span class="count">{draft.jokers.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "cards"} onclick={() => (section = "cards")}>
        Cards <span class="count">{draft.consumables.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "types"} onclick={() => (section = "types")}>
        Card types <span class="count">{draft.consumable_types.length}</span>
      </button>
      <button type="button" class="segment" role="tab" aria-selected={section === "rarities"} onclick={() => (section = "rarities")}>
        Rarities <span class="count">{draft.rarities.length}</span>
      </button>
    </div>

    {#if section === "jokers"}
      <section aria-labelledby="joker-grid">
        <div class="section-head">
          <h3 id="joker-grid" class="section-title">{jokerCountLabel(draft.jokers.length)}</h3>
          <button type="button" class="btn red sm" onclick={() => (picking = true)}>
            <Icon name="plus" size={16} /> New joker
          </button>
        </div>
        {#if draft.jokers.length === 0}
          <p class="empty">No jokers in this mod yet. Start from a blank card or a starter.</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.jokers as joker, i (joker.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label="Edit {joker.name}" onclick={() => focusItem("joker", i)}></button>
                  <div aria-hidden="true">
                    <JokerCard {joker} rarities={draft.rarities} artUrl={art[joker.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("jokers", i)}<p class="field-error" role="alert">{itemError("jokers", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "cards"}
      <section aria-labelledby="card-grid">
        <div class="section-head">
          <h3 id="card-grid" class="section-title">{draft.consumables.length} card{draft.consumables.length === 1 ? "" : "s"}</h3>
          <button type="button" class="btn red sm" onclick={() => (pickingCards = true)}>
            <Icon name="plus" size={16} /> New card
          </button>
        </div>
        {#if draft.consumables.length === 0}
          <p class="empty">No cards yet. Tarot, Planet, Spectral, or a set you invent.</p>
        {:else}
          <ul class="joker-grid">
            {#each draft.consumables as card, i (card.key)}
              <li>
                <div class="slot">
                  <button type="button" class="hit" aria-label="Edit {card.name}" onclick={() => focusItem("card", i)}></button>
                  <div aria-hidden="true">
                    <ConsumableCard {card} types={draft.consumable_types} artUrl={art[card.key] ?? null} compact />
                  </div>
                </div>
                {#if itemError("consumables", i)}<p class="field-error" role="alert">{itemError("consumables", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else if section === "types"}
      <section aria-labelledby="type-list">
        <div class="section-head">
          <h3 id="type-list" class="section-title">Card types</h3>
          <button type="button" class="btn red sm" onclick={addType}>
            <Icon name="plus" size={16} /> New card type
          </button>
        </div>
        {#if draft.consumable_types.length === 0}
          <p class="empty">A card type is a set, like a deck of runes, with its own badge and shop rate.</p>
        {:else}
          <ul class="plain-list">
            {#each draft.consumable_types as type, i (type.key)}
              <li>
                <button type="button" class="row-hit" onclick={() => focusItem("type", i)}>
                  <span class="mini-badge" style:background={cssHex(type.primary_colour)} style:color="white">{type.name}</span>
                  <span class="row-meta">Shop rate {type.shop_rate}</span>
                </button>
                {#if itemError("consumable_types", i)}<p class="field-error" role="alert">{itemError("consumable_types", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {:else}
      <section aria-labelledby="rarity-list">
        <div class="section-head">
          <h3 id="rarity-list" class="section-title">Rarities</h3>
          <button type="button" class="btn red sm" onclick={addRarity}>
            <Icon name="plus" size={16} /> New rarity
          </button>
        </div>
        {#if draft.rarities.length === 0}
          <p class="empty">Vanilla rarities are always available. Add one when you want a colour of your own.</p>
        {:else}
          <ul class="plain-list">
            {#each draft.rarities as rarity, i (rarity.key)}
              <li>
                <button type="button" class="row-hit" onclick={() => focusItem("rarity", i)}>
                  <span class="mini-badge" style:background={cssHex(rarity.badge_colour)}>{rarity.name}</span>
                  <span class="row-meta">{rarity.weight.toFixed(2)}</span>
                </button>
                {#if itemError("rarities", i)}<p class="field-error" role="alert">{itemError("rarities", i)}</p>{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
    {/if}
  {/if}
</div>

{#if picking}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (picking = false) }}>
    <div
      class="modal-sheet picker"
      role="dialog"
      aria-modal="true"
      aria-labelledby="new-joker-title"
      use:modal={{ onclose: () => (picking = false) }}
    >
      <header class="dialog-head">
        <h2 id="new-joker-title">New joker</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label="Close" onclick={() => (picking = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addJoker(null)}>
          <strong>Blank</strong>
          <span>An empty joker you fill in yourself</span>
        </button>
        {#each templates as template (template.id)}
          <button type="button" class="choice" onclick={() => addJoker(template.id)}>
            <strong>{template.name}</strong>
            <span>{template.blurb}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if pickingCards}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (pickingCards = false) }}>
    <div
      class="modal-sheet picker"
      role="dialog"
      aria-modal="true"
      aria-labelledby="new-card-title"
      use:modal={{ onclose: () => (pickingCards = false) }}
    >
      <header class="dialog-head">
        <h2 id="new-card-title">New card</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label="Close" onclick={() => (pickingCards = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      <div class="choices">
        <button type="button" class="choice" data-autofocus onclick={() => addCard(null)}>
          <strong>Blank</strong>
          <span>An empty card you fill in yourself</span>
        </button>
        {#each cardTemplates as template (template.id)}
          <button type="button" class="choice" onclick={() => addCard(template.id)}>
            <strong>{template.name}</strong>
            <span>{template.blurb}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

{#if sharing}
  <ShareDialog mod={draft} onclose={() => (sharing = false)} />
{/if}

{#if codeOpen}
  <div class="modal-backdrop" role="presentation" use:backdropClose={{ onclose: () => (codeOpen = false) }}>
    <div
      class="modal-sheet code-sheet"
      role="dialog"
      aria-modal="true"
      aria-labelledby="code-title"
      use:modal={{ onclose: () => (codeOpen = false) }}
    >
      <header class="dialog-head">
        <h2 id="code-title">Generated mod</h2>
        <button type="button" class="btn ghost sm icon-only" aria-label="Close" onclick={() => (codeOpen = false)}>
          <Icon name="x" size={16} />
        </button>
      </header>
      {#if codeBusy}
        <p class="hint" role="status">Building...</p>
      {:else if code}
        {#if code.warnings.length}
          <ul class="warnings">
            {#each code.warnings as warning, i (i)}
              <li>{warning}</li>
            {/each}
          </ul>
        {/if}
        <section>
          <div class="section-head">
            <h3 class="section-title">main.lua</h3>
            <button type="button" class="btn ghost sm" onclick={() => void copyText(code?.main_lua ?? "", "main.lua")}>
              <Icon name="copy" size={14} /> Copy
            </button>
          </div>
          <pre>{code.main_lua}</pre>
        </section>
        <section>
          <div class="section-head">
            <h3 class="section-title">manifest.json</h3>
            <button type="button" class="btn ghost sm" onclick={() => void copyText(code?.manifest_json ?? "", "manifest.json")}>
              <Icon name="copy" size={14} /> Copy
            </button>
          </div>
          <pre>{code.manifest_json}</pre>
        </section>
      {/if}
    </div>
  </div>
{/if}

<style>
  .mod {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .sub-header,
  .actions,
  .row,
  .section-head,
  .hex,
  .dialog-head {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .title-block {
    min-width: 0;
  }

  .sub-header h2,
  .dialog-head h2 {
    margin: 0;
    font-size: 1.25rem;
    font-weight: 800;
  }

  .id,
  .hint,
  .empty {
    margin: 0;
    color: var(--muted);
    font-size: 0.8rem;
  }

  .save {
    margin: 0 0 0 auto;
    color: var(--muted);
    font-size: 0.82rem;
    font-weight: 700;
    min-height: 1.2em;
  }

  .section-card {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--space-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .field.wide {
    grid-column: 1 / -1;
  }

  .field-label {
    font-size: 0.82rem;
    font-weight: 700;
    color: var(--text-2);
  }

  .field-error {
    color: var(--red-text);
    font-size: 0.78rem;
    font-weight: 700;
  }

  input[aria-invalid="true"],
  textarea[aria-invalid="true"] {
    border-color: var(--red);
  }

  textarea {
    width: 100%;
    resize: vertical;
  }

  .hex input[type="color"] {
    width: 42px;
    height: 36px;
    padding: 2px;
    background: var(--bg-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .hex input:not([type="color"]) {
    width: 8rem;
    font-family: var(--font-mono);
    text-transform: uppercase;
  }

  .confirm {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--red-soft);
    border: 1px solid var(--red-border);
    color: var(--red-text);
    font-weight: 700;
  }

  .segments {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
    width: fit-content;
    max-width: 100%;
  }

  .segment {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    font: inherit;
    font-weight: 700;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .segment[aria-selected="true"] {
    background: var(--panel);
    border-color: var(--line-hi);
    color: var(--text);
    box-shadow: var(--shadow-card);
  }

  .count {
    min-width: 1.1rem;
    padding: 0 5px;
    border-radius: var(--radius-pill);
    background: var(--bg);
    color: var(--text-2);
    font-size: 0.72rem;
  }

  .plain-list {
    list-style: none;
    padding: 0;
    margin: var(--space-3) 0 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .row-hit {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
    color: var(--text);
    font: inherit;
    cursor: pointer;
    text-align: left;
  }

  .row-hit:hover,
  .row-hit:focus-visible {
    border-color: var(--line-strong);
    background: var(--surface-hover);
  }

  .mini-badge {
    padding: 3px 8px;
    border-radius: var(--radius-pill);
    color: #fff;
    font-size: 0.78rem;
    font-weight: 800;
  }

  .row-meta {
    color: var(--muted);
    font-size: 0.8rem;
    font-weight: 700;
  }

  .joker-grid {
    list-style: none;
    padding: 0;
    margin: var(--space-3) 0 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--space-4);
  }

  .slot {
    position: relative;
    display: flex;
    justify-content: center;
  }

  .hit {
    position: absolute;
    inset: 0;
    z-index: 1;
    border: none;
    border-radius: 16px;
    background: transparent;
    cursor: pointer;
  }

  .hit:hover {
    box-shadow: var(--shadow-card-hover);
  }

  .hit:focus-visible {
    outline: 2px solid var(--blue);
    outline-offset: 3px;
  }

  .picker,
  .code-sheet {
    width: min(640px, 100%);
    padding: var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .code-sheet {
    width: min(920px, 100%);
  }

  .dialog-head {
    justify-content: space-between;
  }

  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .choice {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    width: 100%;
    text-align: left;
    padding: 10px 12px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--bg-2);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  .choice:hover,
  .choice:focus-visible {
    border-color: var(--line-strong);
    background: var(--surface-hover);
  }

  .choice span {
    color: var(--muted);
    font-size: 0.84rem;
  }

  .warnings {
    margin: 0;
    padding-left: 1.1rem;
    color: var(--gold-text);
  }

  pre {
    margin: 0;
    padding: 12px;
    max-height: 280px;
    overflow: auto;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--bg);
    font-family: var(--font-mono);
    font-size: 0.78rem;
    line-height: 1.45;
    white-space: pre;
  }

  @media (max-width: 720px) {
    .grid {
      grid-template-columns: 1fr;
    }

    .save {
      margin-left: 0;
    }
  }
</style>
