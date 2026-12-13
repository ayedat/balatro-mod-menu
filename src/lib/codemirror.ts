// CodeMirror setup for the creator's code view. Loaded lazily by
// CodeEditor.svelte, so the editor isn't in the main bundle.
import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap, type CompletionContext } from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  HighlightStyle,
  StreamLanguage,
  bracketMatching,
  foldGutter,
  foldKeymap,
  indentOnInput,
  indentUnit,
  syntaxHighlighting,
} from "@codemirror/language";
import { lua } from "@codemirror/legacy-modes/mode/lua";
import { lintGutter, linter, type Diagnostic } from "@codemirror/lint";
import { highlightSelectionMatches, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  placeholder as placeholderExt,
} from "@codemirror/view";
import { tags as t } from "@lezer/highlight";
import type { LuaProblem } from "./types";

export { Compartment, EditorState, EditorView };

const style = HighlightStyle.define([
  { tag: t.keyword, color: "var(--code-keyword)" },
  { tag: [t.string, t.special(t.string)], color: "var(--code-string)" },
  { tag: t.number, color: "var(--code-number)" },
  { tag: [t.bool, t.null, t.atom], color: "var(--code-number)" },
  { tag: t.comment, color: "var(--code-comment)", fontStyle: "italic" },
  { tag: [t.variableName, t.name], color: "var(--code-text)" },
  { tag: [t.standard(t.variableName), t.function(t.variableName)], color: "var(--code-builtin)" },
  { tag: [t.operator, t.punctuation, t.bracket], color: "var(--code-punct)" },
]);

const theme = EditorView.theme(
  {
    "&": {
      color: "var(--code-text)",
      backgroundColor: "var(--code-bg)",
      fontSize: "0.82rem",
      borderRadius: "var(--radius-sm)",
      border: "1px solid var(--line)",
    },
    "&.cm-focused": { outline: "2px solid var(--blue)", outlineOffset: "1px" },
    ".cm-scroller": {
      fontFamily: "var(--font-mono, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace)",
      lineHeight: "1.55",
    },
    ".cm-content": { caretColor: "var(--text)", padding: "8px 0" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--text)" },
    "&.cm-focused .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection": {
      backgroundColor: "rgb(75 156 245 / 0.28)",
    },
    ".cm-gutters": {
      backgroundColor: "var(--code-gutter)",
      color: "var(--muted)",
      border: "none",
      borderRight: "1px solid var(--line-subtle)",
    },
    ".cm-activeLine": { backgroundColor: "rgb(255 255 255 / 0.035)" },
    ".cm-activeLineGutter": { backgroundColor: "rgb(255 255 255 / 0.05)", color: "var(--text-2)" },
    ".cm-matchingBracket": { backgroundColor: "rgb(242 185 59 / 0.22)", outline: "none" },
    ".cm-placeholder": { color: "var(--muted)" },
    ".cm-tooltip": {
      backgroundColor: "var(--surface-elevated)",
      border: "1px solid var(--line-hi)",
      color: "var(--text)",
      borderRadius: "var(--radius-sm)",
    },
    ".cm-tooltip-autocomplete > ul > li[aria-selected]": {
      backgroundColor: "var(--blue-soft)",
      color: "var(--text)",
    },
    ".cm-diagnostic-error": { borderLeftColor: "var(--red)" },
    ".cm-lintRange-error": {
      backgroundImage: "none",
      textDecoration: "underline wavy var(--red)",
      textUnderlineOffset: "3px",
    },
    ".cm-foldPlaceholder": { backgroundColor: "var(--surface-elevated)", border: "none", color: "var(--muted)" },
  },
  { dark: true },
);

// Words worth suggesting while writing Steamodded code. Not exhaustive.
const WORDS: { label: string; type: string; info?: string }[] = [
  ...["and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while"].map((label) => ({ label, type: "keyword" })),
  { label: "obj", type: "variable", info: "the item SMODS made (in \"run after\")" },
  { label: "card.ability.extra", type: "property", info: "this card's own numbers (config.extra)" },
  { label: "context.joker_main", type: "property", info: "the main scoring step" },
  { label: "context.individual", type: "property", info: "a single card is scored or held" },
  { label: "context.cardarea", type: "property" },
  { label: "context.other_card", type: "property" },
  { label: "context.before", type: "property" },
  { label: "context.after", type: "property" },
  { label: "context.repetition", type: "property" },
  { label: "context.discard", type: "property" },
  { label: "context.setting_blind", type: "property" },
  { label: "context.end_of_round", type: "property" },
  { label: "context.blueprint", type: "property" },
  { label: "context.scoring_name", type: "property" },
  { label: "context.full_hand", type: "property" },
  { label: "context.scoring_hand", type: "property" },
  { label: "SMODS.calculate_effect", type: "function" },
  { label: "SMODS.pseudorandom_probability", type: "function" },
  { label: "SMODS.add_card", type: "function" },
  { label: "SMODS.destroy_cards", type: "function" },
  { label: "SMODS.current_mod", type: "property" },
  { label: "G.GAME", type: "property" },
  { label: "G.jokers.cards", type: "property" },
  { label: "G.hand.cards", type: "property" },
  { label: "G.play", type: "property" },
  { label: "G.E_MANAGER:add_event", type: "function" },
  { label: "Event", type: "function" },
  { label: "ease_dollars", type: "function" },
  { label: "pseudorandom", type: "function" },
  { label: "localize", type: "function" },
  { label: "chips", type: "property", info: "return { chips = n }" },
  { label: "mult", type: "property", info: "return { mult = n }" },
  { label: "xmult", type: "property", info: "return { xmult = n }" },
  { label: "dollars", type: "property", info: "return { dollars = n }" },
  { label: "message", type: "property" },
];

function complete(ctx: CompletionContext) {
  const word = ctx.matchBefore(/[\w.:]+/);
  if (!word || (word.from === word.to && !ctx.explicit)) return null;
  return { from: word.from, options: WORDS, validFor: /^[\w.:]*$/ };
}

export interface EditorOptions {
  doc: string;
  readonly: Compartment;
  readonlyValue: boolean;
  label: string;
  placeholder?: string;
  check?: (code: string) => Promise<LuaProblem[]>;
  onchange: (doc: string) => void;
}

export function problemsToDiagnostics(view: EditorView, problems: LuaProblem[]): Diagnostic[] {
  const doc = view.state.doc;
  return problems.map((p) => {
    const line = doc.line(Math.min(Math.max(1, p.line), doc.lines));
    const from = Math.min(line.from + Math.max(0, p.col - 1), line.to);
    const to = from < line.to ? Math.min(line.to, from + 1) : from;
    return { from, to: Math.max(to, from), severity: "error", message: p.message };
  });
}

export function makeState(o: EditorOptions): EditorState {
  const extensions: Extension[] = [
    lineNumbers(),
    highlightActiveLineGutter(),
    highlightSpecialChars(),
    history(),
    foldGutter(),
    drawSelection(),
    indentOnInput(),
    indentUnit.of("  "),
    EditorState.tabSize.of(2),
    StreamLanguage.define(lua),
    syntaxHighlighting(style),
    bracketMatching(),
    closeBrackets(),
    autocompletion({ override: [complete] }),
    highlightActiveLine(),
    highlightSelectionMatches(),
    keymap.of([
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...searchKeymap,
      ...historyKeymap,
      ...foldKeymap,
      ...completionKeymap,
      indentWithTab,
    ]),
    theme,
    o.readonly.of([EditorState.readOnly.of(o.readonlyValue), EditorView.editable.of(!o.readonlyValue)]),
    EditorView.contentAttributes.of({ "aria-label": o.label }),
    EditorView.updateListener.of((u) => {
      if (u.docChanged) o.onchange(u.state.doc.toString());
    }),
  ];
  if (o.placeholder) extensions.push(placeholderExt(o.placeholder));
  if (o.check) {
    const check = o.check;
    extensions.push(lintGutter());
    extensions.push(
      linter(
        async (view) => {
          const text = view.state.doc.toString();
          const problems = await check(text);
          // the doc may have moved on while the check ran
          if (view.state.doc.toString() !== text) return [];
          return problemsToDiagnostics(view, problems);
        },
        { delay: 400 },
      ),
    );
  }
  return EditorState.create({ doc: o.doc, extensions });
}

export function readonlyExt(value: boolean): Extension {
  return [EditorState.readOnly.of(value), EditorView.editable.of(!value)];
}
