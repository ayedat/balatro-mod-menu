// In-browser stand-ins for the Rust code view (crates/mm-core/src/creator/code.rs),
// used by the mock backend and its UI tests. The real app checks Lua with
// full_moon; this is only a rough block/bracket/string balance check.
import type { CodeSlot, ItemCode, LuaProblem } from "./types";

function fieldStart(line: string): string | null {
  const m = line.match(/^ {2}([A-Za-z_][A-Za-z0-9_]*)\s*=(?!=)/);
  return m ? m[1] : null;
}

function fieldNames(fields: string): string[] {
  const names: string[] = [];
  let depth = 0;
  for (const raw of fields.split("\n")) {
    const line = raw.replace(/--.*$/, "");
    if (depth === 0) {
      const m = line.match(/^\s*([A-Za-z_][A-Za-z0-9_]*)\s*=(?!=)/);
      if (m) names.push(m[1]);
    }
    depth += (line.match(/\b(function|do|then)\b|[({[]/g) ?? []).length;
    depth -= (line.match(/\bend\b|[)}\]]/g) ?? []).length;
    depth -= (line.match(/\belseif\b/g) ?? []).length;
    if (depth < 0) depth = 0;
  }
  return names;
}

/** Mirror of `apply_addons`: same shape, close enough for previews. */
export function applyCodePreview(lines: string[], code?: ItemCode | null): string[] {
  if (!code) return lines;
  if (code.lua != null) return code.lua.trimEnd().split("\n");
  const fields = code.fields?.trim() ? code.fields : "";
  const after = code.after?.trim() ? code.after : "";
  if (!fields && !after) return lines;
  const out = [...lines];
  let close = -1;
  for (let i = out.length - 1; i >= 0; i--) if (out[i] === "}") { close = i; break; }
  let open = -1;
  for (let i = close - 1; i >= 0; i--) if (out[i].startsWith("SMODS.") && out[i].endsWith("{")) { open = i; break; }
  if (open < 0 || close < 0) return lines;
  if (fields) {
    const replaced = new Set(fieldNames(fields).filter((k) => k !== "key"));
    let i = open + 1;
    while (i < close) {
      const name = fieldStart(out[i]);
      if (name && replaced.has(name)) {
        let end = i + 1;
        while (end < close && (out[end].trim() === "" || !out[end].startsWith("  ") || out[end].startsWith("   ") || (!fieldStart(out[end]) && !out[end].trimStart().startsWith("--")))) end++;
        out.splice(i, end - i);
        close -= end - i;
      } else i++;
    }
    const prev = out[close - 1]?.trimEnd() ?? "";
    if (prev && !/[,;{]$/.test(prev)) out[close - 1] = `${prev},`;
    const add = ["  -- your fields", ...fields.trimEnd().split("\n").map((l) => (l.trim() ? `  ${l}` : l))];
    out.splice(close, 0, ...add);
    close += add.length;
  }
  if (!after) return out;
  const wrapped = ["do"];
  out.slice(0, close + 1).forEach((l, i) => {
    wrapped.push(l ? `  ${i === open ? "local obj = " : ""}${l}` : "");
  });
  wrapped.push("  if obj then", "    -- your code", ...after.trimEnd().split("\n").map((l) => (l.trim() ? `    ${l}` : l)), "  end", "end");
  return wrapped;
}

type Opener = { word: string; line: number };

const PAIRS: Record<string, string[]> = {
  end: ["function", "if", "do"],
  until: ["repeat"],
  ")": ["("],
  "}": ["{"],
  "]": ["["],
};

/** Rough syntax check: unclosed strings/comments and unbalanced blocks. */
export function roughLuaCheck(code: string, slot: CodeSlot): LuaProblem[] {
  if (!code.trim()) return [];
  const prefix = slot === "fields" ? "return {\n" : slot === "after" ? "return function(obj)\n" : "";
  const suffix = slot === "fields" ? "\n}" : slot === "after" ? "\nend" : "";
  const src = prefix + code + suffix;
  const offset = prefix ? 1 : 0;
  const lineCount = code.split("\n").length;
  const at = (line: number, message: string): LuaProblem[] => {
    let l = line - offset;
    if (l < 1) l = 1;
    if (l > lineCount) l = lineCount;
    return [{ line: l, col: 1, message }];
  };
  const stack: Opener[] = [];
  let line = 1;
  let i = 0;
  const longClose = (start: number): number => {
    const m = src.slice(start).match(/^\[(=*)\[/);
    if (!m) return -1;
    const end = src.indexOf(`]${m[1]}]`, start + m[0].length);
    return end < 0 ? -2 : end + m[1].length + 2;
  };
  while (i < src.length) {
    const c = src[i];
    if (c === "\n") { line++; i++; continue; }
    if (c === "-" && src[i + 1] === "-") {
      const lc = longClose(i + 2);
      if (lc === -2) return at(line, "unclosed long comment");
      if (lc >= 0) { line += (src.slice(i, lc).match(/\n/g) ?? []).length; i = lc; continue; }
      while (i < src.length && src[i] !== "\n") i++;
      continue;
    }
    if (c === '"' || c === "'") {
      const start = line;
      i++;
      while (i < src.length && src[i] !== c) {
        if (src[i] === "\\") i++;
        else if (src[i] === "\n") return at(start, "unfinished string");
        i++;
      }
      if (i >= src.length) return at(start, "unfinished string");
      i++;
      continue;
    }
    if (c === "[") {
      const lc = longClose(i);
      if (lc === -2) return at(line, "unfinished long string");
      if (lc >= 0) { line += (src.slice(i, lc).match(/\n/g) ?? []).length; i = lc; continue; }
    }
    if (/[A-Za-z_]/.test(c)) {
      let j = i;
      while (j < src.length && /[A-Za-z0-9_]/.test(src[j])) j++;
      const word = src.slice(i, j);
      i = j;
      if (word === "function" || word === "if" || word === "do" || word === "repeat") stack.push({ word, line });
      else if (word === "end" || word === "until") {
        const top = stack.pop();
        if (!top || !PAIRS[word].includes(top.word)) return at(line, `unexpected \`${word}\``);
      }
      continue;
    }
    if (c === "(" || c === "{" || c === "[") stack.push({ word: c, line });
    else if (c === ")" || c === "}" || c === "]") {
      const top = stack.pop();
      if (!top || !PAIRS[c].includes(top.word)) return at(line, `unexpected \`${c}\``);
    }
    i++;
  }
  const open = stack.pop();
  if (open) return at(lineCount + offset, `\`${open.word}\` on line ${Math.max(1, open.line - offset)} is never closed`);
  return [];
}
