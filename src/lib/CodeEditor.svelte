<script lang="ts">
  // A Lua editor (CodeMirror 6, loaded on first use) with syntax colours and,
  // when `slot` is set, a live syntax check from the backend.
  import { onMount } from "svelte";
  import { api } from "./api";
  import type { CodeSlot, LuaProblem } from "./types";

  type Cm = typeof import("./codemirror");

  interface Props {
    value: string;
    label: string;
    readonly?: boolean;
    /** Set to syntax-check as this kind of chunk. */
    slot?: CodeSlot | null;
    placeholder?: string;
    /** Rough height in lines before it scrolls. */
    lines?: number;
    testid?: string;
    onchange?: (value: string) => void;
    onproblems?: (problems: LuaProblem[]) => void;
  }

  let {
    value = $bindable(""),
    label,
    readonly = false,
    slot = null,
    placeholder = "",
    lines = 10,
    testid,
    onchange,
    onproblems,
  }: Props = $props();

  let host: HTMLDivElement | undefined = $state();
  let cm: Cm | null = null;
  let view: import("@codemirror/view").EditorView | null = null;
  let readonlyBox: import("@codemirror/state").Compartment | null = null;
  let ready = $state(false);
  let failed = $state(false);

  async function check(code: string): Promise<LuaProblem[]> {
    if (!slot) return [];
    let problems: LuaProblem[] = [];
    try {
      problems = await api.creatorCheckLua(code, slot);
    } catch {
      problems = [];
    }
    onproblems?.(problems);
    return problems;
  }

  onMount(() => {
    let dead = false;
    void import("./codemirror")
      .then((mod) => {
        if (dead || !host) return;
        cm = mod;
        readonlyBox = new mod.Compartment();
        view = new mod.EditorView({
          parent: host,
          state: mod.makeState({
            doc: value,
            readonly: readonlyBox,
            readonlyValue: readonly,
            label,
            placeholder,
            check: slot ? check : undefined,
            onchange: (doc) => {
              value = doc;
              onchange?.(doc);
            },
          }),
        });
        ready = true;
        if (slot && !value.trim()) onproblems?.([]);
      })
      .catch(() => {
        failed = true;
      });
    return () => {
      dead = true;
      view?.destroy();
      view = null;
    };
  });

  // outside changes (switching items, refreshed preview) replace the text
  $effect(() => {
    const next = value;
    if (!view) return;
    const cur = view.state.doc.toString();
    if (next !== cur) {
      view.dispatch({ changes: { from: 0, to: cur.length, insert: next } });
    }
  });

  $effect(() => {
    const ro = readonly;
    if (!view || !cm || !readonlyBox) return;
    view.dispatch({ effects: readonlyBox.reconfigure(cm.readonlyExt(ro)) });
  });
</script>

<div
  class="code-editor"
  class:readonly
  style="--lines: {lines}"
  data-testid={testid}
  data-ready={ready ? "1" : undefined}
>
  <div class="host" bind:this={host}></div>
  {#if failed}
    <!-- fallback if the editor chunk can't load -->
    <textarea
      class="fallback"
      aria-label={label}
      readonly={readonly}
      spellcheck="false"
      bind:value
      oninput={() => onchange?.(value)}
    ></textarea>
  {:else if !ready}
    <pre class="fallback loading" aria-hidden="true">{value || " "}</pre>
  {/if}
</div>

<style>
  .code-editor {
    position: relative;
    min-width: 0;
  }

  .host :global(.cm-editor) {
    max-height: calc(var(--lines) * 1.55em + 24px);
    min-height: 4.6em;
  }

  .host :global(.cm-scroller) {
    overflow: auto;
  }

  .readonly .host :global(.cm-editor) {
    max-height: calc(var(--lines) * 1.55em + 24px);
  }

  .fallback {
    width: 100%;
    min-height: 6em;
    max-height: calc(var(--lines) * 1.55em + 24px);
    margin: 0;
    padding: 8px 12px;
    font-family: var(--font-mono);
    font-size: 0.82rem;
    line-height: 1.55;
    color: var(--code-text);
    background: var(--code-bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    overflow: auto;
    white-space: pre;
  }

  .loading {
    opacity: 0.7;
  }
</style>
