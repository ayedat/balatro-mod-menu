# joker creator (spec v1)

A new **Create** tab where people make their own jokers without writing Lua.
The app turns what they build into a normal Steamodded mod, installs it into
the Mods folder, and can export it as a zip to share.

Two people build this at once: **core** (Rust: `crates/mm-core`, `src-tauri`)
and **ui** (Svelte: `src/`). This file is the contract between them. Don't
change a type or command here without changing both sides.

Rules for everyone:
- Don't copy Balatro's art, text or Lua. Steamodded's public API is fine.
- Keep the existing look (`src/app.css` tokens, `Icon.svelte`, `.btn` etc).
- CI must pass: `pnpm check`, `pnpm build`, `cargo test --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`.

## scope of v1

In: make mods that hold one or more jokers. Per joker: name, rarity, cost,
compat flags, art (upload or a generated placeholder), effects built from
blocks, description (auto from effects, or custom). Save projects, install to
game, uninstall, export zip, view generated code, a few starter templates.

Out (later): consumables/decks/vouchers, scaling jokers ("gains +1 mult each
time"), a pixel art editor, importing someone else's zip back into the editor.

## data model

Same JSON on both sides (serde `snake_case`, TS types in `src/lib/types.ts`).

```ts
type CreatorMod = {
  id: string;            // stable id, "[a-z0-9_]{1,32}", made from the name on create, never changes
  name: string;          // "My Jokers"
  author: string;        // "ayedat"
  description: string;   // shown in steamodded's mod list
  version: string;       // "1.0.0"
  prefix: string;        // steamodded prefix, "[a-z][a-z0-9]{1,9}", unique-ish, default from name
  badge_colour: string;  // hex "RRGGBB" without '#', default "E5484D"
  jokers: CustomJoker[];
  created_at: number;    // unix seconds
  updated_at: number;
};

type CustomJoker = {
  key: string;           // "[a-z0-9_]{1,32}", unique inside the mod, made from the name
  name: string;
  rarity: 1 | 2 | 3 | 4; // common, uncommon, rare, legendary
  cost: number;          // 1..=50
  blueprint_compat: boolean;
  eternal_compat: boolean;
  perishable_compat: boolean;
  description: string[]; // lines, balatro text tags allowed ({C:mult}...{})
  description_auto: boolean; // ui regenerates `description` from rules while true
  placeholder: { bg: string; fg: string; glyph: string }; // used to draw art when there's no upload
  has_art: boolean;      // true once art pngs were saved for this joker
  rules: Rule[];
};

type Rule = { trigger: Trigger; conditions: Condition[]; effects: Effect[] };

type Trigger =
  | "hand_scored"      // once per played hand, after cards score   (context.joker_main)
  | "card_scored"      // each scoring card                         (context.individual, G.play)
  | "card_held"        // each card held in hand while scoring      (context.individual, G.hand, not end_of_round)
  | "retrigger_scored" // retrigger scoring cards                   (context.repetition, G.play)
  | "card_discarded"   // each discarded card                       (context.discard)
  | "blind_selected"   // when a blind is selected                  (context.setting_blind)
  | "end_of_round";    // cash out                                  (calc_dollar_bonus)

type Condition =
  | { kind: "hand_type"; hand: PokerHand; mode: "is" | "contains" }
  | { kind: "card_suit"; suit: "Spades" | "Hearts" | "Clubs" | "Diamonds" }
  | { kind: "card_rank"; ranks: number[] }      // 2..14 (11 J, 12 Q, 13 K, 14 A)
  | { kind: "card_face" }
  | { kind: "hand_size"; op: "lte" | "gte"; n: number } // cards played, 1..5
  | { kind: "no_discards_left" }
  | { kind: "chance"; one_in: number };         // 2..1000, uses game probabilities (oops all 6s works)

type PokerHand = "High Card" | "Pair" | "Two Pair" | "Three of a Kind" | "Straight" | "Flush"
  | "Full House" | "Four of a Kind" | "Straight Flush" | "Five of a Kind" | "Flush House" | "Flush Five";

type Effect =
  | { kind: "chips"; amount: number }        // +chips
  | { kind: "mult"; amount: number }         // +mult
  | { kind: "xmult"; amount: number }        // xmult, > 1 usually, must be > 0
  | { kind: "dollars"; amount: number }      // +$
  | { kind: "repetitions"; amount: number }; // retriggers, 1..10
```

Which blocks fit which trigger (ui only offers these, core rejects others):

| trigger | conditions | effects |
|---|---|---|
| hand_scored | hand_type, hand_size, no_discards_left, chance | chips, mult, xmult, dollars |
| card_scored | card_suit, card_rank, card_face, hand_type, chance | chips, mult, xmult, dollars |
| card_held | card_suit, card_rank, card_face, chance | chips, mult, xmult |
| retrigger_scored | card_suit, card_rank, card_face, hand_type | repetitions |
| card_discarded | card_suit, card_rank, card_face, chance | dollars |
| blind_selected | chance | dollars |
| end_of_round | no_discards_left | dollars |

All conditions in a rule must hold (AND). A joker with no rules is allowed
(does nothing) but the ui warns. Several rules with the same trigger are
merged: chips/mult/dollars/repetitions add up, xmult multiplies.

## commands (tauri, `src/lib/api.ts`)

Projects live in `<config_dir>/balatro-mod-menu/creator/<id>/project.json`,
art in `.../creator/<id>/art/<joker_key>.png` (71x95) and `<joker_key>@2x.png`
(142x190).

| command | args | returns |
|---|---|---|
| `creator_list` | | `CreatorMod[]` (newest `updated_at` first) |
| `creator_save` | `mod: CreatorMod` | `CreatorMod` (validated + normalised, `updated_at` bumped). Error string on bad input, naming the field. |
| `creator_delete` | `id` | `void` (also uninstalls it) |
| `creator_set_art` | `id, jokerKey, png1x: string, png2x: string` (base64, no data: prefix) | `void`, sets `has_art` |
| `creator_get_art` | `id, jokerKey` | `string \| null` (data url of the 2x png) |
| `creator_build` | `mod: CreatorMod` | `{ main_lua: string, manifest_json: string, warnings: string[] }` (for "view code", no files written) |
| `creator_install` | `id` | `{ folder: string }` writes the mod into the Mods folder |
| `creator_uninstall` | `id` | `void` |
| `creator_status` | `id` | `{ installed: boolean, folder: string \| null, outdated: boolean }` (outdated = project changed since install) |
| `creator_export` | `id` | `{ path: string }` zip written to the same place setup backups go, then revealed in the file manager |

Renaming a joker key or deleting a joker also renames/deletes its art files
(core handles it in `creator_save`).

The ui must also implement all of these in `src/lib/mock.ts` so `pnpm dev`
in a browser works (keep projects in memory, art as data urls).

## generated mod

Folder in Mods: `<sanitised mod name>` (fall back to `<id>`), plus a marker
file `.bmm-creator.json` `{ "id": "...", "hash": "<hash of project.json at install>" }`.
Install only replaces a folder that has our marker with the same id; if a
different mod already owns the folder name, use `<name>_<id>`. Existing
install/list code should see it as a normal installed mod (check
`install::list_installed`).

Files:

```
<Folder>/
  <id>.json          steamodded manifest
  main.lua
  assets/1x/j_<key>.png
  assets/2x/j_<key>.png
  .bmm-creator.json
```

Manifest (check current Steamodded docs for the exact minimum version string):

```json
{
  "id": "bmm_<id>",
  "name": "My Jokers",
  "author": ["ayedat"],
  "description": "...",
  "prefix": "<prefix>",
  "main_file": "main.lua",
  "version": "1.0.0",
  "badge_colour": "E5484D",
  "dependencies": ["Steamodded (>=1.0.0~BETA-0711a)"]
}
```

`main.lua` shape (all user strings go through one Lua string escaper; numbers
are written plainly, never NaN/inf):

```lua
-- made with Balatro Mod Menu's joker creator

SMODS.Atlas { key = "j_lucky_fan", path = "j_lucky_fan.png", px = 71, py = 95 }

SMODS.Joker {
  key = "lucky_fan",
  loc_txt = { name = "Lucky Fan", text = { "{C:mult}+4{} Mult if played", "hand contains a {C:attention}Flush{}" } },
  rarity = 1,
  cost = 5,
  atlas = "j_lucky_fan",
  pos = { x = 0, y = 0 },
  blueprint_compat = true,
  eternal_compat = true,
  perishable_compat = true,
  unlocked = true,
  discovered = true,
  config = { extra = { odds_1 = 4 } },
  loc_vars = function(self, info_queue, card)
    return { vars = { G.GAME.probabilities.normal or 1, card.ability.extra.odds_1 } }
  end,
  calculate = function(self, card, context)
    if context.joker_main then
      local ret = {}
      if next(context.poker_hands["Flush"]) then
        ret.mult = (ret.mult or 0) + 4
      end
      if next(ret) then return ret end
    end
    if context.individual and context.cardarea == G.play then
      local c = context.other_card
      -- ...
    end
  end,
  -- only when there's an end_of_round rule:
  calc_dollar_bonus = function(self, card)
    local d = 0
    -- ...
    if d > 0 then return d end
  end,
}
```

Probability text: when a rule uses `chance`, `#1#` in the description is the
game's probability number and `#2#`, `#3#`... are the odds of each chance
condition in order, matching `loc_vars`. The auto description writes
`{C:green}#1# in #2#{} chance` for those.

Core should verify the contexts/return keys against the current Steamodded
source (github.com/Steamodded/smods, `src/utils.lua` calculate_effect and the
Joker calculate docs) and add Rust unit tests for: the escaper, every trigger,
merging rules, validation errors, key rename moving art, install marker logic.
If `luac`/`lua` is on PATH in tests, run `luac -p` on generated output (skip
the test if not found).

## ui

- New tab **Create** (icon `sparkles`) after Modpacks, lazy loaded like the
  other views.
- First screen: your mods as cards (name, joker count, installed / needs
  reinstall badge) + "new mod". Empty state explains what it does.
- Mod screen: mod fields (name, author, version, prefix, description, badge
  colour) and a grid of its jokers + "new joker" (blank or from a starter
  template: "+4 Mult", "Flush Fan" (+mult if hand contains a flush), "Face
  Value" (+chips per scored face card), "Lucky Charm" (1 in 4 chance X2 Mult),
  "Echo" (retrigger aces), "Piggy Bank" ($3 at end of round)). Buttons:
  install / reinstall, uninstall, export zip, view code, delete.
- Joker editor: live card preview on the left (art, name, rarity colour,
  cost, description rendered from balatro tags: `{C:mult}` red,
  `{C:chips}` blue, `{C:money}` gold, `{C:attention}` orange, `{C:green}`
  green, `{X:mult,C:white}` white on red, `{}` reset), form on the right:
  basics, art, effects, description.
- Art: upload png/jpg/gif/webp; draw it into 71x95 and 142x190 canvases
  (cover-fit; nearest-neighbour when the source is small pixel art), or the
  placeholder (bg colour + big glyph/emoji + fg colour). Save both pngs with
  `creator_set_art` whenever the art changes.
- Effects builder: list of rules, each reads like a sentence:
  "When [trigger ▾] if [condition chips +] give [effect chips +]". Only offer
  blocks from the table. Remove buttons on everything.
- Description: auto (regenerated from rules, read only, shown in preview) or
  custom (textarea, one line per line, small tag cheat sheet).
- Autosave (debounced) via `creator_save`; show field errors from it inline.
- If Steamodded isn't installed, show a banner with a button to install it
  (reuse whatever the browse/detail view uses to install a mod by id).
- After install, refresh the installed list so it shows up in Installed.

---

# v2: scaling, custom rarities, custom cards (consumables)

Same rules as v1: core owns `crates/` + `src-tauri/`, ui owns `src/`, this
file is the contract. Old v1 `project.json` files must still load: every new
field has a serde default (`#[serde(default)]`) and the ui fills defaults too.

## data model changes

```ts
type CreatorMod = {
  // ...v1 fields...
  rarities: CustomRarity[];                 // default []
  consumable_types: CustomConsumableType[]; // default []
  consumables: CustomConsumable[];          // default []
};
```

Item keys (jokers, consumables) must be unique across the whole mod, because
art is stored per key (`art/<key>.png`). Rarity and consumable type keys have
their own namespaces. All keys `[a-z0-9_]{1,32}`.
`creator_set_art` / `creator_get_art` keep their names and arg names
(`jokerKey`), it now means any item key.

### scaling jokers

```ts
type Stat = "chips" | "mult" | "xmult" | "dollars";

type CustomJoker = {
  // ...v1 fields...
  rarity: 1 | 2 | 3 | 4 | string;  // string = key of a CustomRarity in this mod
  stored: { chips: number | null; mult: number | null; xmult: number | null; dollars: number | null };
  // starting values of the joker's own counters, null = not used. default all null.
};

type Effect =
  // ...v1 kinds...
  | { kind: "grow"; stat: Stat; amount: number }   // counter += amount (negative = shrink), shows "Upgrade!" (localize('k_upgrade_ex'))
  | { kind: "reset"; stat: Stat }                  // counter = its starting value, shows "Reset" (localize('k_reset'))
  | { kind: "give_stored"; stat: Stat };           // gives the counter's current value (chips/mult/xmult/dollars)

type Trigger = /* v1 */ | "before_scoring"; // context.before, after hand is chosen, before cards score
```

- counters live in `config.extra` as `s_chips`, `s_mult`, `s_xmult`, `s_dollars`.
- `grow` / `reset` / `give_stored` on a stat need that stat's `stored` start
  to be non-null (validation error names `jokers[i].stored.<stat>`).
- `grow` and `reset` never run when `context.blueprint` is set.
- xmult counter never goes below 1 at runtime is NOT enforced; give_stored
  for xmult skips when the value is <= 1 (no "X1 Mult" popups), mult/chips
  skip when 0.
- `end_of_round` now runs grow/reset in `calculate` on
  `context.end_of_round and context.main_eval and not context.blueprint`;
  its dollars and `give_stored dollars` still go through `calc_dollar_bonus`.

Allowed per trigger (adds to v1 table):

| trigger | extra conditions | extra effects |
|---|---|---|
| before_scoring (new) | hand_type, hand_size, no_discards_left, chance | grow, reset |
| hand_scored | | grow, reset, give_stored |
| card_scored | | grow, reset, give_stored |
| card_held | | grow, reset, give_stored (not dollars) |
| card_discarded | | grow, reset, give_stored (dollars only) |
| blind_selected | | grow, reset, give_stored (dollars only) |
| end_of_round | | grow, reset, give_stored (dollars only) |
| retrigger_scored | | none |

Auto description for scaling: "This Joker gains {C:mult}+2{} Mult when a
hand is played" style, then a last line
`{C:inactive}(Currently {C:mult}+#n#{C:inactive} Mult){}`.
`loc_vars` order: probability normal, then every chance odds in rule order
(as v1), then each used counter in the order chips, mult, xmult, dollars.

### custom rarities

```ts
type CustomRarity = {
  key: string;          // "mythic"
  name: string;         // "Mythic"
  badge_colour: string; // hex RRGGBB
  weight: number;       // 0 < w <= 1, how often it shows in shops; vanilla is ~0.7 common, 0.25 uncommon, 0.05 rare
};
```

Generates `SMODS.Rarity { key = "mythic", loc_txt = { name = "Mythic" },
badge_colour = HEX("8A2BE2"), default_weight = 0.02, pools = { ["Joker"] = true } }`
before the jokers. A joker with a string rarity writes
`rarity = "<prefix>_<key>"`. Deleting a rarity that jokers use is a
validation error (`rarities[i]`), the ui blocks it with a message.

### custom cards (consumables)

```ts
type CustomConsumableType = {
  key: string; name: string;      // "Rune", shows as the card's set badge
  primary_colour: string;         // hex, used for the badge and collection
  secondary_colour: string;
  shop_rate: number;              // 0..10, how often packs/shop show it (tarot ~4)
};

type CustomConsumable = {
  key: string;
  name: string;
  set: "Tarot" | "Planet" | "Spectral" | string; // string = CustomConsumableType key
  cost: number;                   // 1..20
  description: string[];
  description_auto: boolean;
  placeholder: { bg: string; fg: string; glyph: string };
  has_art: boolean;
  select: { min: number; max: number }; // cards to highlight in hand, 0..5. max 0 = no selection
  actions: Action[];              // run in order when used, at least one
};

type Enhancement = "bonus" | "mult" | "wild" | "glass" | "steel" | "stone" | "gold" | "lucky";

type Action =
  // need select.max >= 1, act on G.hand.highlighted:
  | { kind: "enhance"; enhancement: Enhancement }
  | { kind: "set_suit"; suit: Suit }
  | { kind: "rank_up"; amount: number }            // 1..12, stops at Ace
  | { kind: "add_seal"; seal: "Gold" | "Red" | "Blue" | "Purple" }
  | { kind: "add_edition"; edition: "foil" | "holo" | "polychrome"; target: "selected" | "random_joker" } // random_joker needs no selection
  | { kind: "destroy_selected" }
  | { kind: "copy_selected"; copies: number }      // 1..5, copies go to hand and deck
  // no selection needed:
  | { kind: "money"; amount: number }              // -50..100
  | { kind: "double_money"; max: number }          // gain current $, capped at max (1..100)
  | { kind: "level_up_hand"; hand: PokerHand | "most_played"; levels: number } // 1..10
  | { kind: "create"; set: "Tarot" | "Planet" | "Spectral" | "Joker" | string; count: number }; // 1..5, only up to free slots
```

Generates `SMODS.ConsumableType` for each custom type (before consumables),
then per card `SMODS.Atlas { key = "c_<key>", path = "c_<key>.png", px = 71, py = 95 }`
and `SMODS.Consumable { key, set, loc_txt, cost, atlas, pos, unlocked,
discovered, config = { extra = {...} }, loc_vars, can_use, use }`.

- `can_use`: when `select.max > 0`, true only when
  `#G.hand.highlighted` is between min and max (min at least 1 if any action
  uses the selection). `create` alone needs at least one free slot in the
  target area. Otherwise true.
- `use`: run the actions in order inside `G.E_MANAGER:add_event` with
  flips/juice so it feels like a normal card; must not crash when used from
  the shop with nothing selected (can_use already blocks that).
- Use Steamodded helpers where they exist (`SMODS.change_base`,
  `SMODS.add_card`, `SMODS.destroy_cards` / `SMODS.calculate_context` for
  removal, `card:set_ability(G.P_CENTERS.m_<enh>)`, `card:set_seal`,
  `card:set_edition`, `level_up_hand`, `ease_dollars`). Verify every name
  against current Steamodded source; don't copy Balatro's own lua.
- Auto description e.g. "Enhances up to {C:attention}2{} selected cards to
  {C:attention}Gold Cards{}", "Gives {C:money}$10{}".
- Art: same as jokers (`creator_set_art` with the consumable key), files
  `assets/1x/c_<key>.png` + 2x.

## ui changes

- Mod screen gets sections (tabs or segmented control): **Jokers**,
  **Cards**, **Card types**, **Rarities**. Each has a grid/list + "new".
- Joker editor: rarity dropdown lists the 4 vanilla ones then the mod's
  rarities (with their colour). New "Counters" bit in Effects: when a rule
  uses grow/reset/give_stored, show the start value for that stat (default
  0, xmult 1). Effect picker gets "grow … by", "reset …", "give its …".
  Trigger list gets "before the hand scores". Preview shows the
  "(Currently …)" line with the start value.
- Card (consumable) editor: same layout as the joker editor (preview left):
  name, set (Tarot/Planet/Spectral/your types), cost, art, "select between
  [min] and [max] cards", list of actions ("then …") with only valid
  options, description auto/custom. Preview badge shows the set name/colour.
- Card type editor: name, two colours, shop rate, small badge preview.
- Rarity editor: name, colour, weight (slider with words: very rare …
  common), badge preview. Can't delete one in use (say which jokers).
- New templates. Jokers: "Snowball" (gains +1 Mult every hand played,
  gives its Mult), "Ice Cube" (starts X3 Mult, loses X0.25 at end of
  round, gives its XMult), "Collector" (gains +$1 per discarded face card,
  pays its $ at end of round). Cards: "Gild" (1 selected card becomes Gold
  with a Gold seal), "Repaint" (up to 3 selected become Hearts),
  "Windfall" (gain $10), "Stargaze" (level up most played hand),
  "Summon" (create a random Joker).
- mock.ts covers all of it.

## tests (core)

Extend the fake game harness test: scaling grow/reset/give_stored across
triggers incl. blueprint skip, a custom rarity string in the joker, a
consumable with every action kind (stub the SMODS/G functions it calls and
assert they were called with the right args), can_use with/without
selection, ConsumableType + Rarity definitions emitted, v1 project.json
without new fields still loads, unique key check across jokers +
consumables.

---

# v3: everything else (decks, vouchers, challenges, tags, boss blinds, boosters, enhancements, seals, editions, suits, ranks, sounds, music, texture packs)

Built in 3 rounds, each round = one core agent (`crates/`, `src-tauri/`) +
one ui agent (`src/`), same contract rules as v1/v2. Old projects keep
loading (`#[serde(default)]` everywhere, ui fills defaults). Verify every
Steamodded API name/field against current github.com/Steamodded/smods
source (`src/game_object.lua`) and note what you checked at the top of the
module, like v2 did. Never ship or copy Balatro's own art, sounds or lua.

Shared rules for all new item kinds:
- Every item with art has a `key` unique across ALL art-bearing items in
  the mod (jokers, consumables, decks, vouchers, boosters, enhancements,
  seals, tags, blinds, ...), because art is stored per key.
- Each kind has `name`, `description: string[]`, `description_auto`,
  `placeholder`, `has_art` like jokers, unless said otherwise.
- Art size depends on the kind (table below). `creator_set_art` keeps its
  signature; core checks the png size against the item's kind and errors
  with the expected size. ui draws placeholders/uploads at that size.
  `creator_get_art` unchanged.
- New mod-level arrays on `CreatorMod`, all default `[]`: `decks`,
  `vouchers`, `challenges`, `tags`, `blinds`, `boosters`, `enhancements`,
  `seals`, `editions`, `suits`, `ranks`, `sounds`, `textures`.
- References to "a joker / consumable / voucher / deck / blind / tag" are
  `ItemRef = { source: "vanilla" | "mod"; key: string }`. Vanilla keys are
  the game's own center keys (e.g. `j_joker`, `v_overstock_norm`,
  `b_red`, `bl_hook`, `tag_economy`, `c_fool`, `p_arcana_normal_1`); the ui
  offers a searchable picker with a hard-coded list of vanilla keys + names
  (names only, typed by hand, no game text dumps). Mod refs become
  `<prefix>_<key>` with the right class prefix (`j_`, `c_`, `v_`, `b_`,
  `bl_`, `tag_`, `p_`, `m_`, `e_`).

| kind | SMODS object | art (1x, 2x doubles) |
|---|---|---|
| joker, consumable, voucher, booster, enhancement, seal | Joker, Consumable, Voucher, Booster, Enhancement, Seal | 71x95 |
| deck | Back | 71x95 |
| tag | Tag | 34x34 |
| boss blind | Blind | 34x34 single frame; core repeats it into the 21-frame animation strip (`atlas_table = "ANIMATION_ATLAS"`, `frames = 21`) |
| suit | Suit | generated: core builds the 13-rank card atlas (lc + hc) and the 18x18 ui icon from the suit's glyph/colour, user can upload the 18x18 icon |
| rank | Rank | generated faces per suit, same way |
| edition | Edition | none (shader) |

## round 1: run setup (decks, vouchers, challenges, tags)

First, core splits `creator.rs` into a `creator/` module dir (`mod.rs`
model + store + install, `lua.rs` shared emit helpers/escaper, one file per
item kind: `joker.rs`, `consumable.rs`, `rarity.rs`, ...) with NO
behaviour change (all existing tests still pass) before adding anything.
ui likewise may split `creator.ts` per kind.

```ts
type Deck = {
  key; name; description; description_auto; placeholder; has_art;
  start: {
    dollars: number;        // extra starting $, -10..100
    hands: number; discards: number; hand_size: number;   // deltas, -3..5
    joker_slots: number; consumable_slots: number;         // deltas, -2..5
    suits: Suit[] | null;   // keep only these suits (null = all)
    ranks: number[] | null; // keep only these ranks 2..14 (null = all)
    enhancement: Enhancement | null; // every starting card gets it
    jokers: ItemRef[]; consumables: ItemRef[]; vouchers: ItemRef[];
  };
};

type Voucher = {
  key; name; cost: number /*1..50, default 10*/; requires: ItemRef | null;
  description; description_auto; placeholder; has_art;
  effects: VoucherEffect[]; // at least one
};
type VoucherEffect =
  | { kind: "hand_size" | "hands" | "discards" | "joker_slots" | "consumable_slots" | "shop_slots"; amount: number } // -2..5
  | { kind: "dollars"; amount: number }        // one-off
  | { kind: "interest_cap"; amount: number }   // +$ max interest, 0..50
  | { kind: "reroll_discount"; amount: number } // 1..5
  | { kind: "shop_discount"; percent: number }; // 1..90

type Challenge = {
  key; name; // no art
  deck: ItemRef;                 // vanilla or mod deck
  rules: ChallengeRule[];        // only rules the game/SMODS supports natively, e.g. no_reward, no_interest,
                                 // no_extra_hand_money, no_shop_jokers, all_eternal, inflation, chips_dollar_cap
                                 // (core verifies the list), plus modifiers below
  modifiers: { dollars: number | null; hands: number | null; discards: number | null; hand_size: number | null;
               joker_slots: number | null; consumable_slots: number | null; reroll_cost: number | null };
  jokers: { item: ItemRef; eternal: boolean; edition: "foil"|"holo"|"polychrome"|"negative"|null }[];
  consumables: ItemRef[]; vouchers: ItemRef[];
  banned: { jokers: ItemRef[]; consumables: ItemRef[]; vouchers: ItemRef[]; tags: ItemRef[]; blinds: ItemRef[] };
  suits: Suit[] | null; ranks: number[] | null;
};
type ChallengeRule = { id: string };

type Tag = {
  key; name; description; description_auto; placeholder; has_art;
  min_ante: number;   // 1..8
  reward: { kind: "dollars"; amount: number }      // 1..50
        | { kind: "booster"; pack: ItemRef }       // opens it free right away
        | { kind: "create"; item: ItemRef | null; set: "Joker"|"Tarot"|"Planet"|"Spectral"|string; rarity?: 1|2|3|4|string }
        | { kind: "free_reroll"; count: number };  // 1..5
};
```

ui: new mod-screen tabs Decks, Vouchers, Challenges, Tags with editors in
the same style (preview left, form right). Decks preview shows a card back
with the starting tweaks listed. Templates: deck "Gilded Start" ($10 more,
gold cards), "Spade Purist" (spades only, +1 hand); voucher "Big Pockets"
(+1 hand size), "Coupon Book" (25% off); tag "Pay Day" ($15), "Free Pack"
(a free arcana pack); challenge "Glass Ceiling" (all jokers eternal, no
interest).

## round 2: in-run content (boss blinds, booster packs, enhancements, seals, editions)

```ts
type Blind = {
  key; name; description; description_auto; placeholder; has_art;
  boss: { min_ante: number; max_ante: number | null; showdown: boolean };
  chips_mult: number;   // multiplier on base chips, 1..10, default 2
  dollars: number;      // reward 0..20, default 5
  colour: string;       // hex
  debuffs: BlindDebuff[];
};
type BlindDebuff =
  | { kind: "suit"; suit: Suit }
  | { kind: "face" }
  | { kind: "ranks"; ranks: number[] }
  | { kind: "hand_types"; hands: PokerHand[]; mode: "banned" | "only" }  // hand doesn't score
  | { kind: "max_cards"; n: number }          // hands with more cards don't score
  | { kind: "min_cards"; n: number }
  | { kind: "hand_size"; delta: number }      // -1..-3 while the blind is active
  | { kind: "lose_dollars_per_card"; amount: number }
  | { kind: "halve_base" };                   // halves base chips and mult

type Booster = {
  key; name; description; description_auto; placeholder; has_art;
  cost: number; weight: number /*0..5, default 1*/; size: number /*2..6*/; choose: number /*1..size*/;
  contents: { set: "Joker"|"Tarot"|"Planet"|"Spectral"|"Playing"|string; only_mod: boolean };
  // only_mod: only this mod's items of that set
  draw_hand: boolean;   // show hand while open (tarot-like)
  colour: string;       // pack background tint
};

type Enhancement = {
  key; name; description; description_auto; placeholder; has_art; // art draws over the card
  replace_base: boolean; no_rank: boolean; no_suit: boolean; always_scores: boolean;
  scored: Effect[];      // chips, mult, xmult, dollars when this card scores
  held: Effect[];        // mult, xmult while held in hand; dollars at end of round
  destroy_chance: number | null; // 1 in N after scoring (glass-like)
  weight: number;        // how often it shows on shop/pack cards, 0..10, default 5
};

type Seal = {
  key; name; description; description_auto; placeholder; has_art; badge_colour: string;
  scored: Effect[];                 // incl. repetitions
  end_of_round_held: Effect[];      // dollars
  on_discard: { create: "Tarot"|"Planet"|"Spectral"|null };
  weight: number;
};

type Edition = {
  key; name; description; description_auto; // no art
  look: "foil" | "holo" | "polychrome" | "negative" | "none"; // reuse the game's own shader by key, or none
  chips: number; mult: number; xmult: number; // given when the card scores / joker triggers
  extra_slot: boolean;   // negative-like +1 joker/consumable slot
  weight: number; in_shop: boolean; extra_cost: number;
};
```

Effect kinds reuse the v1/v2 `Effect` type; core rejects kinds that make no
sense for the slot. ui: tabs Blinds, Boosters, Enhancements, Seals,
Editions; the Consumable "enhance" / "add_seal" / "add_edition" actions and
Deck "enhancement" now also offer this mod's own ones (as `ItemRef`).
Templates: blind "The Drought" (no discards… if not supported natively,
pick "hearts debuffed" instead), "The Narrow" (max 3 cards); booster "Joker
Crate" (pick 1 of 3 of this mod's jokers); enhancement "Ember" (+15 mult,
1 in 6 destroyed); seal "Echo Seal" (retrigger once); edition "Gilt"
(holo look, +$2 extra cost, X1.2 mult).

## round 3: cards and assets (suits, ranks, sounds, music, texture packs)

```ts
type CustomSuit = {
  key; name; glyph: string;          // emoji/char drawn on generated faces
  lc_colour: string; hc_colour: string;
  has_icon: boolean;                 // uploaded 18x18 ui icon (else generated)
  in_pool: "always" | "deck_only";   // deck_only: only appears when a deck/challenge adds it
};
type CustomRank = {
  key; name; shorthand: string;      // "11" / "Kn"
  nominal: number;                   // chips, 0..50
  face: boolean;
  after: number | string;            // rank it comes after (2..14 or custom key), for straights
  straight_edge: boolean;
  in_pool: "always" | "deck_only";
};
type SoundAsset = {
  key; name;
  kind: "replace" | "music";
  replaces: string | null;           // vanilla sound key, from a hard-coded list (e.g. "chips1", "multhit1", "card1", "coin1", "button")
  when: "always" | "shop" | "boss" | "booster" | "main_menu" | null; // music only
  volume: number; pitch: number;     // 0..1, 0.5..2
  has_file: boolean;
};
type TexturePatch = {
  key;                               // unique
  atlas: string;                     // vanilla atlas key, e.g. "Joker", "Tarot", "cards_1", "cards_2", "centers", "Enhancers", "Booster", "Voucher", "tags", "blind_chips", "ui_1"
  x: number; y: number;              // sprite cell in that atlas
  has_art: boolean;                  // replacement sprite at that atlas's cell size
};
```

- Sounds: new commands `creator_set_sound(id, key, data: string /*b64 .ogg or .wav*/, ext: "ogg" | "wav")`
  and `creator_get_sound(id, key) -> string | null` (data url), max 20 MB. Files go to
  `assets/sounds/<key>.<ext>`. Replacement uses `SMODS.Sound { replace = ... }`,
  music uses `select_music_track` returning a priority when its `when` holds.
- Texture packs: core reads the user's OWN installed game archive
  (`Balatro.exe` / `Balatro.love` is a zip; `resources/textures/1x|2x/*.png`)
  at runtime to know each atlas's size and cell size and to show the
  original sprites in the picker. New commands
  `creator_list_atlases() -> { key, path, px, py, cols, rows }[]` and
  `creator_atlas_image(key) -> string /*data url 1x*/`. At install, core
  composites the user's patches onto a copy of that atlas from their own
  game files and writes it into the mod with an `SMODS.Atlas` override of
  the vanilla key (`prefix_config = { key = false }`, check smods). The
  vanilla pixels are never stored in the project or in exports: export
  ships only the patch sprites + a small lua that composites at load time
  if that's feasible, otherwise export of texture patches is disabled with
  a clear message. Core decides and documents which.
- Suits/ranks: core generates the face atlases at install (simple card face:
  rank text in the corners + glyph/pips in the middle, colours from the
  suit), so users never draw 13+ cards. Deck `suits`/`ranks` and challenge
  ones may include mod suits/ranks.

ui: tabs Suits & ranks, Sounds, Textures. Sound editor has upload + play
button + replace-picker / when-picker. Texture editor: pick atlas, click a
cell on the (user's own) atlas image, upload replacement, see it in place.
Templates: suit "Stars ⭐" (gold), rank "Knight" (between J and Q? if
straights can't handle it, after 10, nominal 10, face).

## tests per round (core)

Extend the fake-game harness style: emitted lua loads, every new object's
hooks run against stubs, refs prefix correctly, validation names fields,
old projects load, art size checks per kind. Texture compositing gets a
unit test with a tiny fake atlas png. Don't run `cargo fmt` on files you
didn't touch.
