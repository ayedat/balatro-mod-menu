// App-wide keyboard shortcuts. The page wires these up; the help overlay lists them.
import { h, type HelpKey } from "./help-strings";

export const isMac =
  typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

/** "Ctrl" on Windows/Linux, "⌘" on a Mac. */
export const modKey = isMac ? "⌘" : "Ctrl";

export type ShortcutAction =
  | { kind: "search" }
  | { kind: "tab"; index: number }
  | { kind: "refresh" }
  | { kind: "play" }
  | { kind: "settings" }
  | { kind: "help" };

/** True when the key press is going into a text field, so plain letters must be left alone. */
export function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;
  const tag = target.tagName;
  if (tag === "TEXTAREA" || tag === "SELECT") return true;
  if (tag !== "INPUT") return false;
  const type = (target as HTMLInputElement).type;
  return !["checkbox", "radio", "button", "submit", "reset", "range", "color", "file"].includes(type);
}

/** Map a key press to an app action, or null to let it through. */
export function matchShortcut(e: KeyboardEvent): ShortcutAction | null {
  if (e.defaultPrevented || e.isComposing || e.repeat) return null;
  const mod = isMac ? e.metaKey : e.ctrlKey;
  const otherMod = isMac ? e.ctrlKey : e.metaKey;
  if (otherMod) return null;

  if (mod && !e.altKey) {
    const k = e.key.toLowerCase();
    if (!e.shiftKey && k === "k") return { kind: "search" };
    if (!e.shiftKey && k === "f") return { kind: "search" };
    if (!e.shiftKey && k === "r") return { kind: "refresh" };
    if (!e.shiftKey && k === "p") return { kind: "play" };
    if (!e.shiftKey && e.key === ",") return { kind: "settings" };
    if (!e.shiftKey && /^Digit[1-9]$/.test(e.code)) return { kind: "tab", index: Number(e.code.slice(5)) - 1 };
    if (e.key === "/" || e.key === "?") return { kind: "help" };
    return null;
  }

  if (e.altKey || mod) return null;
  if (e.key === "F5") return { kind: "refresh" };
  if (isTyping(e.target)) return null;
  if (e.key === "?") return { kind: "help" };
  if (e.key === "/" && !e.shiftKey) return { kind: "search" };
  return null;
}

export interface ShortcutRow {
  keys: string[][];
  label: string;
}

export interface ShortcutGroup {
  title: string;
  rows: ShortcutRow[];
}

/** Rows for the help overlay. `tabs` are the tab labels in order. */
export function shortcutGroups(tabs: string[]): ShortcutGroup[] {
  const m = modKey;
  // The last tab is Settings, which also has the usual Ctrl+, shortcut.
  const tabRows: ShortcutRow[] = tabs.map((label, i) => ({
    keys: i === tabs.length - 1 ? [[m, String(i + 1)], [m, ","]] : [[m, String(i + 1)]],
    label: h("keys.tab", { tab: label }),
  }));
  const row = (label: HelpKey, ...keys: string[][]): ShortcutRow => ({ keys, label: h(label) });
  return [
    {
      title: h("keys.group.nav"),
      rows: [
        row("keys.search", [m, "K"], ["/"]),
        ...tabRows,
        row("keys.tabArrows", ["←"], ["→"]),
      ],
    },
    {
      title: h("keys.group.actions"),
      rows: [row("keys.refresh", [m, "R"], ["F5"]), row("keys.play", [m, "P"]), row("keys.help", ["?"])],
    },
    {
      title: h("keys.group.dialogs"),
      rows: [
        row("keys.escape", ["Esc"]),
        row("keys.tabKey", ["Tab"], ["Shift", "Tab"]),
        row("keys.enter", ["Enter"]),
        row("keys.skip", ["Tab"]),
      ],
    },
  ];
}
