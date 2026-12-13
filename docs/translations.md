# Translations

The app's text lives in `src/lib/i18n/locales/`. `en.ts` is the source; every other file only lists the keys it translates, and anything missing falls back to English.

The Create tab (mod creator) has its own files in `src/lib/i18n/locales/create/`, one per language, with `create/en.ts` as the source. Each language file spreads its `create/` file in at the end, so it's one dictionary at runtime. Its keys start with `cr.`.

## Fix or add a translation

1. Open the language file, e.g. `src/lib/i18n/locales/es.ts`.
2. Find the key (search `en.ts` for the English text to get its key).
3. Keep `{placeholders}` exactly as they are. They get filled in with names, numbers, etc.
4. Run `pnpm check` to catch typos in key names.

## Plurals

Keys ending in `_one`, `_few`, `_many`, `_other` are plural forms picked with `Intl.PluralRules`. English needs `_one` + `_other`; Polish and Russian also use `_few` + `_many`; Chinese, Japanese and Korean only need `_other`.

## Add a new language

1. Copy `es.ts` to `<code>.ts` (e.g. `tr.ts`) and translate it.
2. Copy `create/es.ts` to `create/<code>.ts`, translate it, and point the `import create` line in `<code>.ts` at it.
3. Add it to `LOCALES` and `loaders` in `src/lib/i18n/index.svelte.ts`.

## Create tab lists

Fixed lists in the creator (triggers, effects, poker hands, sounds, starter blurbs...) keep their English labels in `creator.ts`, `runSetup.ts`, `inRun.ts` and `cards.ts`, because generated Lua uses them. The UI looks up a `cr.<group>.<id>` key for each one through `src/lib/creatorLabels.ts` and falls back to the English label. New list items need a key in `create/en.ts` (e.g. `cr.trigger.<id>`, `cr.tpl.<template id>`).

Game terms (Mult, Chips, hand names, Tarot, Spectral...) follow the words the game uses in that language where we know them.

## Not translated (yet)

- Text that ends up inside a generated mod (auto descriptions, the card preview text, template item names). It's in-game text, so it stays as written.
- Build warnings and field errors from the creator's checks, and vanilla item names in the item pickers.
- Messages that come from the Rust side (health-check issues, raw error text, backup labels).
- Mod names and descriptions, which stay in the author's language.
