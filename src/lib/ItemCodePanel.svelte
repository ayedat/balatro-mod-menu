<script lang="ts">
  // The "Code" section under an item editor: see the Lua the blocks make, add
  // hand-written bits that survive block edits, or write the item by hand.
  import CodeEditor from "./CodeEditor.svelte";
  import Icon from "./Icon.svelte";
  import { api } from "./api";
  import { app } from "./state.svelte";
  import { t } from "./i18n/index.svelte";
  import type { FieldError } from "./creator";
  import type { CodeList, CreatorMod, ItemCode, ItemLua, LuaProblem } from "./types";

  interface Props {
    list: CodeList;
    index: number;
    item: { key: string; name?: string; code?: ItemCode };
    /** "joker", "deck", ... for the text. */
    kind: string;
    payload: () => CreatorMod;
    fieldError: FieldError | null;
    ondirty: () => void;
  }

  let { list, index, item, kind, payload, fieldError, ondirty }: Props = $props();

  const CALC_WRAP = `local from_blocks = obj.calculate
obj.calculate = function(self, card, context)
  local ret = from_blocks and from_blocks(self, card, context)
  -- add your own logic here, e.g.
  -- if context.joker_main then return { mult = 4 } end
  return ret
end`;

  let preview = $state<ItemLua | null>(null);
  let previewError = $state<string | null>(null);
  let showLua = $state(false);
  let showGenerated = $state(false);
  let confirmEject = $state(false);
  let confirmBack = $state(false);
  let ejecting = $state(false);
  let problems = $state<Record<string, LuaProblem[]>>({});

  const code = $derived(item.code);
  const ejected = $derived(code?.lua != null);
  const hasAddons = $derived(!!code && (code.fields.trim() !== "" || code.after.trim() !== ""));
  const mode = $derived(ejected ? t("cr.code.modeHand") : hasAddons ? t("cr.code.modeMixed") : t("cr.code.modeBlocks"));
  const path = $derived(`${list}[${index}].code`);
  const saveError = $derived(
    fieldError && fieldError.field.startsWith(path) ? fieldError : null,
  );
  const id = $derived(`code-${list}-${index}`);

  function ensure(): ItemCode {
    if (!item.code) item.code = { fields: "", after: "", lua: null };
    return item.code;
  }

  // empty code isn't saved, so projects without any stay byte-identical
  function tidy() {
    const c = item.code;
    if (c && !c.fields && !c.after && c.lua == null) delete item.code;
  }

  function edit(field: "fields" | "after" | "lua", value: string) {
    const c = ensure();
    if (field === "lua") c.lua = value;
    else c[field] = value;
    tidy();
    ondirty();
  }

  let timer: ReturnType<typeof setTimeout> | null = null;
  let seq = 0;

  async function refresh() {
    const mine = ++seq;
    try {
      const next = await api.creatorItemLua(payload(), list, item.key);
      if (mine !== seq) return;
      preview = next;
      previewError = null;
    } catch (e) {
      if (mine !== seq) return;
      previewError = String(e).replace(/^Error:\s*/, "");
    }
  }

  // follow block edits (debounced) while the Lua is on screen
  $effect(() => {
    JSON.stringify(item);
    const visible = showLua || showGenerated;
    if (!visible) return;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => void refresh(), 300);
    return () => {
      if (timer) clearTimeout(timer);
    };
  });

  async function eject() {
    ejecting = true;
    await refresh();
    ejecting = false;
    if (!preview) {
      app.toast(previewError ? t("cr.code.fixFirst", { error: previewError }) : t("cr.code.couldntBuild"), "err");
      return;
    }
    const c = ensure();
    c.lua = preview.current;
    c.fields = "";
    c.after = "";
    confirmEject = false;
    ondirty();
  }

  function backToBlocks() {
    const c = ensure();
    c.lua = null;
    confirmBack = false;
    showGenerated = false;
    tidy();
    ondirty();
  }

  function insertWrap() {
    const cur = code?.after ?? "";
    edit("after", cur.trim() ? `${cur.trimEnd()}\n\n${CALC_WRAP}` : CALC_WRAP);
  }

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      app.toast(t("cr.code.copied"), "ok");
    } catch {
      app.toast(t("cr.code.couldntCopy"), "err");
    }
  }
</script>

{#snippet problemList(slot: string)}
  {#if problems[slot]?.length}
    <ul class="problems" aria-live="polite" data-testid="lua-problems-{slot}">
      {#each problems[slot] as p, i (i)}
        <li><Icon name="alert-circle" size={13} /> {t("cr.code.line", { line: p.line, message: p.message })}</li>
      {/each}
    </ul>
  {/if}
{/snippet}

<section class="section-card code-panel" id="item-code" aria-labelledby="{id}-title" data-testid="item-code">
  <div class="head">
    <h3 id="{id}-title" class="section-title">{t("cr.code.title")}</h3>
    <span class="pill mode" class:hand={ejected} class:mixed={hasAddons && !ejected}>{mode}</span>
  </div>

  {#if saveError}
    <p class="field-error" role="alert">{saveError.message}</p>
  {/if}

  {#if ejected}
    <p class="banner warn">
      {#each t("cr.code.ejectedBanner", { key: item.key }).split("`") as part, i (i)}{#if i % 2}<code>{part}</code>{:else}{part}{/if}{/each}
    </p>
    <CodeEditor
      value={code?.lua ?? ""}
      label={t("cr.code.handLabel", { name: item.name || item.key })}
      slot="chunk"
      lines={26}
      testid="code-lua"
      onchange={(v) => edit("lua", v)}
      onproblems={(p) => (problems = { ...problems, lua: p })}
    />
    {@render problemList("lua")}
    <div class="row">
      <button type="button" class="btn ghost sm" onclick={() => (showGenerated = !showGenerated)} aria-expanded={showGenerated}>
        <Icon name="file-text" size={14} /> {showGenerated ? t("cr.code.hideGenerated") : t("cr.code.showGenerated")}
      </button>
      {#if confirmBack}
        <span class="confirm-text">{t("cr.code.confirmBack")}</span>
        <button type="button" class="btn danger sm" onclick={backToBlocks}>{t("cr.code.useBlocks")}</button>
        <button type="button" class="btn ghost sm" onclick={() => (confirmBack = false)}>{t("common.cancel")}</button>
      {:else}
        <button type="button" class="btn ghost sm" onclick={() => (confirmBack = true)}>{t("cr.code.goBack")}</button>
      {/if}
    </div>
    {#if showGenerated}
      {#if previewError}
        <p class="hint">{previewError}</p>
      {:else}
        <CodeEditor value={preview?.generated ?? ""} label={t("cr.code.generatedLabel")} readonly lines={18} />
      {/if}
    {/if}
  {:else}
    <p class="hint">
      {t("cr.code.intro")}
    </p>

    <details class="peek" bind:open={showLua}>
      <summary>
        <Icon name="chevron-right" size={14} />
        {t("cr.code.seeLua")}
      </summary>
      {#if previewError}
        <p class="hint">{t("cr.code.cantShow", { error: previewError })}</p>
      {:else if preview}
        <div class="peek-tools">
          <button type="button" class="btn ghost sm" onclick={() => void copy(preview?.current ?? "")}>
            <Icon name="copy" size={14} /> {t("common.copy")}
          </button>
        </div>
        <CodeEditor value={preview.current} label={t("cr.code.luaFor", { name: item.name || item.key })} readonly lines={22} testid="code-preview" />
      {:else}
        <p class="hint" role="status">{t("cr.code.building")}</p>
      {/if}
    </details>

    <div class="slot">
      <h4 class="slot-title" id="{id}-fields">{t("cr.code.extraFields")}</h4>
      <p class="hint">
        {#each t("cr.code.extraFieldsHint").split("`") as part, i (i)}{#if i % 2}<code>{part}</code>{:else}{part}{/if}{/each}
      </p>
      <CodeEditor
        value={code?.fields ?? ""}
        label={t("cr.code.extraFieldsLabel", { name: item.name || item.key })}
        slot="fields"
        lines={10}
        testid="code-fields"
        placeholder={"in_pool = function(self, args)\n  return true\nend,"}
        onchange={(v) => edit("fields", v)}
        onproblems={(p) => (problems = { ...problems, fields: p })}
      />
      {@render problemList("fields")}
    </div>

    <div class="slot">
      <div class="slot-head">
        <h4 class="slot-title" id="{id}-after">{t("cr.code.after")}</h4>
        <button type="button" class="btn ghost sm" onclick={insertWrap}>
          <Icon name="plus" size={14} /> {t("cr.code.addToCalculate")}
        </button>
      </div>
      <p class="hint">{#each t("cr.code.afterHint").split("`") as part, i (i)}{#if i % 2}<code>{part}</code>{:else}{part}{/if}{/each}</p>
      <CodeEditor
        value={code?.after ?? ""}
        label={t("cr.code.afterLabel", { name: item.name || item.key })}
        slot="after"
        lines={12}
        testid="code-after"
        placeholder={"obj.config.extra.bonus = 2"}
        onchange={(v) => edit("after", v)}
        onproblems={(p) => (problems = { ...problems, after: p })}
      />
      {@render problemList("after")}
    </div>

    <div class="eject">
      {#if confirmEject}
        <p class="confirm-text">
          {t("cr.code.confirmEject")}
        </p>
        <div class="row">
          <button type="button" class="btn red sm" disabled={ejecting} onclick={() => void eject()}>{t("cr.code.writeIt")}</button>
          <button type="button" class="btn ghost sm" onclick={() => (confirmEject = false)}>{t("common.cancel")}</button>
        </div>
      {:else}
        <button type="button" class="btn ghost sm" onclick={() => (confirmEject = true)}>
          <Icon name="code" size={14} /> {t("cr.code.writeThis")}
        </button>
      {/if}
    </div>
  {/if}
</section>

<style>
  .code-panel {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .head,
  .slot-head,
  .row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .head .section-title {
    margin: 0;
  }

  .slot-head {
    justify-content: space-between;
  }

  .mode {
    font-size: 0.72rem;
    color: var(--muted);
  }

  .mode.mixed {
    color: var(--blue-text);
    border-color: var(--blue-border);
    background: var(--blue-soft);
  }

  .mode.hand {
    color: var(--gold-text);
    border-color: var(--gold-border);
    background: var(--gold-soft);
  }

  .hint {
    margin: 0;
  }

  code {
    font-family: var(--font-mono);
    font-size: 0.85em;
    padding: 0.05em 0.3em;
    border-radius: 4px;
    background: var(--bg-subtle);
  }

  .slot {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .slot-title {
    margin: 0;
    font-size: 0.9rem;
    font-weight: 700;
  }

  .peek summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    font-weight: 600;
    color: var(--text-2);
    list-style: none;
    padding: 4px 0;
  }

  .peek summary::-webkit-details-marker {
    display: none;
  }

  .peek summary :global(svg) {
    transition: transform var(--dur-fast) var(--ease-out);
  }

  .peek[open] summary :global(svg) {
    transform: rotate(90deg);
  }

  .peek-tools {
    display: flex;
    justify-content: flex-end;
    margin: 4px 0;
  }

  .problems {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--red-text);
    font-size: 0.82rem;
  }

  .problems li {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .eject {
    border-top: 1px solid var(--line-subtle);
    padding-top: var(--space-3);
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: var(--space-2);
  }

  .confirm-text {
    margin: 0;
    color: var(--text-2);
    font-size: 0.88rem;
  }
</style>
