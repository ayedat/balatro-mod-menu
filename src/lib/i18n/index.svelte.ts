/**
 * Tiny i18n layer: English strings live in `locales/en.ts` and are the source
 * of truth (their keys are type-checked). Other languages are loaded on demand
 * and fall back to English for any key they don't have yet.
 *
 * Use `t("key")` or `t("key", { name: "x" })` anywhere: it reads reactive
 * state, so templates re-render when the language changes.
 *
 * Plurals: give a key `_one` / `_few` / `_many` / `_other` variants and call
 * `t("base", { count })`. The right form is picked with Intl.PluralRules.
 */
import en, { type Messages } from "./locales/en";

export type MessageKey = keyof Messages;
type PluralBase<K> = K extends `${infer B}_other` ? B : never;
export type TKey = MessageKey | PluralBase<MessageKey>;
export type Params = Record<string, string | number>;
/** Extra plural forms some languages need (Polish, Russian...). */
type PluralKey = `${PluralBase<MessageKey>}_${"zero" | "two" | "few" | "many"}`;
export type Dictionary = Partial<Record<MessageKey | PluralKey, string>>;

export type LocaleInfo = {
  code: string;
  /** Name in its own language, shown in the picker. */
  name: string;
  /** English name, shown as a hint. */
  english: string;
};

/** Every language the app ships. Keep `code` in sync with `loaders`. */
export const LOCALES: LocaleInfo[] = [
  { code: "en", name: "English", english: "English" },
  { code: "es", name: "Español", english: "Spanish" },
  { code: "pt-BR", name: "Português (Brasil)", english: "Portuguese (Brazil)" },
  { code: "fr", name: "Français", english: "French" },
  { code: "de", name: "Deutsch", english: "German" },
  { code: "it", name: "Italiano", english: "Italian" },
  { code: "pl", name: "Polski", english: "Polish" },
  { code: "ru", name: "Русский", english: "Russian" },
  { code: "zh-CN", name: "简体中文", english: "Chinese (Simplified)" },
  { code: "ja", name: "日本語", english: "Japanese" },
  { code: "ko", name: "한국어", english: "Korean" },
];

const loaders: Record<string, () => Promise<{ default: Dictionary }>> = {
  es: () => import("./locales/es"),
  "pt-BR": () => import("./locales/pt-BR"),
  fr: () => import("./locales/fr"),
  de: () => import("./locales/de"),
  it: () => import("./locales/it"),
  pl: () => import("./locales/pl"),
  ru: () => import("./locales/ru"),
  "zh-CN": () => import("./locales/zh-CN"),
  ja: () => import("./locales/ja"),
  ko: () => import("./locales/ko"),
};

const STORAGE_KEY = "bmm.locale";
/** Stored value meaning "follow the system language". */
export const SYSTEM = "system";

function storageGet(): string | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(STORAGE_KEY) : null;
  } catch {
    return null;
  }
}

function storageSet(value: string) {
  try {
    if (typeof localStorage !== "undefined") localStorage.setItem(STORAGE_KEY, value);
  } catch {
    /* private mode etc. */
  }
}

/** Best supported locale for a list of BCP-47 tags (e.g. navigator.languages). */
export function matchLocale(tags: readonly string[]): string {
  const codes = LOCALES.map((l) => l.code);
  for (const raw of tags) {
    const tag = raw.toLowerCase();
    const exact = codes.find((c) => c.toLowerCase() === tag);
    if (exact) return exact;
    const base = tag.split("-")[0];
    // pt-PT, pt → pt-BR; zh-*, zh → zh-CN (only variant we ship).
    const sameBase = codes.find((c) => c.toLowerCase().split("-")[0] === base);
    if (sameBase) return sameBase;
  }
  return "en";
}

function systemLocale(): string {
  if (typeof navigator === "undefined") return "en";
  const tags = navigator.languages?.length ? navigator.languages : [navigator.language ?? "en"];
  return matchLocale(tags);
}

class I18n {
  /** What the user picked: a locale code or "system". */
  choice = $state<string>(SYSTEM);
  /** The locale actually in use. */
  locale = $state<string>("en");
  dict = $state.raw<Dictionary>(en);
  #plural = new Intl.PluralRules("en");
  #req = 0;

  constructor() {
    const stored = storageGet();
    if (stored && (stored === SYSTEM || LOCALES.some((l) => l.code === stored))) this.choice = stored;
    void this.#apply(this.choice === SYSTEM ? systemLocale() : this.choice);
  }

  /** Change language. Pass "system" to follow the OS language. */
  async set(choice: string) {
    this.choice = choice;
    storageSet(choice);
    await this.#apply(choice === SYSTEM ? systemLocale() : choice);
  }

  async #apply(code: string) {
    const req = ++this.#req;
    let dict: Dictionary = en;
    if (code !== "en" && loaders[code]) {
      try {
        dict = (await loaders[code]()).default;
      } catch {
        code = "en";
      }
    } else {
      code = "en";
    }
    if (req !== this.#req) return;
    this.dict = dict;
    this.locale = code;
    this.#plural = new Intl.PluralRules(code);
    if (typeof document !== "undefined") document.documentElement.lang = code;
  }

  t(key: TKey, params?: Params): string {
    const dict = this.dict;
    let msg: string | undefined;
    if (params && typeof params.count === "number") {
      const form = this.#plural.select(params.count);
      msg =
        dict[`${key}_${form}` as MessageKey] ??
        dict[`${key}_other` as MessageKey] ??
        (en as Record<string, string>)[`${key}_${new Intl.PluralRules("en").select(params.count)}`] ??
        (en as Record<string, string>)[`${key}_other`];
    }
    msg ??= dict[key as MessageKey] ?? (en as Record<string, string>)[key] ?? key;
    if (!params) return msg;
    return msg.replace(/\{(\w+)\}/g, (m, name: string) => {
      const v = params[name];
      if (v === undefined) return m;
      return typeof v === "number" ? this.number(v) : v;
    });
  }

  number(n: number, opts?: Intl.NumberFormatOptions): string {
    try {
      return new Intl.NumberFormat(this.locale, opts).format(n);
    } catch {
      return String(n);
    }
  }

  date(d: Date | number, opts?: Intl.DateTimeFormatOptions): string {
    try {
      return new Intl.DateTimeFormat(this.locale, opts).format(d);
    } catch {
      return new Date(d).toString();
    }
  }

  /** "a, b and c" in the current language. */
  list(items: string[], type: "conjunction" | "disjunction" = "conjunction"): string {
    try {
      return new Intl.ListFormat(this.locale, { type }).format(items);
    } catch {
      return items.join(", ");
    }
  }
}

export const i18n = new I18n();

/** Translate a key. Reactive inside components. */
export function t(key: TKey, params?: Params): string {
  return i18n.t(key, params);
}

/**
 * Split a translated string around one placeholder, so markup (like <strong>)
 * can go in between: `{#const [a, b] = tSplit("x", "name")}{a}<b>..</b>{b}`.
 */
export function tSplit(key: TKey, slot: string, params?: Params): [string, string] {
  const s = i18n.t(key, params);
  const mark = `{${slot}}`;
  const i = s.indexOf(mark);
  return i < 0 ? [s, ""] : [s.slice(0, i), s.slice(i + mark.length)];
}

/** Translate a key built at runtime (e.g. from a backend id), or use `fallback` if there's no such key. */
export function tOr(key: string, fallback: string, params?: Params): string {
  if (!(key in en)) return fallback;
  return i18n.t(key as MessageKey, params);
}
