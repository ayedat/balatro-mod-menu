# Translations

The app's text lives in `src/lib/i18n/locales/`. `en.ts` is the source; every other file only lists the keys it translates, and anything missing falls back to English.

## Fix or add a translation

1. Open the language file, e.g. `src/lib/i18n/locales/es.ts`.
2. Find the key (search `en.ts` for the English text to get its key).
3. Keep `{placeholders}` exactly as they are. They get filled in with names, numbers, etc.
4. Run `pnpm check` to catch typos in key names.

## Plurals

Keys ending in `_one`, `_few`, `_many`, `_other` are plural forms picked with `Intl.PluralRules`. English needs `_one` + `_other`; Polish and Russian also use `_few` + `_many`; Chinese, Japanese and Korean only need `_other`.

## Add a new language

1. Copy `es.ts` to `<code>.ts` (e.g. `tr.ts`) and translate it.
2. Add it to `LOCALES` and `loaders` in `src/lib/i18n/index.svelte.ts`.

## Not translated (yet)

- The Create tab (joker creator). It's being reworked, so it gets translated after.
- Messages that come from the Rust side (health-check issues, raw error text, backup labels).
- Mod names and descriptions, which stay in the author's language.
