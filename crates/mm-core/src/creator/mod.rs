//! Joker creator projects: validate what the Create tab sends, turn it into a
//! Steamodded mod, and install or export that mod.
//!
//! Contexts and return keys were checked against Steamodded `main` on
//! 2026-12-11 (release 26.1002.0, `src/utils.lua`):
//! - `SMODS.scoring_parameter_keys` includes `chips`, `mult`, and `xmult`
//!   (alias of `x_mult`). `SMODS.other_calculation_keys` includes `dollars`.
//! - `repetitions` is not applied by `SMODS.calculate_effect`. It is counted by
//!   `SMODS.insert_repetitions` / `SMODS.calculate_repetitions`.
//! - Wiki "Calculate Functions" (Steamodded/Wiki `Calculate-Functions.md`):
//!   `context.joker_main`, `context.individual` + `context.cardarea`,
//!   `context.repetition` + `G.play`, `context.discard` (`context.other_card`),
//!   `context.setting_blind`, `context.end_of_round` (held-card scoring must
//!   also exclude it; cash out is `calc_dollar_bonus`, not that context),
//!   `context.blueprint` (set when Blueprint copies `calculate`). Copying is
//!   already gated by `blueprint_compat`, so generated checks do not also
//!   reject `context.blueprint`.
//! - Manifest dependency is `Steamodded (>=1.0.0~BETA-0711a)`. Checked by tag
//!   on 2026-12-12: `SMODS.destroy_cards` first ships in `1.0.0-beta-0530b`,
//!   `SMODS.pseudorandom_probability` in `1.0.0-beta-0711a`, so a plain
//!   `>=1.0.0~BETA` let older Steamodded load the mod and crash on use.
//!   26.x releases still match (`26.1002.0` > `1.0.0~BETA-0711a`).
//! - Chance rolls use `SMODS.pseudorandom_probability(card, seed, 1, odds)` so
//!   Oops! All 6s and other mods' `mod_probability` hooks apply.
//! - Before `1.0.0-beta-1221a` (no `SMODS.upgrade_poker_hands`),
//!   `level_up_hand` did not set the hand name in the hand text box; callers
//!   wrapped it in `update_hand_text`. Generated code does that only on old
//!   Steamodded.
//!
//! v2 names were checked against Steamodded `main` on 2026-12-11
//! (`src/game_object.lua`, `src/utils.lua`):
//! - `SMODS.Rarity` takes `key`, `loc_txt`, `badge_colour`, `default_weight`,
//!   `pools`. The key is mod-prefixed (`prefix_mythic`). `pools["Joker"] = true`
//!   is picked up by `ObjectType:inject` via `SMODS.inject_rarity`; a non-table
//!   pool value uses `default_weight`. `Joker.rarity` is not in `prefix_config`,
//!   so a custom rarity is written already prefixed.
//! - `SMODS.ConsumableType` requires `primary_colour` and `secondary_colour`,
//!   sets `prefix_config.key = false` (the `set` string stays unprefixed), and
//!   copies `shop_rate` into the run as `<key>_rate`.
//! - `SMODS.Consumable` has `class_prefix = "c"`. `can_use(self, card)` and
//!   `use(self, card, area, copier)` are the hooks. `config.extra` is the
//!   per-card table, same as jokers.
//! - `SMODS.change_base(card, suit, rank, manual_sprites)` — suit then rank.
//!   `SMODS.modify_rank(card, amount, manual_sprites)` walks `rank.next` and
//!   stops when that list is empty (Ace). `SMODS.add_card(t)` takes `set`,
//!   `area`, `key_append`. `SMODS.destroy_cards(cards, args)` already calls
//!   `SMODS.calculate_context({ remove_playing_cards = true, removed = ... })`,
//!   so generated `use` calls `destroy_cards` only.
//! - `card:set_edition(edition, immediate, silent)` and
//!   `card:set_seal(seal, silent, immediate)` — silent and immediate are
//!   swapped between the two (see `SMODS.create_card`). Enhancements are
//!   `G.P_CENTERS.m_bonus`, `m_mult`, `m_wild`, `m_glass`, `m_steel`,
//!   `m_stone`, `m_gold`, `m_lucky`. Editions are `{ foil = true }`,
//!   `{ holo = true }`, `{ polychrome = true }`.
//! - `level_up_hand(card, hand, instant, amount)` is what
//!   `SMODS.smart_level_up_hand` calls. `ease_dollars(mod, instant)` is the
//!   patched global. `copy_card(other, new_card, card_scale, playing_card)`
//!   is Balatro's; the 4th argument is the playing-card id.
//! - `context.before` is "before scoring". `context.blueprint` is a number
//!   (truthy while Blueprint copies `calculate`). `context.end_of_round` plus
//!   `context.main_eval` is the cash-out joker pass.
//! - `SMODS.scale_card` / `SMODS.reset_card` show `localize('k_upgrade_ex')`
//!   and `localize('k_reset')`. Generated jokers mutate `s_*` themselves and
//!   return those same keys, so grow/reset, blueprint, and `give_stored` stay
//!   in one `calculate` result. `scale_card` also bails when `G.deck` is nil
//!   and opens a nested `calculate_context`.
//!
//! v3 round 1 (decks, vouchers, challenges, tags) was checked against
//! Steamodded `main` on 2026-12-12:
//! - `src/game_object.lua`: `SMODS.Back` `class_prefix = 'b'`; `SMODS.Voucher`
//!   `class_prefix = 'v'`, `cost = 10`; `SMODS.Challenge` `class_prefix = 'c'`,
//!   `consumeables`, `rules`, `jokers`, `vouchers`, `restrictions`, `deck`;
//!   `SMODS.Tag` `class_prefix = 'tag'`, `min_ante`. `SMODS.add_prefixes` adds
//!   the mod prefix, then the class prefix (`j`, `c`, `v`, `b`, `bl`, `tag`,
//!   `p`, `m`, `e`).
//! - `lovely/back.toml`: `apply(self, back)` runs at the start of
//!   `Back:apply_to_run`. The same file grants `config.jokers` with
//!   `create_card`. Starting-stat edits are done in `apply` by writing
//!   `G.GAME.starting_params` (`dollars`, `hands`, `discards`, `hand_size`,
//!   `joker_slots`, `consumable_slots`), the keys SMODS.Challenge modifiers
//!   use. Stake code in `game_object.lua` already writes
//!   `G.GAME.starting_params.discards`.
//! - `lovely/playing_card.toml`: `initial_deck.ranks` / `initial_deck.suits`
//!   (also `Ranks` / `Suits`) are whitelists compared to `v.value` (`"Ace"`,
//!   `"10"`) and `v.suit` (`"Spades"`).
//! - `lovely/center.toml`: `redeem(self, card)` runs from `Card:apply_to_run`.
//!   `requires` is the documented list of full voucher keys on that center
//!   (docs.smods.dev); this file does not rename it.
//! - `lovely/challenge.toml` plus docs.smods.dev `SMODS.Challenge`: `rules.custom`
//!   entries are `{id}` and default `value` to true (`G.GAME.modifiers[id]`).
//!   Rules kept, because true is their real behaviour: `all_eternal`,
//!   `chips_dollar_cap`, `debuff_played_cards`, `flipped_cards`, `inflation`,
//!   `no_extra_hand_money`, `no_interest`, `no_reward`, `no_shop_jokers`.
//!   Not accepted: `discard_cost`, `minus_hand_size_per_X_dollar`,
//!   `no_reward_specific`, `set_eternal_ante`, `set_joker_slots_ante`,
//!   `set_seed` (they need a non-boolean value this spec does not carry),
//!   plus `daily` and `none`. Modifier ids: `dollars`, `discards`, `hands`,
//!   `reroll_cost`, `joker_slots`, `consumable_slots`, `hand_size`.
//!   `deck.yes_ranks` / `deck.yes_suits` are card-key maps (`"T"`, `"S"`).
//!   `banned_other` entries use `type = "blind"`. Edition strings have no
//!   `e_` prefix.
//! - `lovely/tag.toml`: `apply(self, tag, context)` runs from `Tag:apply_to_run`;
//!   a return value skips the vanilla body. `in_pool` is what
//!   `SMODS.add_to_pool` calls (`src/utils.lua`). Trigger with `tag:yep`.
//!   `SMODS.add_card` and `SMODS.change_free_rerolls` are in `src/utils.lua`.
//!
//! v3 round 2 (blinds, boosters, enhancements, seals, editions) was checked
//! against Steamodded `main` on 2026-12-12:
//! - `src/game_objects/blind.lua`: `SMODS.Blind` `class_prefix = 'bl'`,
//!   `dollars = 5`, `mult = 2`, `boss_colour`, `atlas = 'blind_chips'`.
//!   `src/utils/weights.lua` `SMODS.create_blind_pool` keeps a boss when
//!   `boss.showdown` matches the showdown ante and `boss.min` / `boss.max`
//!   contain the ante (`max` omitted means no cap).
//! - `lovely/blind.toml`: `set_blind`, `disable`, `defeat`, `recalc_debuff`
//!   (preferred over `debuff_card`), `debuff_hand`, `modify_hand`, and
//!   `press_play` are the hooks. `recalc_debuff` returning true debuffs
//!   that card. `modify_hand` returns `mult, hand_chips, changed`.
//! - docs.smods.dev `SMODS.Atlas`: `atlas_table = 'ANIMATION_ATLAS'` and
//!   `frames` (columns in one animation). docs.smods.dev `SMODS.Blind`: the
//!   blind atlas has to be that animation atlas; `pos.y` is the row. A boss
//!   chip icon is one 34×34 frame repeated across `frames = 21`.
//! - `src/game_object.lua`: `SMODS.Booster` `class_prefix = 'p'`, `weight = 1`,
//!   `cost = 4`, `config = { extra, choose }`, `draw_hand`, `create_card`,
//!   `ease_background_colour`. `lovely/booster.toml` passes `create_card`'s
//!   return table to `SMODS.create_card`. `SMODS.Enhancement`
//!   `class_prefix = 'm'`; fields `replace_base_card`, `no_suit`, `no_rank`,
//!   `always_scores`; glass sets `shatters` and `calculate` on
//!   `context.destroy_card`. `SMODS.Seal` has no `class_prefix` (mod prefix
//!   only; vanilla keys stay `Gold` / `Red` / `Blue` / `Purple`), requires
//!   `pos`, `badge_colour`, and `calculate(self, card, context)`.
//!   `lovely/seal.toml` calls that from `Card:calculate_seal` and
//!   `get_p_dollars` for end-of-round seal money. `SMODS.Edition`
//!   `class_prefix = 'e'`, required `shader` (`false` is shaderless),
//!   `weight`, `in_shop`, `extra_cost`, `config.card_limit` for the extra
//!   slot. `prefix_config.shader = false` keeps `holo` / `foil` /
//!   `polychrome` / `negative` unprefixed (`SMODS.add_prefixes` would
//!   otherwise prefix `shader`).
//! - `src/utils.lua`: `SMODS.poll_enhancement` reads `G.P_CENTERS[key].weight`
//!   (default 5). `SMODS.poll_seal` reads `G.P_SEALS[key].weight` (default
//!   10). `src/overrides.lua` `Card:set_edition`: a string must start with
//!   `e_`; a table `{ foil = true }` uses the true key. `set_seal` is still
//!   `(seal, silent, immediate)` at the `SMODS.create_card` call.
//!   `lovely/pool.toml`: an edition joins the shop pool only when `in_shop`.
//! - Scoring contexts match the edition `take_ownership` bodies in
//!   `game_object.lua`: `context.pre_joker` or
//!   `context.main_scoring and context.cardarea == G.play` for chips/mult,
//!   `context.post_joker` for xmult on jokers, `context.repetition` for
//!   retriggers, `context.end_of_round` for held cash.
//!
//! v3 round 3 (suits, ranks, sounds, texture patches) was checked against
//! Steamodded `main` on 2026-12-12 (`src/game_object.lua`, `src/utils.lua`,
//! `lovely/sound.toml`, `lovely/atlas.toml`, `lovely/playing_card.toml`):
//! - `SMODS.Suit` requires `key`, `card_key`, `pos`, `ui_pos`. `lc_colour` /
//!   `hc_colour` may be hex strings (`process_loc_text` calls `HEX`).
//!   `lc_atlas`, `hc_atlas`, `lc_ui_atlas`, and `hc_ui_atlas` are prefixed
//!   with the mod id. `card_key` is prefixed too. `in_pool` is what
//!   `SMODS.add_to_pool` calls. `initial_deck.suits` compares suit keys;
//!   challenge `yes_suits` is a `card_key` map.
//! - `SMODS.Rank` requires `key`, `pos`, `nominal`. `next` is the straight
//!   step (`"10"`'s next is `"Jack"`, Ace's next is `"2"`). `suit_map`
//!   forces the card onto the rank atlas. `straight_edge` and `face` match
//!   the vanilla fields. Vanilla ranks are updated with
//!   `SMODS.Rank:take_ownership`.
//! - `SMODS.Sound` requires `key` and `path` (`assets/sounds/<path>`).
//!   `replace` may be a table `{ key, args = { pitch, volume } }`.
//!   `select_music_track` is only legal when the key contains `music`;
//!   `get_current_music` keeps the highest priority.
//!   `lovely/sound.toml` consults it before the vanilla track.
//! - `SMODS.Atlas` `prefix_config = { key = false }` overrides a vanilla key
//!   (`raw_key` is deprecated). `atlas_table = "ANIMATION_ATLAS"` is how
//!   `blind_chips` is stored. Export composites with `love.image.newImageData`
//!   and `ImageData:paste` at load so vanilla pixels are not shipped.

use std::collections::HashSet;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::model::now_unix;
use crate::{Error, Result};

const MARKER_FILE: &str = ".bmm-creator.json";
/// Same string the spec shows. See the module docs for the version check.
pub const STEAMODDED_DEPENDENCY: &str = "Steamodded (>=1.0.0~BETA-0711a)";
const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
const MAX_PNG_BYTES: usize = 8 * 1024 * 1024;
/// Vanilla boss-chip animation length. `SMODS.Atlas.frames`.
const BLIND_FRAMES: u32 = 21;

mod blind;
mod booster;
mod card_type;
mod challenge;
mod code;
mod consumable;
mod deck;
mod edition;
mod enhancement;
mod face;
mod joker;
mod lua;
mod rank;
mod rarity;
#[cfg(test)]
mod round3_tests;
mod seal;
mod sound;
mod suit;
mod tag;
mod testrun;
mod texture;
mod voucher;

pub use texture::{AtlasInfo, atlas_image, list_atlases};

pub(crate) use code::rename_prefix;
pub use code::{CodeSlot, ItemCode, ItemLua, LuaProblem, check_lua, item_lua};
pub use lua::lua_quote;
pub use testrun::{TEST_MOD_FOLDER, TestPlan, remove_test_mod};

// ---------------------------------------------------------------------------
// Model
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CreatorMod {
    pub id: String,
    pub name: String,
    pub author: String,
    pub description: String,
    pub version: String,
    pub prefix: String,
    pub badge_colour: String,
    pub jokers: Vec<CustomJoker>,
    /// Custom shop rarities. Missing on v1 projects.
    #[serde(default)]
    pub rarities: Vec<CustomRarity>,
    /// Custom consumable sets. Missing on v1 projects.
    #[serde(default)]
    pub consumable_types: Vec<CustomConsumableType>,
    /// Custom tarot/planet/spectral-style cards. Missing on v1 projects.
    #[serde(default)]
    pub consumables: Vec<CustomConsumable>,
    /// Custom decks (`SMODS.Back`). Missing on older projects.
    #[serde(default)]
    pub decks: Vec<Deck>,
    /// Custom vouchers. Missing on older projects.
    #[serde(default)]
    pub vouchers: Vec<Voucher>,
    /// Custom challenges. No art. Missing on older projects.
    #[serde(default)]
    pub challenges: Vec<Challenge>,
    /// Custom tags. Missing on older projects.
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Boss blinds. Missing on older projects.
    #[serde(default)]
    pub blinds: Vec<Blind>,
    /// Booster packs. Missing on older projects.
    #[serde(default)]
    pub boosters: Vec<Booster>,
    /// Playing-card enhancements. Missing on older projects.
    #[serde(default)]
    pub enhancements: Vec<CustomEnhancement>,
    /// Seals. Missing on older projects.
    #[serde(default)]
    pub seals: Vec<CustomSeal>,
    /// Editions. No art. Missing on older projects.
    #[serde(default)]
    pub editions: Vec<CustomEdition>,
    /// Custom suits. Missing on older projects.
    #[serde(default)]
    pub suits: Vec<CustomSuit>,
    /// Custom ranks. Missing on older projects.
    #[serde(default)]
    pub ranks: Vec<CustomRank>,
    /// Replacement sounds and music. Missing on older projects.
    #[serde(default)]
    pub sounds: Vec<SoundAsset>,
    /// Patches painted onto vanilla atlases. Missing on older projects.
    #[serde(default)]
    pub textures: Vec<TexturePatch>,
    /// Hand-written Lua that runs before every item (helpers, hooks).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub custom_lua: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomJoker {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    /// `1`..`4`, or the key of a [`CustomRarity`] in this mod.
    #[serde(default)]
    pub rarity: JokerRarity,
    pub cost: i64,
    pub blueprint_compat: bool,
    pub eternal_compat: bool,
    pub perishable_compat: bool,
    pub description: Vec<String>,
    pub description_auto: bool,
    pub placeholder: Placeholder,
    pub has_art: bool,
    /// Starting values of this joker's counters. `None` means unused.
    #[serde(default)]
    pub stored: Stored,
    pub rules: Vec<Rule>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Placeholder {
    pub bg: String,
    pub fg: String,
    pub glyph: String,
}

impl Default for Placeholder {
    fn default() -> Self {
        Self {
            bg: "1A1A1A".into(),
            fg: "E5484D".into(),
            glyph: "*".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rule {
    pub trigger: Trigger,
    pub conditions: Vec<Condition>,
    pub effects: Vec<Effect>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Trigger {
    HandScored,
    CardScored,
    CardHeld,
    RetriggerScored,
    CardDiscarded,
    BlindSelected,
    EndOfRound,
    BeforeScoring,
}

impl Trigger {
    fn as_str(self) -> &'static str {
        match self {
            Self::HandScored => "hand_scored",
            Self::CardScored => "card_scored",
            Self::CardHeld => "card_held",
            Self::RetriggerScored => "retrigger_scored",
            Self::CardDiscarded => "card_discarded",
            Self::BlindSelected => "blind_selected",
            Self::EndOfRound => "end_of_round",
            Self::BeforeScoring => "before_scoring",
        }
    }

    fn allows_condition(self, kind: CondKind) -> bool {
        use CondKind::*;
        match self {
            Self::HandScored | Self::BeforeScoring => {
                matches!(kind, HandType | HandSize | NoDiscardsLeft | Chance)
            }
            Self::CardScored => matches!(kind, CardSuit | CardRank | CardFace | HandType | Chance),
            Self::CardHeld => matches!(kind, CardSuit | CardRank | CardFace | Chance),
            Self::RetriggerScored => matches!(kind, CardSuit | CardRank | CardFace | HandType),
            Self::CardDiscarded => matches!(kind, CardSuit | CardRank | CardFace | Chance),
            Self::BlindSelected => matches!(kind, Chance),
            Self::EndOfRound => matches!(kind, NoDiscardsLeft),
        }
    }

    /// Whether this effect is legal on this trigger, including `give_stored`'s
    /// per-trigger stat limits.
    fn allows_effect(self, effect: &Effect) -> bool {
        match (self, effect) {
            (
                Self::HandScored | Self::CardScored,
                Effect::Chips { .. }
                | Effect::Mult { .. }
                | Effect::Xmult { .. }
                | Effect::Dollars { .. }
                | Effect::Grow { .. }
                | Effect::Reset { .. }
                | Effect::GiveStored { .. },
            ) => true,
            (
                Self::CardHeld,
                Effect::Chips { .. }
                | Effect::Mult { .. }
                | Effect::Xmult { .. }
                | Effect::Grow { .. }
                | Effect::Reset { .. },
            ) => true,
            (Self::CardHeld, Effect::GiveStored { stat }) => *stat != Stat::Dollars,
            (Self::RetriggerScored, Effect::Repetitions { .. }) => true,
            (
                Self::CardDiscarded | Self::BlindSelected | Self::EndOfRound,
                Effect::Dollars { .. } | Effect::Grow { .. } | Effect::Reset { .. },
            ) => true,
            (
                Self::CardDiscarded | Self::BlindSelected | Self::EndOfRound,
                Effect::GiveStored { stat },
            ) => *stat == Stat::Dollars,
            (Self::BeforeScoring, Effect::Grow { .. } | Effect::Reset { .. }) => true,
            _ => false,
        }
    }

    fn needs_card(self) -> bool {
        matches!(
            self,
            Self::CardScored | Self::CardHeld | Self::RetriggerScored | Self::CardDiscarded
        )
    }
}

#[derive(Clone, Copy)]
enum CondKind {
    HandType,
    CardSuit,
    CardRank,
    CardFace,
    HandSize,
    NoDiscardsLeft,
    Chance,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Condition {
    HandType { hand: PokerHand, mode: HandMode },
    CardSuit { suit: Suit },
    CardRank { ranks: Vec<u8> },
    CardFace,
    HandSize { op: SizeOp, n: u8 },
    NoDiscardsLeft,
    Chance { one_in: u32 },
}

impl Condition {
    fn kind(&self) -> CondKind {
        match self {
            Self::HandType { .. } => CondKind::HandType,
            Self::CardSuit { .. } => CondKind::CardSuit,
            Self::CardRank { .. } => CondKind::CardRank,
            Self::CardFace => CondKind::CardFace,
            Self::HandSize { .. } => CondKind::HandSize,
            Self::NoDiscardsLeft => CondKind::NoDiscardsLeft,
            Self::Chance { .. } => CondKind::Chance,
        }
    }

    fn kind_name(&self) -> &'static str {
        match self {
            Self::HandType { .. } => "hand_type",
            Self::CardSuit { .. } => "card_suit",
            Self::CardRank { .. } => "card_rank",
            Self::CardFace => "card_face",
            Self::HandSize { .. } => "hand_size",
            Self::NoDiscardsLeft => "no_discards_left",
            Self::Chance { .. } => "chance",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HandMode {
    Is,
    Contains,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SizeOp {
    Lte,
    Gte,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PokerHand {
    #[serde(rename = "High Card")]
    HighCard,
    #[serde(rename = "Pair")]
    Pair,
    #[serde(rename = "Two Pair")]
    TwoPair,
    #[serde(rename = "Three of a Kind")]
    ThreeOfAKind,
    #[serde(rename = "Straight")]
    Straight,
    #[serde(rename = "Flush")]
    Flush,
    #[serde(rename = "Full House")]
    FullHouse,
    #[serde(rename = "Four of a Kind")]
    FourOfAKind,
    #[serde(rename = "Straight Flush")]
    StraightFlush,
    #[serde(rename = "Five of a Kind")]
    FiveOfAKind,
    #[serde(rename = "Flush House")]
    FlushHouse,
    #[serde(rename = "Flush Five")]
    FlushFive,
}

impl PokerHand {
    fn as_str(self) -> &'static str {
        match self {
            Self::HighCard => "High Card",
            Self::Pair => "Pair",
            Self::TwoPair => "Two Pair",
            Self::ThreeOfAKind => "Three of a Kind",
            Self::Straight => "Straight",
            Self::Flush => "Flush",
            Self::FullHouse => "Full House",
            Self::FourOfAKind => "Four of a Kind",
            Self::StraightFlush => "Straight Flush",
            Self::FiveOfAKind => "Five of a Kind",
            Self::FlushHouse => "Flush House",
            Self::FlushFive => "Flush Five",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suit {
    Spades,
    Hearts,
    Clubs,
    Diamonds,
}

impl Suit {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Spades => "Spades",
            Self::Hearts => "Hearts",
            Self::Clubs => "Clubs",
            Self::Diamonds => "Diamonds",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Effect {
    Chips { amount: f64 },
    Mult { amount: f64 },
    Xmult { amount: f64 },
    Dollars { amount: f64 },
    Repetitions { amount: u32 },
    Grow { stat: Stat, amount: f64 },
    Reset { stat: Stat },
    GiveStored { stat: Stat },
}

impl Effect {
    fn kind_name(&self) -> &'static str {
        match self {
            Self::Chips { .. } => "chips",
            Self::Mult { .. } => "mult",
            Self::Xmult { .. } => "xmult",
            Self::Dollars { .. } => "dollars",
            Self::Repetitions { .. } => "repetitions",
            Self::Grow { .. } => "grow",
            Self::Reset { .. } => "reset",
            Self::GiveStored { .. } => "give_stored",
        }
    }

    /// Label used in validation errors. Scaling effects name their stat.
    fn error_label(&self) -> String {
        match self {
            Self::Grow { stat, .. } => format!("grow {}", stat.as_str()),
            Self::Reset { stat } => format!("reset {}", stat.as_str()),
            Self::GiveStored { stat } => format!("give_stored {}", stat.as_str()),
            other => other.kind_name().to_string(),
        }
    }

    fn scale_stat(&self) -> Option<Stat> {
        match self {
            Self::Grow { stat, .. } | Self::Reset { stat } | Self::GiveStored { stat } => {
                Some(*stat)
            }
            _ => None,
        }
    }
}

/// Which effects a slot on an enhancement or seal may use.
#[derive(Clone, Copy)]
pub(super) enum EffectSlot {
    /// Chips, mult, xmult, dollars.
    Scored,
    /// Scored, plus repetitions.
    ScoredRep,
    /// Mult, xmult, and dollars (dollars pay at end of round).
    Held,
    /// Dollars only.
    EndDollars,
}

impl EffectSlot {
    fn name(self) -> &'static str {
        match self {
            Self::Scored | Self::ScoredRep => "scored",
            Self::Held => "held",
            Self::EndDollars => "end_of_round_held",
        }
    }

    fn allows(self, effect: &Effect) -> bool {
        match effect {
            Effect::Chips { .. } => matches!(self, Self::Scored | Self::ScoredRep),
            Effect::Mult { .. } | Effect::Xmult { .. } => !matches!(self, Self::EndDollars),
            Effect::Dollars { .. } => true,
            Effect::Repetitions { .. } => matches!(self, Self::ScoredRep),
            Effect::Grow { .. } | Effect::Reset { .. } | Effect::GiveStored { .. } => false,
        }
    }
}

pub(super) fn check_effect_amount(path: &str, effect: &Effect) -> Result<()> {
    match effect {
        Effect::Chips { amount } | Effect::Mult { amount } | Effect::Dollars { amount } => {
            if !amount.is_finite() {
                return Err(field_err(
                    &format!("{path}.amount"),
                    "must be a finite number",
                ));
            }
        }
        Effect::Xmult { amount } => {
            if !amount.is_finite() {
                return Err(field_err(
                    &format!("{path}.amount"),
                    "must be a finite number",
                ));
            }
            if *amount <= 0.0 {
                return Err(field_err(&format!("{path}.amount"), "must be > 0"));
            }
        }
        Effect::Repetitions { amount } => {
            if !(1..=10).contains(amount) {
                return Err(field_err(&format!("{path}.amount"), "must be 1..10"));
            }
        }
        Effect::Grow { .. } | Effect::Reset { .. } | Effect::GiveStored { .. } => {}
    }
    Ok(())
}

pub(super) fn check_slot_effects(path: &str, slot: EffectSlot, effects: &[Effect]) -> Result<()> {
    for (i, effect) in effects.iter().enumerate() {
        let ep = format!("{path}[{i}]");
        if !slot.allows(effect) {
            return Err(field_err(
                &ep,
                &format!("{} is not valid for {}", effect.error_label(), slot.name()),
            ));
        }
        check_effect_amount(&ep, effect)?;
    }
    Ok(())
}

/// `1`..`4` or a custom rarity key. Untagged so v1 numbers stay numbers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum JokerRarity {
    Vanilla(u8),
    Custom(String),
}

impl Default for JokerRarity {
    fn default() -> Self {
        Self::Vanilla(1)
    }
}

/// Counter the joker stores on `config.extra`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Stat {
    Chips,
    Mult,
    Xmult,
    Dollars,
}

impl Stat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Chips => "chips",
            Self::Mult => "mult",
            Self::Xmult => "xmult",
            Self::Dollars => "dollars",
        }
    }

    fn extra_field(self) -> &'static str {
        match self {
            Self::Chips => "s_chips",
            Self::Mult => "s_mult",
            Self::Xmult => "s_xmult",
            Self::Dollars => "s_dollars",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Chips => 0,
            Self::Mult => 1,
            Self::Xmult => 2,
            Self::Dollars => 3,
        }
    }

    fn each() -> [Self; 4] {
        [Self::Chips, Self::Mult, Self::Xmult, Self::Dollars]
    }
}

/// Starting values. `null` / missing means the counter is unused.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Stored {
    #[serde(default)]
    pub chips: Option<f64>,
    #[serde(default)]
    pub mult: Option<f64>,
    #[serde(default)]
    pub xmult: Option<f64>,
    #[serde(default)]
    pub dollars: Option<f64>,
}

impl Stored {
    fn get(&self, stat: Stat) -> Option<f64> {
        match stat {
            Stat::Chips => self.chips,
            Stat::Mult => self.mult,
            Stat::Xmult => self.xmult,
            Stat::Dollars => self.dollars,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomRarity {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    pub badge_colour: String,
    pub weight: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomConsumableType {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    pub primary_colour: String,
    pub secondary_colour: String,
    pub shop_rate: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomConsumable {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    pub set: String,
    pub cost: i64,
    pub description: Vec<String>,
    pub description_auto: bool,
    pub placeholder: Placeholder,
    pub has_art: bool,
    pub select: SelectRange,
    pub actions: Vec<Action>,
}

/// A vanilla center key, or a key from this mod. Mod keys are stored without
/// the Steamodded prefix; emission adds `<class>_<prefix>_<key>`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ItemRef {
    pub source: ItemSource,
    pub key: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ItemSource {
    Vanilla,
    Mod,
}

/// Class prefix Steamodded prepends (`SMODS.modify_key`). `tag` and `bl` are
/// the full prefix, not a single letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RefClass {
    Joker,
    Consumable,
    Voucher,
    Deck,
    Blind,
    Tag,
    Booster,
    Enhancement,
    /// Seals have no `class_prefix`. The mod prefix is the whole prefix.
    Seal,
    Edition,
}

impl RefClass {
    pub(super) fn prefix(self) -> &'static str {
        match self {
            Self::Joker => "j",
            Self::Consumable => "c",
            Self::Voucher => "v",
            Self::Deck => "b",
            Self::Blind => "bl",
            Self::Tag => "tag",
            Self::Booster => "p",
            Self::Enhancement => "m",
            Self::Seal => "",
            Self::Edition => "e",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Deck {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    pub description: Vec<String>,
    pub description_auto: bool,
    pub placeholder: Placeholder,
    pub has_art: bool,
    #[serde(default)]
    pub start: DeckStart,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct DeckStart {
    #[serde(default)]
    pub dollars: i64,
    #[serde(default)]
    pub hands: i64,
    #[serde(default)]
    pub discards: i64,
    #[serde(default)]
    pub hand_size: i64,
    #[serde(default)]
    pub joker_slots: i64,
    #[serde(default)]
    pub consumable_slots: i64,
    #[serde(default)]
    pub suits: Option<Vec<CardSuit>>,
    #[serde(default)]
    pub ranks: Option<Vec<CardRank>>,
    #[serde(default)]
    pub enhancement: Option<EnhancementPick>,
    #[serde(default)]
    pub jokers: Vec<ItemRef>,
    #[serde(default)]
    pub consumables: Vec<ItemRef>,
    #[serde(default)]
    pub vouchers: Vec<ItemRef>,
}

fn default_voucher_cost() -> i64 {
    10
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Voucher {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    #[serde(default = "default_voucher_cost")]
    pub cost: i64,
    #[serde(default)]
    pub requires: Option<ItemRef>,
    pub description: Vec<String>,
    pub description_auto: bool,
    pub placeholder: Placeholder,
    pub has_art: bool,
    #[serde(default)]
    pub effects: Vec<VoucherEffect>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VoucherEffect {
    HandSize { amount: i64 },
    Hands { amount: i64 },
    Discards { amount: i64 },
    JokerSlots { amount: i64 },
    ConsumableSlots { amount: i64 },
    ShopSlots { amount: i64 },
    Dollars { amount: i64 },
    InterestCap { amount: i64 },
    RerollDiscount { amount: i64 },
    ShopDiscount { percent: i64 },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Challenge {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    pub deck: ItemRef,
    #[serde(default)]
    pub rules: Vec<ChallengeRule>,
    #[serde(default)]
    pub modifiers: ChallengeModifiers,
    #[serde(default)]
    pub jokers: Vec<ChallengeJoker>,
    #[serde(default)]
    pub consumables: Vec<ItemRef>,
    #[serde(default)]
    pub vouchers: Vec<ItemRef>,
    #[serde(default)]
    pub banned: ChallengeBanned,
    #[serde(default)]
    pub suits: Option<Vec<CardSuit>>,
    #[serde(default)]
    pub ranks: Option<Vec<CardRank>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ChallengeRule {
    pub id: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct ChallengeModifiers {
    #[serde(default)]
    pub dollars: Option<i64>,
    #[serde(default)]
    pub hands: Option<i64>,
    #[serde(default)]
    pub discards: Option<i64>,
    #[serde(default)]
    pub hand_size: Option<i64>,
    #[serde(default)]
    pub joker_slots: Option<i64>,
    #[serde(default)]
    pub consumable_slots: Option<i64>,
    #[serde(default)]
    pub reroll_cost: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ChallengeJoker {
    pub item: ItemRef,
    pub eternal: bool,
    #[serde(default)]
    pub edition: Option<ChallengeEdition>,
}

/// Edition id without the `e_` prefix, as `SMODS.Challenge` jokers expect.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChallengeEdition {
    Foil,
    Holo,
    Polychrome,
    Negative,
}

impl ChallengeEdition {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Foil => "foil",
            Self::Holo => "holo",
            Self::Polychrome => "polychrome",
            Self::Negative => "negative",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct ChallengeBanned {
    #[serde(default)]
    pub jokers: Vec<ItemRef>,
    #[serde(default)]
    pub consumables: Vec<ItemRef>,
    #[serde(default)]
    pub vouchers: Vec<ItemRef>,
    #[serde(default)]
    pub tags: Vec<ItemRef>,
    #[serde(default)]
    pub blinds: Vec<ItemRef>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    pub name: String,
    pub description: Vec<String>,
    pub description_auto: bool,
    pub placeholder: Placeholder,
    pub has_art: bool,
    #[serde(default = "default_min_ante")]
    pub min_ante: u8,
    pub reward: TagReward,
}

fn default_min_ante() -> u8 {
    1
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TagReward {
    Dollars {
        amount: i64,
    },
    Booster {
        pack: ItemRef,
    },
    Create {
        #[serde(default)]
        item: Option<ItemRef>,
        set: String,
        #[serde(default)]
        rarity: Option<JokerRarity>,
    },
    FreeReroll {
        count: u32,
    },
}

fn default_boss_min() -> i64 {
    1
}

fn default_chips_mult() -> i64 {
    2
}

fn default_blind_dollars() -> i64 {
    5
}

fn default_booster_cost() -> i64 {
    4
}

fn default_booster_weight() -> i64 {
    1
}

fn default_booster_size() -> i64 {
    3
}

fn default_booster_choose() -> i64 {
    1
}

fn default_pack_set() -> String {
    "Joker".into()
}

fn default_rate_weight() -> i64 {
    5
}

fn default_xmult() -> f64 {
    1.0
}

fn default_white() -> String {
    "FFFFFF".into()
}

fn default_pack_colour() -> String {
    "4C6EF5".into()
}

/// How often a boss shows up. `min` / `max` are the SMODS ante fields.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct BlindBoss {
    #[serde(default = "default_boss_min")]
    pub min_ante: i64,
    #[serde(default)]
    pub max_ante: Option<i64>,
    #[serde(default)]
    pub showdown: bool,
}

impl Default for BlindBoss {
    fn default() -> Self {
        Self {
            min_ante: 1,
            max_ante: None,
            showdown: false,
        }
    }
}

/// `banned` blocks those hands. `only` blocks every other hand.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HandLimit {
    Banned,
    Only,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BlindDebuff {
    Suit {
        suit: Suit,
    },
    Face,
    Ranks {
        ranks: Vec<u8>,
    },
    HandTypes {
        hands: Vec<PokerHand>,
        mode: HandLimit,
    },
    MaxCards {
        n: u8,
    },
    MinCards {
        n: u8,
    },
    HandSize {
        delta: i64,
    },
    LoseDollarsPerCard {
        amount: i64,
    },
    HalveBase,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Blind {
    #[serde(default)]
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Vec<String>,
    #[serde(default)]
    pub description_auto: bool,
    #[serde(default)]
    pub placeholder: Placeholder,
    #[serde(default)]
    pub has_art: bool,
    #[serde(default)]
    pub boss: BlindBoss,
    /// Score requirement relative to the ante base. SMODS field `mult`.
    #[serde(default = "default_chips_mult")]
    pub chips_mult: i64,
    #[serde(default = "default_blind_dollars")]
    pub dollars: i64,
    #[serde(default = "default_pack_colour")]
    pub colour: String,
    #[serde(default)]
    pub debuffs: Vec<BlindDebuff>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct BoosterContents {
    #[serde(default = "default_pack_set")]
    pub set: String,
    #[serde(default)]
    pub only_mod: bool,
}

impl Default for BoosterContents {
    fn default() -> Self {
        Self {
            set: "Joker".into(),
            only_mod: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Booster {
    #[serde(default)]
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Vec<String>,
    #[serde(default)]
    pub description_auto: bool,
    #[serde(default)]
    pub placeholder: Placeholder,
    #[serde(default)]
    pub has_art: bool,
    #[serde(default = "default_booster_cost")]
    pub cost: i64,
    #[serde(default = "default_booster_weight")]
    pub weight: i64,
    #[serde(default = "default_booster_size")]
    pub size: i64,
    #[serde(default = "default_booster_choose")]
    pub choose: i64,
    #[serde(default)]
    pub contents: BoosterContents,
    #[serde(default)]
    pub draw_hand: bool,
    #[serde(default = "default_pack_colour")]
    pub colour: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomEnhancement {
    #[serde(default)]
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Vec<String>,
    #[serde(default)]
    pub description_auto: bool,
    #[serde(default)]
    pub placeholder: Placeholder,
    #[serde(default)]
    pub has_art: bool,
    /// SMODS field `replace_base_card`.
    #[serde(default)]
    pub replace_base: bool,
    #[serde(default)]
    pub no_rank: bool,
    #[serde(default)]
    pub no_suit: bool,
    #[serde(default)]
    pub always_scores: bool,
    /// Chips, mult, xmult, dollars when the card scores.
    #[serde(default)]
    pub scored: Vec<Effect>,
    /// Mult and xmult while held. Dollars pay at end of round.
    #[serde(default)]
    pub held: Vec<Effect>,
    /// `1` in N destroyed after scoring. `None` never destroys.
    #[serde(default)]
    pub destroy_chance: Option<u32>,
    #[serde(default = "default_rate_weight")]
    pub weight: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
pub struct SealDiscard {
    /// `Tarot`, `Planet`, `Spectral`, or nothing.
    #[serde(default)]
    pub create: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomSeal {
    #[serde(default)]
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Vec<String>,
    #[serde(default)]
    pub description_auto: bool,
    #[serde(default)]
    pub placeholder: Placeholder,
    #[serde(default)]
    pub has_art: bool,
    #[serde(default = "default_white")]
    pub badge_colour: String,
    /// Scoring effects, including repetitions.
    #[serde(default)]
    pub scored: Vec<Effect>,
    /// Dollars while held at end of round (`get_p_dollars`).
    #[serde(default)]
    pub end_of_round_held: Vec<Effect>,
    #[serde(default)]
    pub on_discard: SealDiscard,
    #[serde(default = "default_rate_weight")]
    pub weight: i64,
}

/// Which vanilla shader to reuse. `none` is SMODS `shader = false`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum EditionLook {
    Foil,
    Holo,
    Polychrome,
    Negative,
    #[default]
    None,
}

impl EditionLook {
    fn shader_lua(self) -> &'static str {
        match self {
            Self::Foil => "\"foil\"",
            Self::Holo => "\"holo\"",
            Self::Polychrome => "\"polychrome\"",
            Self::Negative => "\"negative\"",
            Self::None => "false",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomEdition {
    #[serde(default)]
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: Vec<String>,
    #[serde(default)]
    pub description_auto: bool,
    #[serde(default)]
    pub look: EditionLook,
    #[serde(default)]
    pub chips: f64,
    #[serde(default)]
    pub mult: f64,
    #[serde(default = "default_xmult")]
    pub xmult: f64,
    #[serde(default)]
    pub extra_slot: bool,
    #[serde(default)]
    pub weight: i64,
    #[serde(default)]
    pub in_shop: bool,
    #[serde(default)]
    pub extra_cost: i64,
}

/// A vanilla suit name or a bare mod suit key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum CardSuit {
    Vanilla(Suit),
    Mod(String),
}

/// A vanilla rank (`2`..=`14`) or a bare mod rank key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum CardRank {
    Vanilla(u8),
    Mod(String),
}

fn default_after() -> CardRank {
    CardRank::Vanilla(10)
}

fn default_one() -> f64 {
    1.0
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum PoolMode {
    #[default]
    Always,
    DeckOnly,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    #[default]
    Replace,
    Music,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MusicWhen {
    Always,
    Shop,
    Boss,
    Booster,
    MainMenu,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CustomSuit {
    #[serde(default)]
    pub key: String,
    /// Hand-written Lua for this item. Empty for most projects.
    #[serde(default, skip_serializing_if = "ItemCode::is_empty")]
    pub code: ItemCode,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub glyph: String,
    #[serde(default = "default_lc")]
    pub lc_colour: String,
    #[serde(default = "default_hc")]
    pub hc_colour: String,
    #[serde(default)]
    pub has_icon: bool,
    #[serde(default)]
    pub in_pool: PoolMode,
}

fn default_lc() -> String {
    "E44B4B".into()
}

fn default_hc() -> String {
    "3D4A6B".into()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomRank {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub shorthand: String,
    #[serde(default = "default_nominal")]
    pub nominal: i64,
    #[serde(default)]
    pub face: bool,
    #[serde(default = "default_after")]
    pub after: CardRank,
    #[serde(default)]
    pub straight_edge: bool,
    #[serde(default)]
    pub in_pool: PoolMode,
}

fn default_nominal() -> i64 {
    10
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SoundAsset {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: SoundKind,
    #[serde(default)]
    pub replaces: Option<String>,
    #[serde(default)]
    pub when: Option<MusicWhen>,
    #[serde(default = "default_one")]
    pub volume: f64,
    #[serde(default = "default_one")]
    pub pitch: f64,
    #[serde(default)]
    pub has_file: bool,
    /// Set when audio is uploaded. Install also detects `.ogg` / `.wav` on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ext: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TexturePatch {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub atlas: String,
    #[serde(default)]
    pub x: i64,
    #[serde(default)]
    pub y: i64,
    #[serde(default)]
    pub has_art: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SelectRange {
    pub min: u8,
    pub max: u8,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Enhancement {
    Bonus,
    Mult,
    Wild,
    Glass,
    Steel,
    Stone,
    Gold,
    Lucky,
}

impl Enhancement {
    /// `G.P_CENTERS` key. Vanilla centers, unchanged by Steamodded.
    fn center_key(self) -> &'static str {
        match self {
            Self::Bonus => "m_bonus",
            Self::Mult => "m_mult",
            Self::Wild => "m_wild",
            Self::Glass => "m_glass",
            Self::Steel => "m_steel",
            Self::Stone => "m_stone",
            Self::Gold => "m_gold",
            Self::Lucky => "m_lucky",
        }
    }

    fn display_name(self, plural: bool) -> &'static str {
        match (self, plural) {
            (Self::Bonus, false) => "Bonus Card",
            (Self::Bonus, true) => "Bonus Cards",
            (Self::Mult, false) => "Mult Card",
            (Self::Mult, true) => "Mult Cards",
            (Self::Wild, false) => "Wild Card",
            (Self::Wild, true) => "Wild Cards",
            (Self::Glass, false) => "Glass Card",
            (Self::Glass, true) => "Glass Cards",
            (Self::Steel, false) => "Steel Card",
            (Self::Steel, true) => "Steel Cards",
            (Self::Stone, false) => "Stone Card",
            (Self::Stone, true) => "Stone Cards",
            (Self::Gold, false) => "Gold Card",
            (Self::Gold, true) => "Gold Cards",
            (Self::Lucky, false) => "Lucky Card",
            (Self::Lucky, true) => "Lucky Cards",
        }
    }

    fn from_center_key(key: &str) -> Option<Self> {
        Some(match key {
            "m_bonus" => Self::Bonus,
            "m_mult" => Self::Mult,
            "m_wild" => Self::Wild,
            "m_glass" => Self::Glass,
            "m_steel" => Self::Steel,
            "m_stone" => Self::Stone,
            "m_gold" => Self::Gold,
            "m_lucky" => Self::Lucky,
            _ => return None,
        })
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seal {
    #[serde(alias = "gold")]
    Gold,
    #[serde(alias = "red")]
    Red,
    #[serde(alias = "blue")]
    Blue,
    #[serde(alias = "purple")]
    Purple,
}

impl Seal {
    fn as_str(self) -> &'static str {
        match self {
            Self::Gold => "Gold",
            Self::Red => "Red",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Edition {
    Foil,
    Holo,
    Polychrome,
    Negative,
}

impl Edition {
    fn display_name(self) -> &'static str {
        match self {
            Self::Foil => "Foil",
            Self::Holo => "Holographic",
            Self::Polychrome => "Polychrome",
            Self::Negative => "Negative",
        }
    }

    /// Table passed to `card:set_edition`.
    fn lua_table(self) -> &'static str {
        match self {
            Self::Foil => "{ foil = true }",
            Self::Holo => "{ holo = true }",
            Self::Polychrome => "{ polychrome = true }",
            Self::Negative => "{ negative = true }",
        }
    }

    fn from_center_key(key: &str) -> Option<Self> {
        Some(match key {
            "e_foil" => Self::Foil,
            "e_holo" => Self::Holo,
            "e_polychrome" => Self::Polychrome,
            "e_negative" => Self::Negative,
            _ => return None,
        })
    }
}

/// What the ui sends now (`{ source, key }`), or a plain vanilla name from an
/// older project (`gold`, `foil`, `Gold`). Serializing writes that same form.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum EnhancementPick {
    Ref(ItemRef),
    Vanilla(Enhancement),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum SealPick {
    Ref(ItemRef),
    Vanilla(Seal),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum EditionPick {
    Ref(ItemRef),
    Vanilla(Edition),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EditionTarget {
    Selected,
    RandomJoker,
}

/// Hand argument of `level_up_hand`: a poker hand, or `"most_played"`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum LevelHand {
    MostPlayed(MostPlayedHand),
    Hand(PokerHand),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum MostPlayedHand {
    #[serde(rename = "most_played")]
    MostPlayed,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    Enhance {
        enhancement: EnhancementPick,
    },
    SetSuit {
        suit: Suit,
    },
    RankUp {
        amount: u32,
    },
    AddSeal {
        seal: SealPick,
    },
    AddEdition {
        edition: EditionPick,
        target: EditionTarget,
    },
    DestroySelected,
    CopySelected {
        copies: u32,
    },
    Money {
        amount: f64,
    },
    DoubleMoney {
        max: u32,
    },
    LevelUpHand {
        hand: LevelHand,
        levels: u32,
    },
    Create {
        set: String,
        count: u32,
    },
}

impl Action {
    fn needs_selection(&self) -> bool {
        match self {
            Self::Enhance { .. }
            | Self::SetSuit { .. }
            | Self::RankUp { .. }
            | Self::AddSeal { .. }
            | Self::DestroySelected
            | Self::CopySelected { .. } => true,
            Self::AddEdition { target, .. } => *target == EditionTarget::Selected,
            Self::Money { .. }
            | Self::DoubleMoney { .. }
            | Self::LevelUpHand { .. }
            | Self::Create { .. } => false,
        }
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct GeneratedMod {
    pub main_lua: String,
    pub manifest_json: String,
    pub warnings: Vec<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct InstallResult {
    pub folder: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct CreatorStatus {
    pub installed: bool,
    pub folder: Option<String>,
    pub outdated: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ExportResult {
    pub path: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct CreatorMarker {
    id: String,
    hash: String,
}

// ---------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------

/// Stable id (`[a-z0-9_]{1,32}`) made from a display name.
pub fn id_from_name(name: &str) -> String {
    slug_key(name)
}

/// Joker key. Same rules as [`id_from_name`].
pub fn key_from_name(name: &str) -> String {
    slug_key(name)
}

/// Steamodded prefix (`[a-z][a-z0-9]{1,9}`) made from a display name.
pub fn prefix_from_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            let c = c.to_ascii_lowercase();
            if out.is_empty() && !c.is_ascii_lowercase() {
                continue;
            }
            out.push(c);
            if out.len() == 10 {
                break;
            }
        }
    }
    if out.is_empty() {
        out.push('m');
    }
    while out.len() < 2 {
        out.push('x');
    }
    out
}

fn slug_key(name: &str) -> String {
    let mut out = String::new();
    let mut prev_us = false;
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            if out.len() == 32 {
                break;
            }
            out.push(c.to_ascii_lowercase());
            prev_us = false;
        } else if !prev_us && !out.is_empty() && out.len() < 32 {
            out.push('_');
            prev_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() { "mod".into() } else { out }
}

fn is_id(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=32).contains(&b.len())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

fn is_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=10).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

fn is_version(s: &str) -> bool {
    let mut parts = s.splitn(2, ['-', '+']);
    let core = parts.next().unwrap_or("");
    let nums: Vec<&str> = core.split('.').collect();
    if nums.len() != 3
        || nums
            .iter()
            .any(|n| n.is_empty() || !n.bytes().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    match parts.next() {
        None => true,
        Some(rest) => {
            !rest.is_empty()
                && rest
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-')
        }
    }
}

fn normalise_hex(s: &str) -> Option<String> {
    let t = s.trim().trim_start_matches('#');
    if t.len() == 6 && t.bytes().all(|c| c.is_ascii_hexdigit()) {
        Some(t.to_ascii_uppercase())
    } else {
        None
    }
}

fn has_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control())
}

fn field_err(path: &str, msg: &str) -> Error {
    Error::msg(format!("{path}: {msg}"))
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

fn normalise(m: &mut CreatorMod) -> Result<()> {
    m.id = m.id.trim().to_string();
    m.name = m.name.trim().to_string();
    m.author = m.author.trim().to_string();
    if m.author.is_empty() {
        // Older app versions made new mods with no author, which then failed every save.
        m.author = "Anonymous".to_string();
    }
    m.description = m.description.trim().to_string();
    m.version = m.version.trim().to_string();
    m.prefix = m.prefix.trim().to_string();
    m.badge_colour = m.badge_colour.trim().to_string();

    if !is_id(&m.id) {
        return Err(field_err("id", "must match [a-z0-9_]{1,32}"));
    }
    if crate::is_windows_reserved_name(&m.id) {
        return Err(field_err("id", "must not be a reserved file name"));
    }
    if m.name.is_empty() {
        return Err(field_err("name", "must not be empty"));
    }
    if m.name.chars().count() > 80 || has_control(&m.name) {
        return Err(field_err("name", "must be 1..80 characters"));
    }
    if m.author.chars().count() > 80 || has_control(&m.author) {
        return Err(field_err("author", "must be at most 80 characters"));
    }
    if m.description.chars().count() > 2000 || has_control(&m.description) {
        return Err(field_err("description", "must be at most 2000 characters"));
    }
    if !is_version(&m.version) {
        return Err(field_err("version", "must look like 1.0.0"));
    }
    let names = name_book(m);
    if m.prefix.is_empty() {
        m.prefix = prefix_from_name(&m.name);
    }
    if !is_prefix(&m.prefix) {
        return Err(field_err("prefix", "must match [a-z][a-z0-9]{1,9}"));
    }
    if m.badge_colour.is_empty() {
        m.badge_colour = "E5484D".into();
    }
    m.badge_colour = normalise_hex(&m.badge_colour)
        .ok_or_else(|| field_err("badge_colour", "must be RRGGBB"))?;

    let mut rarity_keys = HashSet::new();
    for (i, r) in m.rarities.iter_mut().enumerate() {
        rarity::normalise_rarity(i, r, &mut rarity_keys)?;
    }
    let mut type_keys = HashSet::new();
    for (i, t) in m.consumable_types.iter_mut().enumerate() {
        card_type::normalise_consumable_type(i, t, &mut type_keys)?;
    }

    let mut seen = HashSet::new();
    for (i, j) in m.jokers.iter_mut().enumerate() {
        joker::normalise_joker(i, j, &mut seen, &rarity_keys)?;
    }
    for (i, c) in m.consumables.iter_mut().enumerate() {
        consumable::normalise_consumable(i, c, &mut seen, &type_keys, &names)?;
    }
    for (i, d) in m.decks.iter_mut().enumerate() {
        deck::normalise_deck(i, d, &mut seen, &names)?;
    }
    for (i, v) in m.vouchers.iter_mut().enumerate() {
        voucher::normalise_voucher(i, v, &mut seen)?;
    }
    for (i, t) in m.tags.iter_mut().enumerate() {
        tag::normalise_tag(i, t, &mut seen)?;
    }
    for (i, b) in m.blinds.iter_mut().enumerate() {
        blind::normalise_blind(i, b, &mut seen)?;
    }
    for (i, b) in m.boosters.iter_mut().enumerate() {
        booster::normalise_booster(i, b, &mut seen, &type_keys)?;
    }
    for (i, e) in m.enhancements.iter_mut().enumerate() {
        enhancement::normalise_enhancement(i, e, &mut seen)?;
    }
    for (i, s) in m.seals.iter_mut().enumerate() {
        seal::normalise_seal(i, s, &mut seen)?;
    }
    let mut edition_keys = HashSet::new();
    for (i, e) in m.editions.iter_mut().enumerate() {
        edition::normalise_edition(i, e, &mut edition_keys)?;
    }
    for (i, s) in m.suits.iter_mut().enumerate() {
        suit::normalise_suit(i, s, &mut seen)?;
    }
    for (i, r) in m.ranks.iter_mut().enumerate() {
        rank::normalise_rank(i, r, &mut seen)?;
    }
    rank::check_rank_graph(m)?;
    let mut sound_objects = HashSet::new();
    for (i, s) in m.sounds.iter_mut().enumerate() {
        sound::normalise_sound(i, s, &mut seen, &mut sound_objects)?;
    }
    for (i, t) in m.textures.iter_mut().enumerate() {
        texture::normalise_texture(i, t, &mut seen)?;
    }
    let mut challenge_keys = HashSet::new();
    for (i, c) in m.challenges.iter_mut().enumerate() {
        challenge::normalise_challenge(i, c, &mut challenge_keys)?;
    }
    // Refs are checked after every key exists, so a voucher can require one
    // that is declared later in the list. Keys were trimmed in the pass above.
    deck::check_deck_refs(m)?;
    voucher::check_voucher_refs(m)?;
    tag::check_tag_refs(m, &type_keys, &rarity_keys)?;
    challenge::check_challenge_refs(m)?;
    consumable::check_consumable_refs(m)?;
    booster::check_booster_pools(m)?;
    for (i, d) in m.decks.iter().enumerate() {
        if let Some(suits) = &d.start.suits {
            suit::check_listed_suits(&format!("decks[{i}].start.suits"), suits, m)?;
        }
        if let Some(ranks) = &d.start.ranks {
            rank::check_listed_ranks(&format!("decks[{i}].start.ranks"), ranks, m)?;
        }
    }
    for (i, c) in m.challenges.iter().enumerate() {
        if let Some(suits) = &c.suits {
            suit::check_listed_suits(&format!("challenges[{i}].suits"), suits, m)?;
        }
        if let Some(ranks) = &c.ranks {
            rank::check_listed_ranks(&format!("challenges[{i}].ranks"), ranks, m)?;
        }
    }
    code::normalise_code(m)?;
    Ok(())
}

fn check_key(path: &str, key: &str, seen: &mut HashSet<String>) -> Result<()> {
    if !is_id(key) {
        return Err(field_err(path, "must match [a-z0-9_]{1,32}"));
    }
    if crate::is_windows_reserved_name(key) {
        return Err(field_err(path, "must not be a reserved file name"));
    }
    if !seen.insert(key.to_string()) {
        return Err(field_err(path, "duplicate key"));
    }
    Ok(())
}

fn check_display_name(path: &str, name: &str) -> Result<()> {
    if name.is_empty() || name.chars().count() > 64 || has_control(name) {
        return Err(field_err(path, "must be 1..64 characters"));
    }
    Ok(())
}

pub(super) fn check_placeholder(path: &str, ph: &mut Placeholder) -> Result<()> {
    ph.glyph = ph.glyph.trim().to_string();
    ph.bg =
        normalise_hex(&ph.bg).ok_or_else(|| field_err(&format!("{path}.bg"), "must be RRGGBB"))?;
    ph.fg =
        normalise_hex(&ph.fg).ok_or_else(|| field_err(&format!("{path}.fg"), "must be RRGGBB"))?;
    if ph.glyph.chars().count() > 32 || has_control(&ph.glyph) {
        return Err(field_err(
            &format!("{path}.glyph"),
            "must be at most 32 characters",
        ));
    }
    Ok(())
}

pub(super) fn check_lines(path: &str, lines: &[String]) -> Result<()> {
    if lines.len() > 200 {
        return Err(field_err(path, "too many lines"));
    }
    for (li, line) in lines.iter().enumerate() {
        if line.chars().count() > 400 || has_control(line) {
            return Err(field_err(
                &format!("{path}[{li}]"),
                "must be at most 400 characters",
            ));
        }
    }
    Ok(())
}

pub(super) fn check_i64(path: &str, n: i64, lo: i64, hi: i64) -> Result<()> {
    if !(lo..=hi).contains(&n) {
        return Err(field_err(path, &format!("must be {lo}..{hi}")));
    }
    Ok(())
}

/// Rank `value` Steamodded compares in `initial_deck` (`v.value`).
pub(super) fn rank_value_name(r: u8) -> &'static str {
    match r {
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        9 => "9",
        10 => "10",
        11 => "Jack",
        12 => "Queen",
        13 => "King",
        14 => "Ace",
        _ => "2",
    }
}

/// Rank `card_key` used by challenge `yes_ranks` (`"T"` for 10).
pub(super) fn rank_card_key(r: u8) -> &'static str {
    match r {
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        9 => "9",
        10 => "T",
        11 => "J",
        12 => "Q",
        13 => "K",
        14 => "A",
        _ => "2",
    }
}

pub(super) fn suit_card_key(s: Suit) -> &'static str {
    match s {
        Suit::Spades => "S",
        Suit::Hearts => "H",
        Suit::Clubs => "C",
        Suit::Diamonds => "D",
    }
}

pub(super) fn normalise_ranks(path: &str, ranks: &mut Vec<u8>) -> Result<()> {
    if ranks.is_empty() {
        return Err(field_err(path, "must not be empty"));
    }
    for r in ranks.iter() {
        if !(2..=14).contains(r) {
            return Err(field_err(path, "must be 2..14"));
        }
    }
    ranks.sort_unstable();
    ranks.dedup();
    Ok(())
}

/// Internal name of a vanilla deck. `Back:register` stores this on `name`,
/// and a challenge's `deck.type` has to match it.
pub(super) fn vanilla_deck_name(key: &str) -> Option<&'static str> {
    Some(match key {
        "b_red" => "Red Deck",
        "b_blue" => "Blue Deck",
        "b_yellow" => "Yellow Deck",
        "b_green" => "Green Deck",
        "b_black" => "Black Deck",
        "b_magic" => "Magic Deck",
        "b_nebula" => "Nebula Deck",
        "b_ghost" => "Ghost Deck",
        "b_abandoned" => "Abandoned Deck",
        "b_checkered" => "Checkered Deck",
        "b_zodiac" => "Zodiac Deck",
        "b_painted" => "Painted Deck",
        "b_anaglyph" => "Anaglyph Deck",
        "b_plasma" => "Plasma Deck",
        "b_erratic" => "Erratic Deck",
        _ => return None,
    })
}

pub(super) fn full_item_key(mod_prefix: &str, class: RefClass, r: &ItemRef) -> String {
    match r.source {
        ItemSource::Vanilla => r.key.clone(),
        ItemSource::Mod if class == RefClass::Seal => format!("{mod_prefix}_{}", r.key),
        ItemSource::Mod => format!("{}_{}_{}", class.prefix(), mod_prefix, r.key),
    }
}

fn is_lua_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub(super) fn lua_center(key: &str) -> String {
    if is_lua_ident(key) {
        format!("G.P_CENTERS.{key}")
    } else {
        format!("G.P_CENTERS[{}]", lua_quote(key))
    }
}

pub(super) fn trim_enhancement_pick(pick: &mut EnhancementPick) {
    if let EnhancementPick::Ref(r) = pick {
        trim_ref(r);
    }
}

pub(super) fn trim_seal_pick(pick: &mut SealPick) {
    if let SealPick::Ref(r) = pick {
        trim_ref(r);
    }
}

pub(super) fn trim_edition_pick(pick: &mut EditionPick) {
    if let EditionPick::Ref(r) = pick {
        trim_ref(r);
    }
}

pub(super) fn check_enhancement_pick(
    path: &str,
    pick: &EnhancementPick,
    m: &CreatorMod,
) -> Result<()> {
    match pick {
        EnhancementPick::Vanilla(_) => Ok(()),
        EnhancementPick::Ref(r) => check_item_ref(path, RefClass::Enhancement, r, m),
    }
}

pub(super) fn check_seal_pick(path: &str, pick: &SealPick, m: &CreatorMod) -> Result<()> {
    match pick {
        SealPick::Vanilla(_) => Ok(()),
        SealPick::Ref(r) => check_item_ref(path, RefClass::Seal, r, m),
    }
}

pub(super) fn check_edition_pick(path: &str, pick: &EditionPick, m: &CreatorMod) -> Result<()> {
    match pick {
        EditionPick::Vanilla(_) => Ok(()),
        EditionPick::Ref(r) => check_item_ref(path, RefClass::Edition, r, m),
    }
}

pub(super) fn enhancement_center_key(m: &CreatorMod, pick: &EnhancementPick) -> String {
    match pick {
        EnhancementPick::Vanilla(e) => e.center_key().to_string(),
        EnhancementPick::Ref(r) => full_item_key(&m.prefix, RefClass::Enhancement, r),
    }
}

pub(super) fn edition_set_arg(m: &CreatorMod, pick: &EditionPick) -> String {
    match pick {
        EditionPick::Vanilla(e) => e.lua_table().to_string(),
        EditionPick::Ref(r) if r.source == ItemSource::Vanilla => {
            let short = r.key.strip_prefix("e_").unwrap_or(r.key.as_str());
            if is_lua_ident(short) {
                format!("{{ {short} = true }}")
            } else {
                format!("{{ [{}] = true }}", lua_quote(short))
            }
        }
        EditionPick::Ref(r) => lua_quote(&full_item_key(&m.prefix, RefClass::Edition, r)),
    }
}

pub(super) fn seal_set_arg(m: &CreatorMod, pick: &SealPick) -> String {
    let key = match pick {
        SealPick::Vanilla(s) => s.as_str().to_string(),
        SealPick::Ref(r) => full_item_key(&m.prefix, RefClass::Seal, r),
    };
    lua_quote(&key)
}

/// Names captured before validation mutates keys, so auto text can name a
/// mod enhancement, seal, or edition while those lists are not borrowed.
pub(super) struct NameBook {
    enhancements: Vec<(String, String)>,
    seals: Vec<(String, String)>,
    editions: Vec<(String, String)>,
}

fn name_book(m: &CreatorMod) -> NameBook {
    fn rows<T>(
        items: &[T],
        key: impl Fn(&T) -> &str,
        name: impl Fn(&T) -> &str,
    ) -> Vec<(String, String)> {
        items
            .iter()
            .map(|item| (key(item).trim().to_string(), name(item).trim().to_string()))
            .collect()
    }
    NameBook {
        enhancements: rows(&m.enhancements, |e| &e.key, |e| &e.name),
        seals: rows(&m.seals, |s| &s.key, |s| &s.name),
        editions: rows(&m.editions, |e| &e.key, |e| &e.name),
    }
}

fn book_name<'a>(rows: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let key = key.trim();
    rows.iter()
        .find(|(k, _)| k == key)
        .map(|(_, n)| n.as_str())
        .filter(|n| !n.is_empty())
}

pub(super) fn book_enhancement_label(
    book: &NameBook,
    pick: &EnhancementPick,
    plural: bool,
) -> String {
    match pick {
        EnhancementPick::Vanilla(e) => e.display_name(plural).to_string(),
        EnhancementPick::Ref(r) if r.source == ItemSource::Vanilla => {
            Enhancement::from_center_key(&r.key)
                .map(|e| e.display_name(plural).to_string())
                .unwrap_or_else(|| r.key.clone())
        }
        EnhancementPick::Ref(r) => book_name(&book.enhancements, &r.key)
            .unwrap_or(r.key.as_str())
            .to_string(),
    }
}

pub(super) fn book_seal_label(book: &NameBook, pick: &SealPick) -> String {
    match pick {
        SealPick::Vanilla(s) => s.as_str().to_string(),
        SealPick::Ref(r) if r.source == ItemSource::Vanilla => r.key.clone(),
        SealPick::Ref(r) => book_name(&book.seals, &r.key)
            .unwrap_or(r.key.as_str())
            .to_string(),
    }
}

pub(super) fn book_edition_label(book: &NameBook, pick: &EditionPick) -> String {
    match pick {
        EditionPick::Vanilla(e) => e.display_name().to_string(),
        EditionPick::Ref(r) if r.source == ItemSource::Vanilla => Edition::from_center_key(&r.key)
            .map(Edition::display_name)
            .unwrap_or("Edition")
            .to_string(),
        EditionPick::Ref(r) => book_name(&book.editions, &r.key)
            .unwrap_or(r.key.as_str())
            .to_string(),
    }
}

fn is_vanilla_key(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=64).contains(&b.len())
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'_')
}

fn mod_has(m: &CreatorMod, class: RefClass, key: &str) -> bool {
    match class {
        RefClass::Joker => m.jokers.iter().any(|j| j.key == key),
        RefClass::Consumable => m.consumables.iter().any(|c| c.key == key),
        RefClass::Voucher => m.vouchers.iter().any(|v| v.key == key),
        RefClass::Deck => m.decks.iter().any(|d| d.key == key),
        RefClass::Tag => m.tags.iter().any(|t| t.key == key),
        RefClass::Blind => m.blinds.iter().any(|b| b.key == key),
        RefClass::Booster => m.boosters.iter().any(|b| b.key == key),
        RefClass::Enhancement => m.enhancements.iter().any(|e| e.key == key),
        RefClass::Seal => m.seals.iter().any(|s| s.key == key),
        RefClass::Edition => m.editions.iter().any(|e| e.key == key),
    }
}

pub(super) fn trim_ref(r: &mut ItemRef) {
    r.key = r.key.trim().to_string();
}

pub(super) fn check_item_ref(
    path: &str,
    class: RefClass,
    r: &ItemRef,
    m: &CreatorMod,
) -> Result<()> {
    match r.source {
        ItemSource::Vanilla => {
            if class == RefClass::Seal {
                if !matches!(r.key.as_str(), "Gold" | "Red" | "Blue" | "Purple") {
                    return Err(field_err(
                        &format!("{path}.key"),
                        "must be Gold, Red, Blue, or Purple",
                    ));
                }
                return Ok(());
            }
            if !is_vanilla_key(&r.key) {
                return Err(field_err(&format!("{path}.key"), "must be a vanilla key"));
            }
            let pfx = class.prefix();
            if !r.key.starts_with(&format!("{pfx}_")) {
                return Err(field_err(
                    &format!("{path}.key"),
                    &format!("must start with {pfx}_"),
                ));
            }
            if class == RefClass::Deck && vanilla_deck_name(&r.key).is_none() {
                return Err(field_err(
                    &format!("{path}.key"),
                    "must be a vanilla deck key",
                ));
            }
            if class == RefClass::Enhancement && Enhancement::from_center_key(&r.key).is_none() {
                return Err(field_err(
                    &format!("{path}.key"),
                    "must be a vanilla enhancement key",
                ));
            }
            if class == RefClass::Edition && Edition::from_center_key(&r.key).is_none() {
                return Err(field_err(
                    &format!("{path}.key"),
                    "must be a vanilla edition key",
                ));
            }
        }
        ItemSource::Mod => {
            if !is_id(&r.key) {
                return Err(field_err(
                    &format!("{path}.key"),
                    "must match [a-z0-9_]{1,32}",
                ));
            }
            if !mod_has(m, class, &r.key) {
                return Err(field_err(
                    &format!("{path}.key"),
                    "must be a key in this mod",
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn signed_delta(n: i64) -> String {
    if n < 0 {
        n.to_string()
    } else {
        format!("+{n}")
    }
}

fn warnings_for(m: &CreatorMod) -> Vec<String> {
    let mut w = Vec::new();
    let empty = m.jokers.is_empty()
        && m.consumables.is_empty()
        && m.decks.is_empty()
        && m.vouchers.is_empty()
        && m.challenges.is_empty()
        && m.tags.is_empty()
        && m.blinds.is_empty()
        && m.boosters.is_empty()
        && m.enhancements.is_empty()
        && m.seals.is_empty()
        && m.editions.is_empty()
        && m.suits.is_empty()
        && m.ranks.is_empty()
        && m.sounds.is_empty()
        && m.textures.is_empty();
    if empty {
        w.push("mod: no jokers".into());
    }
    for (i, j) in m.jokers.iter().enumerate() {
        if j.rules.is_empty() {
            w.push(format!("jokers[{i}]: no rules"));
        }
        if !j.has_art {
            w.push(format!("jokers[{i}]: no art"));
        }
    }
    for (i, c) in m.consumables.iter().enumerate() {
        if !c.has_art {
            w.push(format!("consumables[{i}]: no art"));
        }
    }
    for (i, d) in m.decks.iter().enumerate() {
        if !d.has_art {
            w.push(format!("decks[{i}]: no art"));
        }
    }
    for (i, v) in m.vouchers.iter().enumerate() {
        if !v.has_art {
            w.push(format!("vouchers[{i}]: no art"));
        }
    }
    for (i, t) in m.tags.iter().enumerate() {
        if !t.has_art {
            w.push(format!("tags[{i}]: no art"));
        }
    }
    for (i, b) in m.blinds.iter().enumerate() {
        if !b.has_art {
            w.push(format!("blinds[{i}]: no art"));
        }
    }
    for (i, b) in m.boosters.iter().enumerate() {
        if !b.has_art {
            w.push(format!("boosters[{i}]: no art"));
        }
    }
    for (i, e) in m.enhancements.iter().enumerate() {
        if !e.has_art {
            w.push(format!("enhancements[{i}]: no art"));
        }
    }
    for (i, s) in m.seals.iter().enumerate() {
        if !s.has_art {
            w.push(format!("seals[{i}]: no art"));
        }
    }
    for (i, s) in m.sounds.iter().enumerate() {
        if !s.has_file {
            w.push(format!("sounds[{i}]: no audio file"));
        }
    }
    for (i, t) in m.textures.iter().enumerate() {
        if !t.has_art {
            w.push(format!("textures[{i}]: no art"));
        }
    }
    w.extend(code::code_warnings(m));
    w
}

fn manifest_json(m: &CreatorMod) -> Result<String> {
    #[derive(Serialize)]
    struct Manifest<'a> {
        id: String,
        name: &'a str,
        author: Vec<&'a str>,
        description: &'a str,
        prefix: &'a str,
        main_file: &'a str,
        version: &'a str,
        badge_colour: &'a str,
        dependencies: Vec<&'a str>,
    }
    let manifest = Manifest {
        id: format!("bmm_{}", m.id),
        name: &m.name,
        author: vec![&m.author],
        description: &m.description,
        prefix: &m.prefix,
        main_file: "main.lua",
        version: &m.version,
        badge_colour: &m.badge_colour,
        dependencies: vec![STEAMODDED_DEPENDENCY],
    };
    Ok(serde_json::to_string_pretty(&manifest)?)
}

/// One item's Lua, `(blocks only, what ships)`, by list name and key.
fn emit_item_by_key(m: &CreatorMod, list: &str, key: &str) -> Option<(String, String)> {
    fn pair<T>(
        items: &[T],
        key: &str,
        get_key: impl Fn(&T) -> &str,
        get_code: impl Fn(&T) -> &ItemCode,
        emit: impl Fn(&mut lua::Buf, &T),
    ) -> Option<(String, String)> {
        let item = items.iter().find(|x| get_key(x) == key)?;
        let mut plain = lua::Buf { s: String::new() };
        emit(&mut plain, item);
        let mut shipped = lua::Buf { s: String::new() };
        code::emit_with_code(&mut shipped, get_code(item), |b| emit(b, item));
        Some((plain.s, shipped.s))
    }
    macro_rules! go {
        ($field:ident, |$b:ident, $x:ident| $e:expr) => {
            pair(&m.$field, key, |x| x.key.as_str(), |x| &x.code, |$b, $x| $e)
        };
    }
    match list {
        "rarities" => go!(rarities, |b, x| rarity::emit_rarity(b, x)),
        "consumable_types" => go!(consumable_types, |b, x| card_type::emit_consumable_type(
            b, x
        )),
        "jokers" => go!(jokers, |b, x| joker::emit_joker(b, m, x)),
        "consumables" => go!(consumables, |b, x| consumable::emit_consumable(b, m, x)),
        "decks" => go!(decks, |b, x| deck::emit_deck(b, m, x)),
        "vouchers" => go!(vouchers, |b, x| voucher::emit_voucher(b, m, x)),
        "challenges" => go!(challenges, |b, x| challenge::emit_challenge(b, m, x)),
        "tags" => go!(tags, |b, x| tag::emit_tag(b, m, x)),
        "blinds" => go!(blinds, |b, x| blind::emit_blind(b, x)),
        "boosters" => go!(boosters, |b, x| booster::emit_booster(b, m, x)),
        "enhancements" => go!(enhancements, |b, x| enhancement::emit_enhancement(b, m, x)),
        "seals" => go!(seals, |b, x| seal::emit_seal(b, m, x)),
        "editions" => go!(editions, |b, x| edition::emit_edition(b, x)),
        "suits" => go!(suits, |b, x| suit::emit_suit(b, x)),
        _ => None,
    }
}

fn generate(m: &CreatorMod) -> Result<GeneratedMod> {
    generate_ship(m, false)
}

fn generate_ship(m: &CreatorMod, export_paint: bool) -> Result<GeneratedMod> {
    let mut buf = lua::Buf { s: String::new() };
    buf.line(0, "-- made with Balatro Mod Menu's joker creator");
    buf.line(0, "");
    if export_paint {
        let paint = texture::compositor_lua(m);
        if !paint.is_empty() {
            buf.s.push_str(&paint);
            buf.s.push('\n');
        }
    }
    if !m.custom_lua.is_empty() {
        buf.line(0, "-- your mod code");
        buf.s.push_str(m.custom_lua.trim_end());
        buf.s.push_str("\n\n");
    }
    let mut started = false;
    let mut sep = |buf: &mut lua::Buf| {
        if started {
            buf.line(0, "");
        }
        started = true;
    };
    for r in &m.rarities {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &r.code, |b| rarity::emit_rarity(b, r));
    }
    for t in &m.consumable_types {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &t.code, |b| card_type::emit_consumable_type(b, t));
    }
    for j in &m.jokers {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &j.code, |b| joker::emit_joker(b, m, j));
    }
    for c in &m.consumables {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &c.code, |b| consumable::emit_consumable(b, m, c));
    }
    for d in &m.decks {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &d.code, |b| deck::emit_deck(b, m, d));
    }
    for v in &m.vouchers {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &v.code, |b| voucher::emit_voucher(b, m, v));
    }
    for c in &m.challenges {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &c.code, |b| challenge::emit_challenge(b, m, c));
    }
    for t in &m.tags {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &t.code, |b| tag::emit_tag(b, m, t));
    }
    for b in &m.blinds {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &b.code, |buf2| blind::emit_blind(buf2, b));
    }
    for b in &m.boosters {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &b.code, |buf2| booster::emit_booster(buf2, m, b));
    }
    for e in &m.enhancements {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &e.code, |b| {
            enhancement::emit_enhancement(b, m, e)
        });
    }
    for s in &m.seals {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &s.code, |b| seal::emit_seal(b, m, s));
    }
    for e in &m.editions {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &e.code, |b| edition::emit_edition(b, e));
    }
    for s in &m.suits {
        sep(&mut buf);
        code::emit_with_code(&mut buf, &s.code, |b| suit::emit_suit(b, s));
    }
    if !m.ranks.is_empty() {
        sep(&mut buf);
        rank::emit_ranks(&mut buf, m);
    }
    for s in &m.sounds {
        sep(&mut buf);
        sound::emit_sound(&mut buf, s);
    }
    if m.textures.iter().any(|t| !t.atlas.is_empty()) {
        sep(&mut buf);
        texture::emit_atlases(&mut buf, m);
    }
    Ok(GeneratedMod {
        main_lua: buf.s,
        manifest_json: manifest_json(m)?,
        warnings: warnings_for(m),
    })
}

/// Validate `m` and return the Lua and manifest. Writes nothing.
pub fn build(m: &CreatorMod) -> Result<GeneratedMod> {
    let mut m = m.clone();
    normalise(&mut m)?;
    generate(&m)
}

// ---------------------------------------------------------------------------
// PNG (placeholder art) and hashing
// ---------------------------------------------------------------------------

fn sha256_hex(data: &[u8]) -> String {
    let dig = Sha256::digest(data);
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut s = String::with_capacity(dig.len() * 2);
    for b in dig {
        s.push(HEX[(b >> 4) as usize] as char);
        s.push(HEX[(b & 0xf) as usize] as char);
    }
    s
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if crc & 1 == 1 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn png_chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let crc = crc32(&out[4..]);
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

fn parse_rgb(hex: &str) -> Result<(u8, u8, u8)> {
    let h = normalise_hex(hex).ok_or_else(|| field_err("placeholder", "must be RRGGBB"))?;
    let n = u32::from_str_radix(&h, 16).map_err(|_| field_err("placeholder", "must be RRGGBB"))?;
    Ok((
        ((n >> 16) & 0xff) as u8,
        ((n >> 8) & 0xff) as u8,
        (n & 0xff) as u8,
    ))
}

/// Flat background with a foreground border. Glyphs are not drawn; the mod
/// still has a real PNG for every joker.
fn placeholder_png(w: u32, h: u32, ph: &Placeholder) -> Result<Vec<u8>> {
    let bg = parse_rgb(&ph.bg)?;
    let fg = parse_rgb(&ph.fg)?;
    let border: u32 = if w >= 140 { 4 } else { 2 };
    let mut raw = Vec::with_capacity((h as usize) * (1 + (w as usize) * 3));
    for y in 0..h {
        raw.push(0);
        for x in 0..w {
            let edge = x < border || y < border || x + border >= w || y + border >= h;
            let (r, g, b) = if edge { fg } else { bg };
            raw.extend_from_slice(&[r, g, b]);
        }
    }
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(&raw)?;
    let idat = enc.finish()?;

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 2;

    let mut png = Vec::with_capacity(64 + idat.len());
    png.extend_from_slice(PNG_SIG);
    png.extend(png_chunk(b"IHDR", &ihdr));
    png.extend(png_chunk(b"IDAT", &idat));
    png.extend(png_chunk(b"IEND", &[]));
    Ok(png)
}

fn encode_rgb_png(w: u32, h: u32, rgb: &[u8]) -> Result<Vec<u8>> {
    let mut raw = Vec::with_capacity((h as usize) * (1 + (w as usize) * 3));
    for row in rgb.chunks((w as usize) * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(&raw)?;
    let idat = enc.finish()?;
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&w.to_be_bytes());
    ihdr[4..8].copy_from_slice(&h.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 2;
    let mut png = Vec::with_capacity(64 + idat.len());
    png.extend_from_slice(PNG_SIG);
    png.extend(png_chunk(b"IHDR", &ihdr));
    png.extend(png_chunk(b"IDAT", &idat));
    png.extend(png_chunk(b"IEND", &[]));
    Ok(png)
}

/// Repeat a single-frame PNG across `frames` columns. 8-bit grey, RGB, palette,
/// or RGBA, not interlaced. Boss chip art is stored as one frame and shipped
/// as this strip.
fn tile_png_horizontal(bytes: &[u8], frames: u32) -> Result<Vec<u8>> {
    if frames <= 1 {
        return Ok(bytes.to_vec());
    }
    let (w, h, rgb) = decode_png_rgb(bytes)?;
    let mut wide = Vec::with_capacity((w as usize) * (frames as usize) * (h as usize) * 3);
    let row_bytes = (w as usize) * 3;
    for y in 0..h as usize {
        let row = &rgb[y * row_bytes..(y + 1) * row_bytes];
        for _ in 0..frames {
            wide.extend_from_slice(row);
        }
    }
    encode_rgb_png(w * frames, h, &wide)
}

fn decode_png_rgb(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>)> {
    if !is_png(bytes) {
        return Err(field_err("png", "must be a png"));
    }
    let mut i = 8usize;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut bit_depth = 0u8;
    let mut color_type = 0u8;
    let mut interlace = 0u8;
    let mut idat = Vec::new();
    let mut plte: Vec<u8> = Vec::new();
    while i + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap_or([0; 4])) as usize;
        if i + 12 + len > bytes.len() {
            return Err(field_err("png", "could not read the image"));
        }
        let tag = &bytes[i + 4..i + 8];
        let data = &bytes[i + 8..i + 8 + len];
        if tag == b"IHDR" && data.len() >= 13 {
            w = u32::from_be_bytes(data[0..4].try_into().unwrap_or([0; 4]));
            h = u32::from_be_bytes(data[4..8].try_into().unwrap_or([0; 4]));
            bit_depth = data[8];
            color_type = data[9];
            interlace = data[12];
        } else if tag == b"IDAT" {
            idat.extend_from_slice(data);
        } else if tag == b"PLTE" {
            plte = data.to_vec();
        }
        i += 12 + len;
    }
    if w == 0 || h == 0 || bit_depth != 8 || interlace != 0 {
        return Err(field_err("png", "could not read the image"));
    }
    let bpp: usize = match color_type {
        0 => 1,
        2 => 3,
        3 => 1,
        4 => 2,
        6 => 4,
        _ => return Err(field_err("png", "could not read the image")),
    };
    let row_bytes = (w as usize)
        .checked_mul(bpp)
        .ok_or_else(|| field_err("png", "could not read the image"))?;
    use std::io::Read;
    let mut dec = flate2::read::ZlibDecoder::new(&idat[..]);
    let mut raw = Vec::new();
    dec.read_to_end(&mut raw)
        .map_err(|_| field_err("png", "could not read the image"))?;
    let stride = row_bytes + 1;
    if raw.len() != stride * h as usize {
        return Err(field_err("png", "could not read the image"));
    }
    let mut prev = vec![0u8; row_bytes];
    let mut samples = Vec::with_capacity(row_bytes * h as usize);
    for y in 0..h as usize {
        let filter = raw[y * stride];
        let src = &raw[y * stride + 1..y * stride + 1 + row_bytes];
        let mut row = src.to_vec();
        for x in 0..row_bytes {
            let left = if x >= bpp { row[x - bpp] } else { 0 };
            let up = prev[x];
            let up_left = if x >= bpp { prev[x - bpp] } else { 0 };
            row[x] = row[x].wrapping_add(match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => paeth(left, up, up_left),
                _ => return Err(field_err("png", "could not read the image")),
            });
        }
        prev.copy_from_slice(&row);
        samples.extend_from_slice(&row);
    }
    let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
    match color_type {
        2 => rgb = samples,
        0 => {
            for g in samples {
                rgb.extend_from_slice(&[g, g, g]);
            }
        }
        4 => {
            for px in samples.chunks(2) {
                rgb.extend_from_slice(&[px[0], px[0], px[0]]);
            }
        }
        6 => {
            for px in samples.chunks(4) {
                rgb.extend_from_slice(&px[..3]);
            }
        }
        3 => {
            if plte.len() < 3 {
                return Err(field_err("png", "could not read the image"));
            }
            for idx in samples {
                let at = idx as usize * 3;
                if at + 2 >= plte.len() {
                    return Err(field_err("png", "could not read the image"));
                }
                rgb.extend_from_slice(&plte[at..at + 3]);
            }
        }
        _ => return Err(field_err("png", "could not read the image")),
    }
    Ok((w, h, rgb))
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let a = i16::from(a);
    let b = i16::from(b);
    let c = i16::from(c);
    let p = a + b - c;
    let pa = (p - a).abs();
    let pb = (p - b).abs();
    let pc = (p - c).abs();
    if pa <= pb && pa <= pc {
        a as u8
    } else if pb <= pc {
        b as u8
    } else {
        c as u8
    }
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.len() >= 24 && bytes.starts_with(PNG_SIG) && &bytes[12..16] == b"IHDR"
}

fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if !is_png(bytes) || bytes.len() < 24 {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

fn expect_png_size(label: &str, bytes: &[u8], w: u32, h: u32) -> Result<()> {
    match png_size(bytes) {
        Some((aw, ah)) if aw == w && ah == h => Ok(()),
        _ => Err(field_err(label, &format!("must be {w}x{h}"))),
    }
}

/// 1x pixel size for an art-bearing item. 2x is double each side.
/// Boss blinds store one 34×34 frame; install repeats it into the strip.
fn art_pixels(m: &CreatorMod, key: &str) -> Option<(u32, u32)> {
    let card = m.jokers.iter().any(|j| j.key == key)
        || m.consumables.iter().any(|c| c.key == key)
        || m.decks.iter().any(|d| d.key == key)
        || m.vouchers.iter().any(|v| v.key == key)
        || m.boosters.iter().any(|b| b.key == key)
        || m.enhancements.iter().any(|e| e.key == key)
        || m.seals.iter().any(|s| s.key == key);
    if card {
        Some((71, 95))
    } else if m.tags.iter().any(|t| t.key == key) || m.blinds.iter().any(|b| b.key == key) {
        Some((34, 34))
    } else if m.suits.iter().any(|s| s.key == key) {
        Some((18, 18))
    } else if let Some(t) = m.textures.iter().find(|t| t.key == key) {
        texture::cell_size(&t.atlas)
    } else {
        None
    }
}

fn mark_has_art(m: &mut CreatorMod, key: &str) -> bool {
    if let Some(i) = m.jokers.iter().position(|j| j.key == key) {
        m.jokers[i].has_art = true;
        return true;
    }
    if let Some(i) = m.consumables.iter().position(|c| c.key == key) {
        m.consumables[i].has_art = true;
        return true;
    }
    if let Some(i) = m.decks.iter().position(|d| d.key == key) {
        m.decks[i].has_art = true;
        return true;
    }
    if let Some(i) = m.vouchers.iter().position(|v| v.key == key) {
        m.vouchers[i].has_art = true;
        return true;
    }
    if let Some(i) = m.tags.iter().position(|t| t.key == key) {
        m.tags[i].has_art = true;
        return true;
    }
    if let Some(i) = m.blinds.iter().position(|b| b.key == key) {
        m.blinds[i].has_art = true;
        return true;
    }
    if let Some(i) = m.boosters.iter().position(|b| b.key == key) {
        m.boosters[i].has_art = true;
        return true;
    }
    if let Some(i) = m.enhancements.iter().position(|e| e.key == key) {
        m.enhancements[i].has_art = true;
        return true;
    }
    if let Some(i) = m.seals.iter().position(|s| s.key == key) {
        m.seals[i].has_art = true;
        return true;
    }
    if let Some(i) = m.suits.iter().position(|s| s.key == key) {
        m.suits[i].has_icon = true;
        return true;
    }
    if let Some(i) = m.textures.iter().position(|t| t.key == key) {
        m.textures[i].has_art = true;
        return true;
    }
    false
}

fn item_known(m: &CreatorMod, key: &str) -> bool {
    art_pixels(m, key).is_some() || m.textures.iter().any(|t| t.key == key)
}

fn decode_png_b64(label: &str, data: &str) -> Result<Vec<u8>> {
    let clean: String = data.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() {
        return Err(field_err(label, "must be base64 png data"));
    }
    let bytes = BASE64
        .decode(clean)
        .map_err(|_| field_err(label, "must be base64 png data"))?;
    if bytes.len() > MAX_PNG_BYTES {
        return Err(field_err(label, "file is too large"));
    }
    if !is_png(&bytes) {
        return Err(field_err(label, "must be a png"));
    }
    Ok(bytes)
}

// ---------------------------------------------------------------------------
// Storage, install, export
// ---------------------------------------------------------------------------

pub struct Store {
    root: PathBuf,
}

impl Store {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// `<config_dir>/balatro-mod-menu/creator`.
    pub fn from_config() -> Self {
        Self::new(crate::config::app_config_dir().join("creator"))
    }

    fn mod_dir(&self, id: &str) -> PathBuf {
        self.root.join(id)
    }

    fn project_path(&self, id: &str) -> PathBuf {
        self.mod_dir(id).join("project.json")
    }

    fn art_dir(&self, id: &str) -> PathBuf {
        self.mod_dir(id).join("art")
    }

    pub fn list(&self) -> Result<Vec<CreatorMod>> {
        let rd = match std::fs::read_dir(&self.root) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        for e in rd.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            let folder = e.file_name().to_string_lossy().into_owned();
            let bytes = match std::fs::read(path.join("project.json")) {
                Ok(b) => b,
                Err(_) => continue,
            };
            let Ok(m) = serde_json::from_slice::<CreatorMod>(&bytes) else {
                continue;
            };
            if m.id == folder {
                out.push(m);
            }
        }
        out.sort_by(|a, b| {
            b.updated_at
                .cmp(&a.updated_at)
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(out)
    }

    fn read_optional(&self, id: &str) -> Result<Option<CreatorMod>> {
        match std::fs::read(self.project_path(id)) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn load(&self, id: &str) -> Result<CreatorMod> {
        if !is_id(id) {
            return Err(field_err("id", "must match [a-z0-9_]{1,32}"));
        }
        self.read_optional(id)?
            .ok_or_else(|| Error::msg("no creator mod with that id"))
    }

    pub fn save(&self, mut m: CreatorMod) -> Result<CreatorMod> {
        normalise(&mut m)?;
        let old = self.read_optional(&m.id)?;
        if let Some(prev) = &old {
            m.created_at = prev.created_at;
        } else if m.created_at <= 0 {
            m.created_at = now_unix();
        }
        m.updated_at = now_unix();
        let dir = self.mod_dir(&m.id);
        std::fs::create_dir_all(dir.join("art"))?;
        sync_art(&dir.join("art"), old.as_ref(), &mut m)?;
        sound::sync_sounds(&dir, old.as_ref(), &mut m)?;
        self.write_project(&m)?;
        Ok(m)
    }

    fn write_project(&self, m: &CreatorMod) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(m)?;
        crate::write_atomic(&self.project_path(&m.id), &bytes)
    }

    /// Remove the project. When `mods_dir` is set, also uninstall the mod.
    pub fn delete(&self, id: &str, mods_dir: Option<&Path>) -> Result<()> {
        if let Some(dir) = mods_dir {
            self.uninstall(id, dir)?;
        }
        self.remove(id)
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        if !is_id(id) {
            return Err(field_err("id", "must match [a-z0-9_]{1,32}"));
        }
        let dir = self.mod_dir(id);
        if !dir.is_dir() {
            return Err(Error::msg("no creator mod with that id"));
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    pub fn set_art(&self, id: &str, joker_key: &str, png1x: &str, png2x: &str) -> Result<()> {
        if !is_id(id) {
            return Err(field_err("id", "must match [a-z0-9_]{1,32}"));
        }
        if !is_id(joker_key) {
            return Err(field_err("joker_key", "must match [a-z0-9_]{1,32}"));
        }
        let mut m = self.load(id)?;
        if let Some(t) = m.textures.iter().find(|t| t.key == joker_key)
            && texture::cell_size(&t.atlas).is_none()
        {
            return Err(field_err("atlas", "unknown vanilla atlas"));
        }
        let Some((w, h)) = art_pixels(&m, joker_key) else {
            return Err(Error::msg(format!("no item with key {joker_key}")));
        };
        let b1 = decode_png_b64("png1x", png1x)?;
        let b2 = decode_png_b64("png2x", png2x)?;
        expect_png_size("png1x", &b1, w, h)?;
        expect_png_size("png2x", &b2, w * 2, h * 2)?;
        if !mark_has_art(&mut m, joker_key) {
            return Err(Error::msg(format!("no item with key {joker_key}")));
        }
        m.updated_at = now_unix();
        let art = self.art_dir(id);
        std::fs::create_dir_all(&art)?;
        crate::write_atomic(&art.join(format!("{joker_key}.png")), &b1)?;
        crate::write_atomic(&art.join(format!("{joker_key}@2x.png")), &b2)?;
        self.write_project(&m)?;
        Ok(())
    }

    pub fn set_sound(&self, id: &str, key: &str, data: &str, ext: &str) -> Result<()> {
        if !is_id(id) {
            return Err(field_err("id", "must match [a-z0-9_]{1,32}"));
        }
        if !is_id(key) {
            return Err(field_err("key", "must match [a-z0-9_]{1,32}"));
        }
        let mut m = self.load(id)?;
        let Some(i) = m.sounds.iter().position(|s| s.key == key) else {
            return Err(field_err("key", "no sound with that key"));
        };
        let bytes = sound::decode_sound(data, ext)?;
        let ext = ext.trim().to_ascii_lowercase();
        let dir = sound::sound_dir(&self.mod_dir(id));
        std::fs::create_dir_all(&dir)?;
        let other = if ext == "ogg" { "wav" } else { "ogg" };
        let stale = dir.join(format!("{key}.{other}"));
        if stale.is_file() {
            std::fs::remove_file(&stale)?;
        }
        crate::write_atomic(&dir.join(format!("{key}.{ext}")), &bytes)?;
        m.sounds[i].has_file = true;
        m.sounds[i].ext = Some(ext);
        m.updated_at = now_unix();
        self.write_project(&m)?;
        Ok(())
    }

    pub fn get_sound(&self, id: &str, key: &str) -> Result<Option<String>> {
        let m = self.load(id)?;
        if !m.sounds.iter().any(|s| s.key == key) {
            return Err(field_err("key", "no sound with that key"));
        }
        let dir = sound::sound_dir(&self.mod_dir(id));
        let Some(ext) = sound::find_ext(&dir, key) else {
            return Ok(None);
        };
        let bytes = std::fs::read(dir.join(format!("{key}.{ext}")))?;
        let mime = if ext == "wav" {
            "audio/wav"
        } else {
            "audio/ogg"
        };
        Ok(Some(format!("data:{mime};base64,{}", BASE64.encode(bytes))))
    }

    pub fn install(&self, id: &str, mods_dir: &Path) -> Result<InstallResult> {
        let game = crate::game::detect(None, None).game_dir;
        self.install_at(id, mods_dir, game.as_deref())
    }

    pub fn install_at(
        &self,
        id: &str,
        mods_dir: &Path,
        game_dir: Option<&Path>,
    ) -> Result<InstallResult> {
        let m = self.load_normalised(id)?;
        let project = std::fs::read(self.project_path(id))?;
        let files = render_files(
            &m,
            &project,
            &self.art_dir(id),
            Ship::Install {
                game_dir: game_dir.map(Path::to_path_buf),
            },
        )?;
        std::fs::create_dir_all(mods_dir)?;
        let target = install_target(mods_dir, &m)?;
        place_mod(mods_dir, &target, &m.id, &files)?;
        let folder = target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&m.id)
            .to_string();
        Ok(InstallResult { folder })
    }

    /// Install `id`, then write the one-shot test-run helper mod with `plan`.
    /// The caller starts the game afterwards.
    pub fn prepare_test_run(
        &self,
        id: &str,
        plan: &TestPlan,
        mods_dir: &Path,
        game_dir: Option<&Path>,
    ) -> Result<InstallResult> {
        let m = self.load_normalised(id)?;
        let lua = testrun::plan_lua(&m, plan, now_unix())?;
        let result = self.install_at(id, mods_dir, game_dir)?;
        testrun::write_test_mod(mods_dir, &lua)?;
        Ok(result)
    }

    pub fn get_art(&self, id: &str, joker_key: &str) -> Result<Option<String>> {
        let m = self.load(id)?;
        if !item_known(&m, joker_key) {
            return Err(Error::msg(format!("no item with key {joker_key}")));
        }
        let path = self.art_dir(id).join(format!("{joker_key}@2x.png"));
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(format!(
                "data:image/png;base64,{}",
                BASE64.encode(bytes)
            ))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    pub fn uninstall(&self, id: &str, mods_dir: &Path) -> Result<()> {
        if !is_id(id) {
            return Err(field_err("id", "must match [a-z0-9_]{1,32}"));
        }
        if let Some(path) = find_owned(mods_dir, id) {
            match read_marker(&path) {
                Some(mk) if mk.id == id => std::fs::remove_dir_all(path)?,
                _ => {
                    return Err(Error::msg(
                        "refusing to remove a mod folder that wasn't made by this creator mod",
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn status(&self, id: &str, mods_dir: Option<&Path>) -> Result<CreatorStatus> {
        if !is_id(id) {
            return Err(field_err("id", "must match [a-z0-9_]{1,32}"));
        }
        let project = self.project_path(id);
        if !project.is_file() {
            return Err(Error::msg("no creator mod with that id"));
        }
        let current = project_hash(&std::fs::read(&project)?);
        let Some(dir) = mods_dir else {
            return Ok(CreatorStatus {
                installed: false,
                folder: None,
                outdated: false,
            });
        };
        if let Some(path) = find_owned(dir, id) {
            let folder = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let outdated = read_marker(&path)
                .map(|mk| mk.hash != current)
                .unwrap_or(true);
            Ok(CreatorStatus {
                installed: true,
                folder: Some(folder),
                outdated,
            })
        } else {
            Ok(CreatorStatus {
                installed: false,
                folder: None,
                outdated: false,
            })
        }
    }

    pub fn export(&self, id: &str) -> Result<PathBuf> {
        self.export_to(id, &crate::snapshot::default_export_dir()?)
    }

    pub fn export_to(&self, id: &str, dest_dir: &Path) -> Result<PathBuf> {
        let m = self.load_normalised(id)?;
        let project = std::fs::read(self.project_path(id))?;
        let files = render_files(&m, &project, &self.art_dir(id), Ship::Export)?;
        let folder = sanitise_folder(&m.name, &m.id);
        std::fs::create_dir_all(dest_dir)?;
        let path = unique_file(dest_dir, &folder, "zip");
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (rel, bytes) in &files {
                let name = format!("{folder}/{rel}");
                z.start_file(name, opts)?;
                z.write_all(bytes)?;
            }
            z.finish()?;
        }
        std::fs::write(&path, buf.into_inner())?;
        Ok(path)
    }

    /// The mod's files as Install writes them (paths relative to the mod
    /// folder), minus the creator's own marker, for sharing (see `share`).
    #[allow(clippy::type_complexity)]
    pub fn shareable_files(&self, id: &str) -> Result<(CreatorMod, Vec<(String, Vec<u8>)>)> {
        let m = self.load_normalised(id)?;
        let project = std::fs::read(self.project_path(id))?;
        // Shared copies go to other people, so ship like Export: texture
        // packs as patches, never the game's own atlases.
        let mut files = render_files(&m, &project, &self.art_dir(id), Ship::Export)?;
        files.retain(|(p, _)| p != MARKER_FILE);
        Ok((m, files))
    }

    fn load_normalised(&self, id: &str) -> Result<CreatorMod> {
        let mut m = self.load(id)?;
        normalise(&mut m)?;
        Ok(m)
    }
}

fn art_paths(dir: &Path, key: &str) -> (PathBuf, PathBuf) {
    (
        dir.join(format!("{key}.png")),
        dir.join(format!("{key}@2x.png")),
    )
}

fn art_exists(dir: &Path, key: &str) -> bool {
    let (a, b) = art_paths(dir, key);
    a.is_file() && b.is_file()
}

fn remove_art(dir: &Path, key: &str) -> Result<()> {
    for p in [art_paths(dir, key).0, art_paths(dir, key).1] {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn move_art(dir: &Path, from: &str, to: &str) -> Result<()> {
    if from == to {
        return Ok(());
    }
    let (src1, src2) = art_paths(dir, from);
    let (dst1, dst2) = art_paths(dir, to);
    for (src, dst) in [(src1, dst1), (src2, dst2)] {
        if !src.exists() {
            continue;
        }
        if dst.exists() {
            std::fs::remove_file(&dst)?;
        }
        std::fs::rename(&src, &dst)?;
    }
    Ok(())
}

/// Keys that still exist keep their files. Keys that disappeared are paired in
/// order with keys that appeared (a rename). Leftover old keys lose their art.
/// Jokers, consumables, decks, vouchers, and tags are paired separately so a
/// rename in one kind doesn't take another's art.
fn sync_art(art: &Path, old: Option<&CreatorMod>, new: &mut CreatorMod) -> Result<()> {
    let old_jokers: Vec<&str> = old
        .map(|m| m.jokers.iter().map(|j| j.key.as_str()).collect())
        .unwrap_or_default();
    let new_jokers: Vec<&str> = new.jokers.iter().map(|j| j.key.as_str()).collect();
    sync_key_group(art, &old_jokers, &new_jokers)?;
    let old_cards: Vec<&str> = old
        .map(|m| m.consumables.iter().map(|c| c.key.as_str()).collect())
        .unwrap_or_default();
    let new_cards: Vec<&str> = new.consumables.iter().map(|c| c.key.as_str()).collect();
    sync_key_group(art, &old_cards, &new_cards)?;
    let old_decks: Vec<&str> = old
        .map(|m| m.decks.iter().map(|d| d.key.as_str()).collect())
        .unwrap_or_default();
    let new_decks: Vec<&str> = new.decks.iter().map(|d| d.key.as_str()).collect();
    sync_key_group(art, &old_decks, &new_decks)?;
    let old_vouchers: Vec<&str> = old
        .map(|m| m.vouchers.iter().map(|v| v.key.as_str()).collect())
        .unwrap_or_default();
    let new_vouchers: Vec<&str> = new.vouchers.iter().map(|v| v.key.as_str()).collect();
    sync_key_group(art, &old_vouchers, &new_vouchers)?;
    let old_tags: Vec<&str> = old
        .map(|m| m.tags.iter().map(|t| t.key.as_str()).collect())
        .unwrap_or_default();
    let new_tags: Vec<&str> = new.tags.iter().map(|t| t.key.as_str()).collect();
    sync_key_group(art, &old_tags, &new_tags)?;
    let old_blinds: Vec<&str> = old
        .map(|m| m.blinds.iter().map(|b| b.key.as_str()).collect())
        .unwrap_or_default();
    let new_blinds: Vec<&str> = new.blinds.iter().map(|b| b.key.as_str()).collect();
    sync_key_group(art, &old_blinds, &new_blinds)?;
    let old_boosters: Vec<&str> = old
        .map(|m| m.boosters.iter().map(|b| b.key.as_str()).collect())
        .unwrap_or_default();
    let new_boosters: Vec<&str> = new.boosters.iter().map(|b| b.key.as_str()).collect();
    sync_key_group(art, &old_boosters, &new_boosters)?;
    let old_enh: Vec<&str> = old
        .map(|m| m.enhancements.iter().map(|e| e.key.as_str()).collect())
        .unwrap_or_default();
    let new_enh: Vec<&str> = new.enhancements.iter().map(|e| e.key.as_str()).collect();
    sync_key_group(art, &old_enh, &new_enh)?;
    let old_seals: Vec<&str> = old
        .map(|m| m.seals.iter().map(|s| s.key.as_str()).collect())
        .unwrap_or_default();
    let new_seals: Vec<&str> = new.seals.iter().map(|s| s.key.as_str()).collect();
    sync_key_group(art, &old_seals, &new_seals)?;
    let old_suits: Vec<&str> = old
        .map(|m| m.suits.iter().map(|s| s.key.as_str()).collect())
        .unwrap_or_default();
    let new_suits: Vec<&str> = new.suits.iter().map(|s| s.key.as_str()).collect();
    sync_key_group(art, &old_suits, &new_suits)?;
    let old_tex: Vec<&str> = old
        .map(|m| m.textures.iter().map(|t| t.key.as_str()).collect())
        .unwrap_or_default();
    let new_tex: Vec<&str> = new.textures.iter().map(|t| t.key.as_str()).collect();
    sync_key_group(art, &old_tex, &new_tex)?;
    for j in &mut new.jokers {
        j.has_art = art_exists(art, &j.key);
    }
    for c in &mut new.consumables {
        c.has_art = art_exists(art, &c.key);
    }
    for d in &mut new.decks {
        d.has_art = art_exists(art, &d.key);
    }
    for v in &mut new.vouchers {
        v.has_art = art_exists(art, &v.key);
    }
    for t in &mut new.tags {
        t.has_art = art_exists(art, &t.key);
    }
    for b in &mut new.blinds {
        b.has_art = art_exists(art, &b.key);
    }
    for b in &mut new.boosters {
        b.has_art = art_exists(art, &b.key);
    }
    for e in &mut new.enhancements {
        e.has_art = art_exists(art, &e.key);
    }
    for s in &mut new.seals {
        s.has_art = art_exists(art, &s.key);
    }
    for s in &mut new.suits {
        s.has_icon = art_exists(art, &s.key);
    }
    for t in &mut new.textures {
        t.has_art = art_exists(art, &t.key);
    }
    Ok(())
}

fn sync_key_group(art: &Path, old_keys: &[&str], new_keys: &[&str]) -> Result<()> {
    let old_set: HashSet<&str> = old_keys.iter().copied().collect();
    let new_set: HashSet<&str> = new_keys.iter().copied().collect();
    let removed: Vec<&str> = old_keys
        .iter()
        .copied()
        .filter(|k| !new_set.contains(k))
        .collect();
    let added: Vec<&str> = new_keys
        .iter()
        .copied()
        .filter(|k| !old_set.contains(k))
        .collect();
    let pairs = removed.len().min(added.len());
    for i in 0..pairs {
        move_art(art, removed[i], added[i])?;
    }
    for key in removed.iter().skip(pairs) {
        remove_art(art, key)?;
    }
    Ok(())
}

enum Ship {
    Install { game_dir: Option<PathBuf> },
    Export,
}

fn render_files(
    m: &CreatorMod,
    project: &[u8],
    art: &Path,
    ship: Ship,
) -> Result<Vec<(String, Vec<u8>)>> {
    let project_dir = art.parent().unwrap_or(art);
    let mut with_exts = m.clone();
    sound::apply_disk_exts(project_dir, &mut with_exts);
    let export = matches!(ship, Ship::Export);
    code::check_mod_code(m)?;
    let generated = generate_ship(&with_exts, export)?;
    code::check_main_lua(&generated.main_lua)?;
    let marker = serde_json::to_vec_pretty(&CreatorMarker {
        id: m.id.clone(),
        hash: project_hash(project),
    })?;
    let mut files = vec![
        (
            format!("{}.json", m.id),
            generated.manifest_json.into_bytes(),
        ),
        ("main.lua".into(), generated.main_lua.into_bytes()),
        (MARKER_FILE.into(), marker),
    ];
    for j in &m.jokers {
        let (p1, p2) = art_paths(art, &j.key);
        let b1 = if p1.is_file() {
            std::fs::read(&p1)?
        } else {
            placeholder_png(71, 95, &j.placeholder)?
        };
        let b2 = if p2.is_file() {
            std::fs::read(&p2)?
        } else {
            placeholder_png(142, 190, &j.placeholder)?
        };
        files.push((format!("assets/1x/j_{}.png", j.key), b1));
        files.push((format!("assets/2x/j_{}.png", j.key), b2));
    }
    for c in &m.consumables {
        let (p1, p2) = art_paths(art, &c.key);
        let b1 = if p1.is_file() {
            std::fs::read(&p1)?
        } else {
            placeholder_png(71, 95, &c.placeholder)?
        };
        let b2 = if p2.is_file() {
            std::fs::read(&p2)?
        } else {
            placeholder_png(142, 190, &c.placeholder)?
        };
        files.push((format!("assets/1x/c_{}.png", c.key), b1));
        files.push((format!("assets/2x/c_{}.png", c.key), b2));
    }
    for d in &m.decks {
        push_art(
            &mut files,
            art,
            shipped(&d.key, "b", 71, 95, 1, &d.placeholder),
        )?;
    }
    for v in &m.vouchers {
        push_art(
            &mut files,
            art,
            shipped(&v.key, "v", 71, 95, 1, &v.placeholder),
        )?;
    }
    for t in &m.tags {
        push_art(
            &mut files,
            art,
            shipped(&t.key, "tag", 34, 34, 1, &t.placeholder),
        )?;
    }
    for b in &m.blinds {
        push_art(
            &mut files,
            art,
            shipped(&b.key, "bl", 34, 34, BLIND_FRAMES, &b.placeholder),
        )?;
    }
    for b in &m.boosters {
        push_art(
            &mut files,
            art,
            shipped(&b.key, "p", 71, 95, 1, &b.placeholder),
        )?;
    }
    for e in &m.enhancements {
        push_art(
            &mut files,
            art,
            shipped(&e.key, "m", 71, 95, 1, &e.placeholder),
        )?;
    }
    for s in &m.seals {
        push_art(
            &mut files,
            art,
            shipped(&s.key, "seal", 71, 95, 1, &s.placeholder),
        )?;
    }
    files.extend(suit::suit_files(&with_exts, art)?);
    files.extend(rank::rank_files(&with_exts)?);
    if !with_exts.sounds.is_empty() {
        files.extend(sound::sound_files(project_dir, &with_exts)?);
    }
    match ship {
        Ship::Install { game_dir } => {
            files.extend(texture::install_atlases(
                &with_exts,
                art,
                game_dir.as_deref(),
            )?);
        }
        Ship::Export => {
            files.extend(texture::export_patches(&with_exts, art)?);
        }
    }
    Ok(files)
}

struct ShippedArt<'a> {
    key: &'a str,
    file_prefix: &'a str,
    w: u32,
    h: u32,
    frames: u32,
    placeholder: &'a Placeholder,
}

fn shipped<'a>(
    key: &'a str,
    file_prefix: &'a str,
    w: u32,
    h: u32,
    frames: u32,
    placeholder: &'a Placeholder,
) -> ShippedArt<'a> {
    ShippedArt {
        key,
        file_prefix,
        w,
        h,
        frames,
        placeholder,
    }
}

fn push_art(files: &mut Vec<(String, Vec<u8>)>, art: &Path, item: ShippedArt<'_>) -> Result<()> {
    let ShippedArt {
        key,
        file_prefix,
        w,
        h,
        frames,
        placeholder: ph,
    } = item;
    let (p1, p2) = art_paths(art, key);
    let mut b1 = if p1.is_file() {
        std::fs::read(&p1)?
    } else {
        placeholder_png(w, h, ph)?
    };
    let mut b2 = if p2.is_file() {
        std::fs::read(&p2)?
    } else {
        placeholder_png(w * 2, h * 2, ph)?
    };
    if frames > 1 {
        b1 = tile_png_horizontal(&b1, frames)?;
        b2 = tile_png_horizontal(&b2, frames)?;
    }
    files.push((format!("assets/1x/{file_prefix}_{key}.png"), b1));
    files.push((format!("assets/2x/{file_prefix}_{key}.png"), b2));
    Ok(())
}

/// Bump when the generated Lua changes, so mods installed by an older app
/// show as "outdated" and a reinstall picks up the fixes.
const GENERATOR_VERSION: u32 = 2;

/// What an installed mod's marker records. Old markers (plain project hash)
/// never match, which is what we want: they predate this generator.
fn project_hash(project: &[u8]) -> String {
    let mut data = format!("bmm-creator-gen-{GENERATOR_VERSION}\n").into_bytes();
    data.extend_from_slice(project);
    sha256_hex(&data)
}

/// The Create-tab project an installed mod folder was made from, if any.
pub fn creation_id(dir: &Path) -> Option<String> {
    read_marker(dir).map(|m| m.id)
}

fn read_marker(dir: &Path) -> Option<CreatorMarker> {
    let bytes = std::fs::read(dir.join(MARKER_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn find_owned(mods_dir: &Path, id: &str) -> Option<PathBuf> {
    let rd = std::fs::read_dir(mods_dir).ok()?;
    for e in rd.flatten() {
        let path = e.path();
        if !path.is_dir() {
            continue;
        }
        if read_marker(&path).is_some_and(|m| m.id == id) {
            return Some(path);
        }
    }
    None
}

fn sanitise_folder(name: &str, id: &str) -> String {
    let mut clean = String::new();
    let mut alnum = false;
    for c in name.chars() {
        if c.is_alphanumeric() {
            alnum = true;
            clean.push(c);
        } else if matches!(c, '-' | '_' | ' ' | '.') {
            clean.push(c);
        } else {
            clean.push('_');
        }
    }
    let trimmed = clean.trim_matches([' ', '.']).to_string();
    let mut base = if !alnum || trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        id.to_string()
    } else {
        truncate_chars(&trimmed, 60)
    };
    if base.is_empty() {
        base = id.to_string();
    }
    if bad_folder(&base) {
        base = format!("{base}_{id}");
    }
    if bad_folder(&base) {
        base = format!("{id}_mod");
    }
    base
}

fn truncate_chars(s: &str, max: usize) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i == max {
            break;
        }
        out.push(c);
    }
    let t = out.trim_end_matches([' ', '.']).to_string();
    if t.is_empty() {
        s.chars().take(1).collect()
    } else {
        t
    }
}

fn bad_folder(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.is_empty()
        || name.starts_with('.')
        || name == "."
        || name == ".."
        || lower == "lovely"
        || lower == ".mm-tmp"
        || crate::is_windows_reserved_name(name)
}

fn install_target(mods_dir: &Path, m: &CreatorMod) -> Result<PathBuf> {
    if let Some(existing) = find_owned(mods_dir, &m.id) {
        return Ok(existing);
    }
    let base = sanitise_folder(&m.name, &m.id);
    let candidate = mods_dir.join(&base);
    if !candidate.exists() {
        return Ok(candidate);
    }
    let alt_name = format!("{base}_{}", m.id);
    let alt = mods_dir.join(&alt_name);
    if !alt.exists() || read_marker(&alt).is_some_and(|mk| mk.id == m.id) {
        return Ok(alt);
    }
    for n in 2..1000 {
        let name = format!("{base}_{}_{n}", m.id);
        let p = mods_dir.join(&name);
        if !p.exists() || read_marker(&p).is_some_and(|mk| mk.id == m.id) {
            return Ok(p);
        }
    }
    Err(Error::msg("couldn't find a free folder name in Mods"))
}

fn write_rel(root: &Path, rel: &str, data: &[u8]) -> Result<()> {
    let path = rel.split('/').fold(root.to_path_buf(), |p, s| p.join(s));
    crate::write_atomic(&path, data)
}

fn place_mod(mods_dir: &Path, target: &Path, id: &str, files: &[(String, Vec<u8>)]) -> Result<()> {
    let tmp_root = mods_dir.join(".mm-tmp");
    std::fs::create_dir_all(&tmp_root)?;
    let staging = tmp_root.join(format!(
        "creator-{id}-{}-{}",
        std::process::id(),
        now_unix()
    ));
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    std::fs::create_dir_all(&staging)?;
    let wrote = (|| -> Result<()> {
        for (rel, bytes) in files {
            write_rel(&staging, rel, bytes)?;
        }
        Ok(())
    })();
    if let Err(e) = wrote {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    if target.exists() {
        match read_marker(target) {
            Some(mk) if mk.id == id => {
                if let Err(e) = std::fs::remove_dir_all(target) {
                    let _ = std::fs::remove_dir_all(&staging);
                    return Err(e.into());
                }
            }
            _ => {
                let _ = std::fs::remove_dir_all(&staging);
                return Err(Error::msg(
                    "refusing to replace a mod folder that wasn't made by this creator mod",
                ));
            }
        }
    }
    if let Err(e) = std::fs::rename(&staging, target) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e.into());
    }
    let _ = std::fs::remove_dir(&tmp_root);
    Ok(())
}

fn unique_file(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for n in 2..10_000 {
        let p = dir.join(format!("{stem}-{n}.{ext}"));
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}-{}.{ext}", now_unix()))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(super) mod tests {
    use super::lua::format_number;
    use super::*;

    #[test]
    fn empty_author_falls_back_instead_of_failing() {
        let mut m = sample("noauthor");
        m.author = "  ".into();
        normalise(&mut m).expect("a new mod with no author still saves");
        assert_eq!(m.author, "Anonymous");
    }

    pub(super) fn sample(id: &str) -> CreatorMod {
        CreatorMod {
            id: id.into(),
            name: "My Jokers".into(),
            author: "ayedat".into(),
            description: "Custom jokers".into(),
            version: "1.0.0".into(),
            prefix: "myjokers".into(),
            badge_colour: "e5484d".into(),
            jokers: vec![joker("lucky_fan", vec![])],
            rarities: vec![],
            consumable_types: vec![],
            consumables: vec![],
            decks: vec![],
            vouchers: vec![],
            challenges: vec![],
            tags: vec![],
            blinds: vec![],
            boosters: vec![],
            enhancements: vec![],
            seals: vec![],
            editions: vec![],
            suits: vec![],
            ranks: vec![],
            sounds: vec![],
            textures: vec![],
            custom_lua: String::new(),
            created_at: 10,
            updated_at: 10,
        }
    }

    fn joker(key: &str, rules: Vec<Rule>) -> CustomJoker {
        CustomJoker {
            code: Default::default(),
            key: key.into(),
            name: "Lucky Fan".into(),
            rarity: JokerRarity::Vanilla(1),
            cost: 5,
            blueprint_compat: true,
            eternal_compat: true,
            perishable_compat: true,
            description: vec!["hi".into()],
            description_auto: false,
            placeholder: Placeholder {
                bg: "1A1A1A".into(),
                fg: "E5484D".into(),
                glyph: "*".into(),
            },
            has_art: false,
            stored: Stored::default(),
            rules,
        }
    }

    fn rule(trigger: Trigger, conditions: Vec<Condition>, effects: Vec<Effect>) -> Rule {
        Rule {
            trigger,
            conditions,
            effects,
        }
    }

    #[test]
    fn escaper_quotes_slashes_newlines_controls_and_keeps_brackets() {
        let q = lua_quote("a\"b\\c\nd\re\0f\u{1}]]");
        assert!(q.starts_with('"') && q.ends_with('"'));
        assert!(q.contains("\\\""));
        assert!(q.contains("\\\\"));
        assert!(q.contains("\\n"));
        assert!(q.contains("\\r"));
        assert!(q.contains("\\000"));
        assert!(q.contains("\\001"));
        assert!(q.contains("]]"));
        assert!(!q.contains('\n'));
        assert!(!q.contains('\0'));
        assert_eq!(format_number(4.0), "4");
        assert_eq!(format_number(2.5), "2.5");
        assert_eq!(format_number(f64::NAN), "0");
        assert_eq!(format_number(f64::INFINITY), "0");
        assert!(!format_number(-3.0).contains("nan"));
    }

    #[test]
    fn helpers_make_ids_keys_and_prefixes() {
        assert_eq!(id_from_name("My Jokers"), "my_jokers");
        assert_eq!(key_from_name("Lucky Fan"), "lucky_fan");
        assert_eq!(prefix_from_name("My Jokers"), "myjokers");
        assert_eq!(id_from_name("Hello!!!"), "hello");
        assert_eq!(id_from_name("***"), "mod");
        assert_eq!(prefix_from_name("A"), "ax");
        assert_eq!(prefix_from_name("123"), "mx");
        assert_eq!(id_from_name(&"ab".repeat(40)).len(), 32);
        assert_eq!(prefix_from_name(&"ab".repeat(40)).len(), 10);
        assert!(is_id(&id_from_name("Hello, World! 123")));
        assert!(is_prefix(&prefix_from_name("x")));
    }

    #[test]
    fn names_round_trip_as_display_strings() {
        let hands = [
            "High Card",
            "Pair",
            "Two Pair",
            "Three of a Kind",
            "Straight",
            "Flush",
            "Full House",
            "Four of a Kind",
            "Straight Flush",
            "Five of a Kind",
            "Flush House",
            "Flush Five",
        ];
        for h in hands {
            let c: Condition = serde_json::from_value(serde_json::json!({
                "kind": "hand_type", "hand": h, "mode": "is"
            }))
            .unwrap();
            let back = serde_json::to_value(&c).unwrap();
            assert_eq!(back["hand"], h);
            assert_eq!(back["mode"], "is");
        }
        for s in ["Spades", "Hearts", "Clubs", "Diamonds"] {
            let c: Condition = serde_json::from_value(serde_json::json!({
                "kind": "card_suit", "suit": s
            }))
            .unwrap();
            assert_eq!(serde_json::to_value(&c).unwrap()["suit"], s);
        }
        let t: Trigger = serde_json::from_str("\"end_of_round\"").unwrap();
        assert_eq!(t, Trigger::EndOfRound);
        assert_eq!(
            serde_json::to_value(Trigger::CardHeld).unwrap(),
            "card_held"
        );
    }

    fn spec_mod() -> CreatorMod {
        let raw = r#"{
          "id": "my_jokers",
          "name": "My Jokers",
          "author": "ayedat",
          "description": "desc",
          "version": "1.0.0",
          "prefix": "myjokers",
          "badge_colour": "E5484D",
          "created_at": 1,
          "updated_at": 1,
          "jokers": [{
            "key": "lucky_fan",
            "name": "Lucky Fan",
            "rarity": 1,
            "cost": 5,
            "blueprint_compat": true,
            "eternal_compat": true,
            "perishable_compat": true,
            "description": ["{C:mult}+4{} Mult"],
            "description_auto": false,
            "placeholder": {"bg": "111111", "fg": "E5484D", "glyph": "A"},
            "has_art": false,
            "rules": [
              {"trigger": "hand_scored", "conditions": [
                {"kind": "hand_type", "hand": "Flush", "mode": "contains"},
                {"kind": "chance", "one_in": 4},
                {"kind": "hand_size", "op": "lte", "n": 3},
                {"kind": "no_discards_left"}
              ], "effects": [
                {"kind": "mult", "amount": 4},
                {"kind": "chips", "amount": 10},
                {"kind": "xmult", "amount": 2},
                {"kind": "dollars", "amount": 1}
              ]},
              {"trigger": "card_scored", "conditions": [
                {"kind": "card_suit", "suit": "Hearts"},
                {"kind": "card_rank", "ranks": [14, 13]},
                {"kind": "card_face"},
                {"kind": "hand_type", "hand": "Three of a Kind", "mode": "is"}
              ], "effects": [{"kind": "chips", "amount": 20}]},
              {"trigger": "card_held", "conditions": [
                {"kind": "card_suit", "suit": "Spades"}
              ], "effects": [{"kind": "xmult", "amount": 1.5}]},
              {"trigger": "retrigger_scored", "conditions": [
                {"kind": "card_rank", "ranks": [14]},
                {"kind": "hand_type", "hand": "Pair", "mode": "contains"}
              ], "effects": [{"kind": "repetitions", "amount": 1}]},
              {"trigger": "card_discarded", "conditions": [
                {"kind": "card_face"},
                {"kind": "chance", "one_in": 5},
                {"kind": "card_suit", "suit": "Diamonds"}
              ], "effects": [{"kind": "dollars", "amount": 2}]},
              {"trigger": "blind_selected", "conditions": [
                {"kind": "chance", "one_in": 2}
              ], "effects": [{"kind": "dollars", "amount": 3}]},
              {"trigger": "end_of_round", "conditions": [
                {"kind": "no_discards_left"}
              ], "effects": [{"kind": "dollars", "amount": 3}]},
              {"trigger": "hand_scored", "conditions": [
                {"kind": "hand_size", "op": "gte", "n": 4}
              ], "effects": [{"kind": "mult", "amount": 2}]}
            ]
          }]
        }"#;
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn every_trigger_and_condition_is_emitted() {
        let g = build(&spec_mod()).unwrap();
        let lua = &g.main_lua;
        assert!(lua.starts_with("-- made with Balatro Mod Menu's joker creator\n"));
        assert!(lua.contains("context.joker_main"));
        assert!(lua.contains("context.individual and context.cardarea == G.play"));
        assert!(lua.contains(
            "context.individual and context.cardarea == G.hand and not context.end_of_round"
        ));
        assert!(lua.contains("context.repetition and context.cardarea == G.play"));
        assert!(lua.contains("context.discard"));
        assert!(lua.contains("context.setting_blind"));
        assert!(lua.contains("calc_dollar_bonus = function(self, card)"));
        assert!(lua.contains("ret.chips"));
        assert!(lua.contains("ret.mult"));
        assert!(lua.contains("ret.xmult"));
        assert!(lua.contains("ret.dollars"));
        assert!(lua.contains("repetitions = reps"));
        assert!(lua.contains("next(context.poker_hands[\"Flush\"])"));
        assert!(lua.contains("context.scoring_name == \"Three of a Kind\""));
        assert!(lua.contains("c:is_suit(\"Hearts\")"));
        assert!(lua.contains("c:is_suit(\"Spades\")"));
        assert!(lua.contains("c:is_suit(\"Diamonds\")"));
        assert!(lua.contains("c:get_id() == 14"));
        assert!(lua.contains("c:get_id() == 13"));
        assert!(lua.contains("c:is_face()"));
        assert!(lua.contains("#context.full_hand <= 3"));
        assert!(lua.contains("#context.full_hand >= 4"));
        assert!(lua.contains("G.GAME.current_round.discards_left == 0"));
        assert!(lua.contains("SMODS.pseudorandom_probability(card, \""));
        assert!(lua.contains("_1\", 1, card.ability.extra.odds_1)"));
        assert!(lua.contains("(G.GAME and G.GAME.probabilities.normal or 1)"));
        assert!(lua.contains("odds_1 = 4"));
        assert!(lua.contains("key = \"j_lucky_fan\""));
        assert!(lua.contains("path = \"j_lucky_fan.png\""));
        assert!(lua.contains("px = 71, py = 95"));
        assert!(g.warnings.iter().any(|w| w.contains("no art")));
        let v: serde_json::Value = serde_json::from_str(&g.manifest_json).unwrap();
        assert_eq!(v["id"], "bmm_my_jokers");
        assert_eq!(v["dependencies"][0], STEAMODDED_DEPENDENCY);
        assert_eq!(v["main_file"], "main.lua");
        assert_eq!(v["prefix"], "myjokers");
        assert_eq!(v["author"][0], "ayedat");
        assert_eq!(v["badge_colour"], "E5484D");
        syntax_check(lua);
        run_in_fake_game(lua);
    }

    /// Loads the generated mod in a tiny stand-in for Balatro + Steamodded and
    /// calls every hook, so a runtime error (nil index, bad merge) fails the
    /// test. Skipped when no lua interpreter is on PATH.
    fn run_in_fake_game(source: &str) {
        let Some(bin) = ["lua", "lua5.4", "lua5.1", "luajit"]
            .into_iter()
            .find(|b| tool_on_path(b))
        else {
            eprintln!("skipping fake game run; lua not on PATH");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main.lua");
        std::fs::write(&main, source).unwrap();
        let harness = dir.path().join("harness.lua");
        std::fs::write(&harness, FAKE_GAME).unwrap();
        let out = std::process::Command::new(bin)
            .arg(&harness)
            .arg(&main)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "fake game run failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let expect = [
            "joker_main\tchips=10,dollars=1,mult=4,xmult=2",
            "joker_main_4\tmult=2",
            "scored\tchips=20",
            "held\txmult=1.5",
            "held_eor\tnil",
            "retrigger\trepetitions=1",
            "discard\tdollars=2",
            "blind\tdollars=3",
            "dollar_bonus\t3",
            "unrelated\tnil",
        ];
        for line in expect {
            assert!(
                stdout.lines().any(|l| l == line),
                "missing {line:?} in:\n{stdout}"
            );
        }
    }

    const FAKE_GAME: &str = r#"
local J
SMODS = { Atlas = function(t) end, Joker = function(t) J = t end }
G = { play = "play", hand = "hand", GAME = { probabilities = { normal = 1 }, current_round = { discards_left = 0 } } }
function pseudorandom(s) return 0.01 end
function SMODS.pseudorandom_probability(_, seed, num, den)
  return pseudorandom(seed) < G.GAME.probabilities.normal * num / den
end
dofile(arg[1])
local card = { ability = { extra = J.config.extra } }
local function pc(suit, id, face)
  return { is_suit = function(_, s) return s == suit end, get_id = function() return id end, is_face = function() return face end }
end
local function show(t)
  if type(t) ~= "table" then return tostring(t) end
  local o = {}
  for k, v in pairs(t) do o[#o + 1] = k .. "=" .. tostring(v) end
  table.sort(o)
  return table.concat(o, ",")
end
local function p(name, v) print(name .. "\t" .. show(v)) end
assert(#J.loc_vars(J, {}, card).vars == 4)
p("joker_main", J.calculate(J, card, { joker_main = true, poker_hands = { Flush = { 1 } }, full_hand = { 1, 2 } }))
p("joker_main_4", J.calculate(J, card, { joker_main = true, poker_hands = { Flush = {} }, full_hand = { 1, 2, 3, 4 } }))
p("scored", J.calculate(J, card, { individual = true, cardarea = "play", other_card = pc("Hearts", 13, true), scoring_name = "Three of a Kind" }))
p("held", J.calculate(J, card, { individual = true, cardarea = "hand", other_card = pc("Spades", 5, false) }))
p("held_eor", J.calculate(J, card, { individual = true, cardarea = "hand", end_of_round = true, other_card = pc("Spades", 5, false) }))
p("retrigger", J.calculate(J, card, { repetition = true, cardarea = "play", other_card = pc("Clubs", 14, false), poker_hands = { Pair = { 1 } } }))
p("discard", J.calculate(J, card, { discard = true, other_card = pc("Diamonds", 12, true) }))
p("blind", J.calculate(J, card, { setting_blind = true }))
p("dollar_bonus", J.calc_dollar_bonus(J, card))
p("unrelated", J.calculate(J, card, { before = true }))
"#;

    #[test]
    fn rules_with_the_same_trigger_merge_numbers() {
        let mut m = sample("my_jokers");
        m.jokers[0].rules = vec![
            rule(
                Trigger::HandScored,
                vec![Condition::HandType {
                    hand: PokerHand::Flush,
                    mode: HandMode::Contains,
                }],
                vec![
                    Effect::Chips { amount: 10.0 },
                    Effect::Xmult { amount: 2.0 },
                ],
            ),
            rule(
                Trigger::HandScored,
                vec![Condition::HandType {
                    hand: PokerHand::Flush,
                    mode: HandMode::Contains,
                }],
                vec![Effect::Chips { amount: 5.0 }, Effect::Xmult { amount: 3.0 }],
            ),
            rule(
                Trigger::HandScored,
                vec![Condition::HandType {
                    hand: PokerHand::Pair,
                    mode: HandMode::Is,
                }],
                vec![Effect::Mult { amount: 4.0 }],
            ),
            rule(
                Trigger::CardScored,
                vec![Condition::CardFace],
                vec![Effect::Chips { amount: 7.0 }],
            ),
            rule(
                Trigger::RetriggerScored,
                vec![Condition::CardRank { ranks: vec![14] }],
                vec![Effect::Repetitions { amount: 1 }],
            ),
            rule(
                Trigger::RetriggerScored,
                vec![Condition::CardRank { ranks: vec![14] }],
                vec![Effect::Repetitions { amount: 2 }],
            ),
        ];
        let lua = build(&m).unwrap().main_lua;
        assert_eq!(lua.split("(ret.chips or 0) + 15").count(), 2);
        assert!(lua.contains("(ret.xmult or 1) * 6"));
        assert!(lua.contains("(ret.mult or 0) + 4"));
        assert!(lua.contains("(ret.chips or 0) + 7"));
        assert!(!lua.contains("+ 22"));
        assert!(lua.contains("reps = reps + 3"));
        assert!(!lua.contains("reps = reps + 1"));
    }

    #[test]
    fn auto_description_uses_chance_slots_in_order() {
        let mut m = sample("my_jokers");
        m.jokers[0].description_auto = true;
        m.jokers[0].description = vec!["stale".into()];
        m.jokers[0].name = "say \"hi\"]]\\".into();
        m.jokers[0].rules = vec![rule(
            Trigger::HandScored,
            vec![Condition::Chance { one_in: 4 }],
            vec![Effect::Xmult { amount: 2.0 }],
        )];
        let lua = build(&m).unwrap().main_lua;
        assert!(lua.contains("{C:green}#1# in #2#{} chance"));
        assert!(!lua.contains("stale"));
        assert!(lua.contains("say \\\"hi\\\"]]\\\\"));
        assert!(lua.contains("odds_1 = 4"));
        syntax_check(&lua);
    }

    #[test]
    fn validation_errors_name_the_field() {
        let mut m = sample("my_jokers");
        m.jokers.push(joker("second", vec![]));
        m.jokers.push(joker("third", vec![]));
        m.jokers[2].cost = 0;
        let err = build(&m).unwrap_err().to_string();
        assert_eq!(err, "jokers[2].cost: must be 1..50");

        m.jokers[2].cost = 51;
        assert_eq!(
            build(&m).unwrap_err().to_string(),
            "jokers[2].cost: must be 1..50"
        );
        m.jokers[2].cost = 5;
        m.jokers[0].rarity = JokerRarity::Vanilla(0);
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("jokers[0].rarity")
        );
        m.jokers[0].rarity = JokerRarity::Vanilla(5);
        assert!(build(&m).unwrap_err().to_string().contains("must be 1..4"));
        m.jokers[0].rarity = JokerRarity::Vanilla(1);
        m.jokers[0].rules = vec![rule(
            Trigger::HandScored,
            vec![Condition::CardSuit { suit: Suit::Hearts }],
            vec![Effect::Mult { amount: 1.0 }],
        )];
        let err = build(&m).unwrap_err().to_string();
        assert!(err.contains("jokers[0].rules[0].conditions[0]"));
        assert!(err.contains("card_suit is not valid for hand_scored"));

        m.jokers[0].rules = vec![rule(
            Trigger::HandScored,
            vec![],
            vec![Effect::Repetitions { amount: 1 }],
        )];
        let err = build(&m).unwrap_err().to_string();
        assert!(err.contains("jokers[0].rules[0].effects[0]"));
        assert!(err.contains("repetitions is not valid for hand_scored"));

        m.jokers[0].rules = vec![rule(
            Trigger::HandScored,
            vec![],
            vec![Effect::Xmult { amount: 0.0 }],
        )];
        assert!(build(&m).unwrap_err().to_string().contains("must be > 0"));
        m.jokers[0].rules[0].effects = vec![Effect::Xmult { amount: f64::NAN }];
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("must be a finite number")
        );
        m.jokers[0].rules[0].effects = vec![Effect::Chips {
            amount: f64::INFINITY,
        }];
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("must be a finite number")
        );

        m.jokers[0].rules = vec![rule(
            Trigger::HandScored,
            vec![Condition::Chance { one_in: 1 }],
            vec![Effect::Mult { amount: 1.0 }],
        )];
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("one_in: must be 2..1000")
        );
        m.jokers[0].rules[0].conditions = vec![Condition::Chance { one_in: 1001 }];
        assert!(build(&m).unwrap_err().to_string().contains("2..1000"));

        m.jokers[0].rules = vec![rule(
            Trigger::RetriggerScored,
            vec![],
            vec![Effect::Repetitions { amount: 11 }],
        )];
        assert!(build(&m).unwrap_err().to_string().contains("must be 1..10"));
        m.jokers[0].rules = vec![rule(
            Trigger::CardScored,
            vec![Condition::CardRank { ranks: vec![1, 14] }],
            vec![Effect::Chips { amount: 1.0 }],
        )];
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("ranks: must be 2..14")
        );
        m.jokers[0].rules = vec![rule(
            Trigger::HandScored,
            vec![Condition::HandSize {
                op: SizeOp::Lte,
                n: 6,
            }],
            vec![Effect::Mult { amount: 1.0 }],
        )];
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("n: must be 1..5")
        );
        m.jokers[0].rules = vec![];
        m.jokers[1].key = "lucky_fan".into();
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("jokers[1].key: duplicate key")
        );
        m.jokers.pop();
        m.jokers.pop();
        m.prefix = "A".into();
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("prefix: must match")
        );
        m.prefix = "myjokers".into();
        m.id = "Bad".into();
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("id: must match")
        );
        m.id = "con".into();
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("reserved file name")
        );
    }

    #[test]
    fn list_is_newest_first_and_save_keeps_created_at() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        for (id, ts) in [("old", 10i64), ("new", 50), ("mid", 20)] {
            let mut m = sample(id);
            m.updated_at = ts;
            m.created_at = 3;
            std::fs::create_dir_all(tmp.path().join(id)).unwrap();
            std::fs::write(
                tmp.path().join(id).join("project.json"),
                serde_json::to_vec_pretty(&m).unwrap(),
            )
            .unwrap();
        }
        let ids: Vec<_> = store.list().unwrap().into_iter().map(|m| m.id).collect();
        assert_eq!(ids, vec!["new", "mid", "old"]);

        let mut m = sample("fresh");
        m.created_at = 0;
        m.updated_at = 1;
        let saved = store.save(m).unwrap();
        assert!(saved.created_at > 1_700_000_000);
        assert!(saved.updated_at >= saved.created_at);
        assert_eq!(saved.badge_colour, "E5484D");
        let again = store.save(saved).unwrap();
        assert_eq!(again.created_at, store.load("fresh").unwrap().created_at);
        assert!(!again.jokers[0].has_art);
    }

    #[test]
    fn renaming_a_key_moves_art_and_deleting_a_joker_removes_it() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path());
        let mut m = sample("my_jokers");
        m.jokers = vec![joker("alpha", vec![]), joker("beta", vec![])];
        store.save(m).unwrap();
        let png = placeholder_png(
            71,
            95,
            &store.load("my_jokers").unwrap().jokers[0].placeholder,
        )
        .unwrap();
        let png2 = placeholder_png(
            142,
            190,
            &store.load("my_jokers").unwrap().jokers[0].placeholder,
        )
        .unwrap();
        assert_png(&png, 71, 95);
        assert_png(&png2, 142, 190);
        let b1 = BASE64.encode(&png);
        let b2 = BASE64.encode(&png2);
        store.set_art("my_jokers", "alpha", &b1, &b2).unwrap();
        store.set_art("my_jokers", "beta", &b1, &b2).unwrap();
        let art = tmp.path().join("my_jokers").join("art");
        assert!(art.join("alpha.png").is_file());

        let err = store
            .set_art("my_jokers", "alpha", "aGVsbG8=", &b2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png1x"));
        assert!(art.join("alpha.png").is_file());

        let mut m = store.load("my_jokers").unwrap();
        m.jokers[0].key = "renamed".into();
        let saved = store.save(m).unwrap();
        assert!(saved.jokers[0].has_art);
        assert!(!art.join("alpha.png").exists());
        assert!(art.join("renamed.png").is_file());
        assert!(art.join("renamed@2x.png").is_file());
        assert_eq!(std::fs::read(art.join("renamed.png")).unwrap(), png);
        let url = store.get_art("my_jokers", "renamed").unwrap().unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
        assert!(store.get_art("my_jokers", "missing").is_err());

        let mut m = store.load("my_jokers").unwrap();
        m.jokers.retain(|j| j.key == "beta");
        let saved = store.save(m).unwrap();
        assert_eq!(saved.jokers.len(), 1);
        assert!(saved.jokers[0].has_art);
        assert!(!art.join("renamed.png").exists());
        assert!(!art.join("renamed@2x.png").exists());
        assert!(art.join("beta.png").is_file());
        assert!(art.join("beta@2x.png").is_file());
    }

    #[test]
    fn install_replaces_own_folder_and_never_clobbers_a_foreign_one() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("creator"));
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        store.save(sample("my_jokers")).unwrap();

        let installed = store.install("my_jokers", &mods).unwrap();
        assert_eq!(installed.folder, "My Jokers");
        let folder = mods.join("My Jokers");
        assert!(folder.join("main.lua").is_file());
        assert!(folder.join("my_jokers.json").is_file());
        assert!(folder.join(".bmm-creator.json").is_file());
        assert!(folder.join("assets/1x/j_lucky_fan.png").is_file());
        assert!(folder.join("assets/2x/j_lucky_fan.png").is_file());
        let listed = crate::install::list_installed(&mods).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].folder, "My Jokers");

        let st = store.status("my_jokers", Some(&mods)).unwrap();
        assert!(st.installed);
        assert_eq!(st.folder.as_deref(), Some("My Jokers"));
        assert!(!st.outdated);

        std::fs::write(folder.join("extra.txt"), b"gone").unwrap();
        let again = store.install("my_jokers", &mods).unwrap();
        assert_eq!(again.folder, "My Jokers");
        assert!(!folder.join("extra.txt").exists());
        assert!(folder.join("main.lua").is_file());
        assert_eq!(crate::install::list_installed(&mods).unwrap().len(), 1);

        let mut m = store.load("my_jokers").unwrap();
        m.jokers[0].cost = 9;
        store.save(m).unwrap();
        let st = store.status("my_jokers", Some(&mods)).unwrap();
        assert!(st.installed && st.outdated);
        store.install("my_jokers", &mods).unwrap();
        assert!(!store.status("my_jokers", Some(&mods)).unwrap().outdated);

        // A foreign folder with the preferred name is left alone.
        store.uninstall("my_jokers", &mods).unwrap();
        assert!(!store.status("my_jokers", Some(&mods)).unwrap().installed);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("keep.txt"), b"nope").unwrap();
        let moved = store.install("my_jokers", &mods).unwrap();
        assert_eq!(moved.folder, "My Jokers_my_jokers");
        assert_eq!(std::fs::read(folder.join("keep.txt")).unwrap(), b"nope");
        assert!(mods.join("My Jokers_my_jokers").join("main.lua").is_file());
        let names: Vec<_> = crate::install::list_installed(&mods)
            .unwrap()
            .into_iter()
            .map(|m| m.folder)
            .collect();
        assert!(names.iter().any(|n| n == "My Jokers"));
        assert!(names.iter().any(|n| n == "My Jokers_my_jokers"));

        let dest = tmp.path().join("downloads");
        let zip_path = store.export_to("my_jokers", &dest).unwrap();
        assert!(zip_path.extension().is_some_and(|e| e == "zip"));
        let file = std::fs::File::open(&zip_path).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        let mut saw_lua = false;
        let mut saw_marker = false;
        let mut saw_art = false;
        for i in 0..archive.len() {
            let name = archive.by_index(i).unwrap().name().unwrap().to_string();
            assert!(!name.contains('\\'));
            saw_lua |= name.ends_with("main.lua");
            saw_marker |= name.ends_with(".bmm-creator.json");
            saw_art |= name.contains("assets/1x/j_lucky_fan.png");
        }
        assert!(saw_lua && saw_marker && saw_art);

        store.delete("my_jokers", Some(&mods)).unwrap();
        assert!(store.list().unwrap().is_empty());
        assert!(!mods.join("My Jokers_my_jokers").exists());
        assert!(folder.join("keep.txt").is_file());
    }

    #[test]
    fn placeholder_png_has_the_right_pixels() {
        let ph = Placeholder {
            bg: "0000FF".into(),
            fg: "FF0000".into(),
            glyph: String::new(),
        };
        let png = placeholder_png(71, 95, &ph).unwrap();
        let (w, h, px) = inflate_png(&png);
        assert_eq!((w, h), (71, 95));
        assert_eq!(&px[0..3], &[255, 0, 0]);
        let mid = ((h / 2) * w + (w / 2)) as usize * 3;
        assert_eq!(&px[mid..mid + 3], &[0, 0, 255]);
    }

    fn rarity(key: &str) -> CustomRarity {
        CustomRarity {
            code: Default::default(),
            key: key.into(),
            name: "Mythic".into(),
            badge_colour: "8a2be2".into(),
            weight: 0.02,
        }
    }

    fn card_type(key: &str) -> CustomConsumableType {
        CustomConsumableType {
            code: Default::default(),
            key: key.into(),
            name: "Rune".into(),
            primary_colour: "aa00ff".into(),
            secondary_colour: "440066".into(),
            shop_rate: 4.0,
        }
    }

    fn card(key: &str, set: &str, select: (u8, u8), actions: Vec<Action>) -> CustomConsumable {
        CustomConsumable {
            code: Default::default(),
            key: key.into(),
            name: "Gild".into(),
            set: set.into(),
            cost: 4,
            description: vec![],
            description_auto: true,
            placeholder: Placeholder {
                bg: "112233".into(),
                fg: "FFEEDD".into(),
                glyph: "*".into(),
            },
            has_art: false,
            select: SelectRange {
                min: select.0,
                max: select.1,
            },
            actions,
        }
    }

    fn must_err(m: &CreatorMod, needle: &str) {
        let err = build(m).unwrap_err().to_string();
        assert!(err.contains(needle), "expected {needle:?} in {err}");
    }

    #[test]
    fn v1_project_json_still_loads() {
        let raw = r#"{
            "id": "my_jokers",
            "name": "My Jokers",
            "author": "ayedat",
            "description": "desc",
            "version": "1.0.0",
            "prefix": "myjokers",
            "badge_colour": "E5484D",
            "created_at": 1,
            "updated_at": 1,
            "jokers": [{
                "key": "lucky_fan",
                "name": "Lucky Fan",
                "rarity": 1,
                "cost": 5,
                "blueprint_compat": true,
                "eternal_compat": true,
                "perishable_compat": true,
                "description": ["{C:mult}+4{} Mult"],
                "description_auto": false,
                "placeholder": {"bg": "111111", "fg": "E5484D", "glyph": "A"},
                "has_art": false,
                "rules": [{
                    "trigger": "hand_scored",
                    "conditions": [],
                    "effects": [{"kind": "mult", "amount": 4}]
                }]
            }]
        }"#;
        let m: CreatorMod = serde_json::from_str(raw).unwrap();
        assert!(m.rarities.is_empty());
        assert!(m.consumable_types.is_empty());
        assert!(m.consumables.is_empty());
        assert!(m.decks.is_empty());
        assert!(m.vouchers.is_empty());
        assert!(m.challenges.is_empty());
        assert!(m.tags.is_empty());
        assert!(m.blinds.is_empty());
        assert!(m.boosters.is_empty());
        assert!(m.enhancements.is_empty());
        assert!(m.seals.is_empty());
        assert!(m.editions.is_empty());
        assert!(m.suits.is_empty());
        assert!(m.ranks.is_empty());
        assert!(m.sounds.is_empty());
        assert!(m.textures.is_empty());
        assert_eq!(m.jokers[0].rarity, JokerRarity::Vanilla(1));
        assert_eq!(m.jokers[0].stored, Stored::default());
        let lua = build(&m).unwrap().main_lua;
        assert!(lua.contains("rarity = 1,"));
        assert!(!lua.contains("SMODS.Rarity"));
        assert!(!lua.contains("SMODS.Consumable"));
        assert!(!lua.contains("SMODS.Back"));
        assert!(!lua.contains("SMODS.Voucher"));
        assert!(!lua.contains("SMODS.Challenge"));
        assert!(!lua.contains("SMODS.Tag"));
        assert!(!lua.contains("SMODS.Blind"));
        assert!(!lua.contains("SMODS.Booster"));
        assert!(!lua.contains("SMODS.Enhancement"));
        assert!(!lua.contains("SMODS.Seal"));
        assert!(!lua.contains("SMODS.Edition"));
        assert!(!lua.contains("SMODS.Suit"));
        assert!(!lua.contains("SMODS.Rank"));
        assert!(!lua.contains("SMODS.Sound"));
        assert_eq!(
            serde_json::to_value(JokerRarity::Vanilla(2)).unwrap(),
            serde_json::json!(2)
        );
        assert_eq!(
            serde_json::to_value(JokerRarity::Custom("mythic".into())).unwrap(),
            serde_json::json!("mythic")
        );
    }

    #[test]
    fn scaling_and_custom_rarity_are_emitted_and_blueprint_skips_grow() {
        let mut m = sample("my_jokers");
        m.rarities = vec![rarity("mythic")];
        m.jokers[0].name = "Snowball".into();
        m.jokers[0].rarity = JokerRarity::Custom("mythic".into());
        m.jokers[0].description_auto = true;
        m.jokers[0].stored = Stored {
            chips: Some(0.0),
            mult: Some(4.0),
            xmult: Some(3.0),
            dollars: Some(2.0),
        };
        m.jokers[0].rules = vec![
            rule(
                Trigger::HandScored,
                vec![],
                vec![
                    Effect::Grow {
                        stat: Stat::Mult,
                        amount: 2.0,
                    },
                    Effect::GiveStored { stat: Stat::Mult },
                    Effect::GiveStored { stat: Stat::Xmult },
                    Effect::GiveStored { stat: Stat::Chips },
                ],
            ),
            rule(
                Trigger::BeforeScoring,
                vec![],
                vec![Effect::Grow {
                    stat: Stat::Chips,
                    amount: 5.0,
                }],
            ),
            rule(
                Trigger::CardScored,
                vec![],
                vec![Effect::Reset { stat: Stat::Mult }],
            ),
            rule(
                Trigger::EndOfRound,
                vec![],
                vec![
                    Effect::Grow {
                        stat: Stat::Dollars,
                        amount: 1.0,
                    },
                    Effect::GiveStored {
                        stat: Stat::Dollars,
                    },
                ],
            ),
        ];
        let lua = build(&m).unwrap().main_lua;
        assert!(lua.contains("SMODS.Rarity {"));
        assert!(lua.contains("key = \"mythic\""));
        assert!(lua.contains("badge_colour = HEX(\"8A2BE2\")"));
        assert!(lua.contains("default_weight = 0.02"));
        assert!(lua.contains("pools = { [\"Joker\"] = true }"));
        assert!(lua.contains("rarity = \"myjokers_mythic\""));
        assert!(lua.contains("s_chips = 0"));
        assert!(lua.contains("s_mult = 4"));
        assert!(lua.contains("s_xmult = 3"));
        assert!(lua.contains("s_dollars = 2"));
        assert!(lua.contains("context.before"));
        assert!(
            lua.contains("context.end_of_round and context.main_eval and not context.blueprint")
        );
        assert!(lua.contains("if not context.blueprint then"));
        assert!(lua.contains("localize('k_upgrade_ex')"));
        assert!(lua.contains("localize('k_reset')"));
        assert!(lua.contains("if v > 1 then"));
        assert!(lua.contains("if v ~= 0 then"));
        assert!(lua.contains("card.ability.extra.s_mult = card.ability.extra.s_mult + 2"));
        assert!(lua.contains("card.ability.extra.s_mult = 4"));
        assert!(lua.contains(
            "(G.GAME and G.GAME.probabilities.normal or 1), card.ability.extra.s_chips, card.ability.extra.s_mult, card.ability.extra.s_xmult, card.ability.extra.s_dollars"
        ));
        assert!(lua.contains("{C:inactive}(Currently {C:mult}+#3#{C:inactive} Mult)"));
        assert!(lua.contains("This Joker gains {C:mult}+2{} Mult"));
        syntax_check(&lua);
        run_scaling(&lua);
    }

    fn run_scaling(source: &str) {
        let Some(bin) = ["lua", "lua5.4", "lua5.1", "luajit"]
            .into_iter()
            .find(|b| tool_on_path(b))
        else {
            eprintln!("skipping scaling fake game; lua not on PATH");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main.lua");
        std::fs::write(&main, source).unwrap();
        let harness = dir.path().join("harness.lua");
        std::fs::write(&harness, SCALE_HARNESS).unwrap();
        let out = std::process::Command::new(bin)
            .arg(&harness)
            .arg(&main)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "scaling run failed: {}\n{stdout}",
            String::from_utf8_lossy(&out.stderr)
        );
        for line in [
            "rarity\tmyjokers_mythic",
            "hand\tcolour=MULT,message=k_upgrade_ex,mult=6,xmult=3\ts_chips=0,s_dollars=2,s_mult=6,s_xmult=3",
            "hand_bp\tmult=6,xmult=3\ts_chips=0,s_dollars=2,s_mult=6,s_xmult=3",
            "before\tcolour=CHIPS,message=k_upgrade_ex\ts_chips=5,s_dollars=2,s_mult=6,s_xmult=3",
            "before_bp\tnil\ts_chips=5,s_dollars=2,s_mult=6,s_xmult=3",
            "hand2\tchips=5,colour=MULT,message=k_upgrade_ex,mult=8,xmult=3\ts_chips=5,s_dollars=2,s_mult=8,s_xmult=3",
            "reset\tcolour=MULT,message=k_reset\ts_chips=5,s_dollars=2,s_mult=4,s_xmult=3",
            "reset_bp\tnil\ts_chips=5,s_dollars=2,s_mult=4,s_xmult=3",
            "eor\tcolour=MONEY,message=k_upgrade_ex\ts_chips=5,s_dollars=3,s_mult=4,s_xmult=3",
            "pay\t3",
            "eor_bp\tnil\ts_chips=5,s_dollars=3,s_mult=4,s_xmult=3",
            "eor_nomain\tnil\ts_chips=5,s_dollars=3,s_mult=4,s_xmult=3",
            "xskip\tchips=5,mult=4\ts_chips=5,s_dollars=3,s_mult=4,s_xmult=1",
        ] {
            assert!(
                stdout.lines().any(|l| l == line),
                "missing {line:?} in:\n{stdout}"
            );
        }
    }

    const SCALE_HARNESS: &str = r#"
local J, R
function HEX(s) return s end
SMODS = {
  Atlas = function() end,
  Rarity = function(t) R = t end,
  Joker = function(t) J = t end,
  ConsumableType = function() end,
  Consumable = function() end,
}
function localize(k) return k end
G = {
  play = "play", hand = "hand",
  C = { CHIPS = "CHIPS", MULT = "MULT", MONEY = "MONEY" },
  GAME = { probabilities = { normal = 1 }, current_round = { discards_left = 0 } },
}
dofile(arg[1])
local card = { ability = { extra = {} } }
for k, v in pairs(J.config.extra) do card.ability.extra[k] = v end
local function show(t)
  if t == nil then return "nil" end
  if type(t) ~= "table" then return tostring(t) end
  local o = {}
  for k, v in pairs(t) do o[#o + 1] = k .. "=" .. tostring(v) end
  table.sort(o)
  return table.concat(o, ",")
end
local function extra()
  local o = {}
  for k, v in pairs(card.ability.extra) do o[#o + 1] = k .. "=" .. tostring(v) end
  table.sort(o)
  return table.concat(o, ",")
end
local function call(name, ctx)
  print(name .. "\t" .. show(J.calculate(J, card, ctx)) .. "\t" .. extra())
end
print("rarity\t" .. tostring(J.rarity))
assert(R.key == "mythic")
assert(#J.loc_vars(J, {}, card).vars == 5)
local pc = {}
call("hand", { joker_main = true })
call("hand_bp", { joker_main = true, blueprint = 1 })
call("before", { before = true })
call("before_bp", { before = true, blueprint = 1 })
call("hand2", { joker_main = true })
call("reset", { individual = true, cardarea = "play", other_card = pc })
call("reset_bp", { individual = true, cardarea = "play", other_card = pc, blueprint = 1 })
call("eor", { end_of_round = true, main_eval = true })
print("pay\t" .. tostring(J.calc_dollar_bonus(J, card)))
call("eor_bp", { end_of_round = true, main_eval = true, blueprint = 1 })
call("eor_nomain", { end_of_round = true })
card.ability.extra.s_xmult = 1
call("xskip", { joker_main = true, blueprint = 1 })
"#;

    #[test]
    fn consumable_runs_every_action_and_can_use_checks_selection() {
        let mut m = sample("my_jokers");
        m.jokers.clear();
        m.consumable_types = vec![card_type("rune")];
        m.consumables = vec![
            card(
                "kit",
                "Tarot",
                (1, 2),
                vec![
                    Action::Enhance {
                        enhancement: EnhancementPick::Vanilla(Enhancement::Gold),
                    },
                    Action::SetSuit { suit: Suit::Hearts },
                    Action::RankUp { amount: 2 },
                    Action::AddSeal {
                        seal: SealPick::Vanilla(Seal::Gold),
                    },
                    Action::AddEdition {
                        edition: EditionPick::Vanilla(Edition::Foil),
                        target: EditionTarget::Selected,
                    },
                    Action::CopySelected { copies: 1 },
                    Action::DestroySelected,
                    Action::Money { amount: 10.0 },
                    Action::DoubleMoney { max: 20 },
                    Action::LevelUpHand {
                        hand: LevelHand::Hand(PokerHand::Flush),
                        levels: 2,
                    },
                    Action::LevelUpHand {
                        hand: LevelHand::MostPlayed(MostPlayedHand::MostPlayed),
                        levels: 1,
                    },
                    Action::Create {
                        set: "Joker".into(),
                        count: 1,
                    },
                    Action::AddEdition {
                        edition: EditionPick::Vanilla(Edition::Holo),
                        target: EditionTarget::RandomJoker,
                    },
                ],
            ),
            card("cash", "rune", (0, 0), vec![Action::Money { amount: 10.0 }]),
            card(
                "summon",
                "Spectral",
                (0, 0),
                vec![Action::Create {
                    set: "Joker".into(),
                    count: 1,
                }],
            ),
        ];
        let lua = build(&m).unwrap().main_lua;
        for needle in [
            "SMODS.ConsumableType {",
            "key = \"rune\"",
            "primary_colour = HEX(\"AA00FF\")",
            "secondary_colour = HEX(\"440066\")",
            "shop_rate = 4",
            "collection = \"Rune Cards\"",
            "SMODS.Atlas { key = \"c_kit\", path = \"c_kit.png\", px = 71, py = 95 }",
            "SMODS.Consumable {",
            "set = \"Tarot\"",
            "set = \"rune\"",
            "config = { extra = {} }",
            "can_use = function(self, card)",
            "use = function(self, card, area, copier)",
            "G.E_MANAGER:add_event(Event({",
            "card:juice_up(0.3, 0.5)",
            "c:flip()",
            "c:set_ability(G.P_CENTERS.m_gold)",
            "assert(SMODS.change_base(c, \"Hearts\"))",
            "assert(SMODS.modify_rank(c, 2))",
            "c:set_seal(\"Gold\", nil, true)",
            "c:set_edition({ foil = true }, true)",
            "SMODS.destroy_cards(highlighted)",
            "copy_card(c, nil, nil, G.playing_card)",
            "G.hand:emplace(copy)",
            "ease_dollars(10)",
            "ease_dollars(have)",
            "level_up_hand(card, \"Flush\", nil, 2)",
            "level_up_hand(card, best, nil, 1)",
            "SMODS.add_card({ set = \"Joker\", area = area, key_append = \"myjokers_kit\" })",
            "j:set_edition({ holo = true }, true)",
            "Enhances up to {C:attention}2{} selected cards to {C:attention}Gold Cards{}",
            "Gives {C:money}$10{}",
        ] {
            assert!(lua.contains(needle), "missing {needle}");
        }
        syntax_check(&lua);
        run_consumable(&lua);
    }

    fn run_consumable(source: &str) {
        let Some(bin) = ["lua", "lua5.4", "lua5.1", "luajit"]
            .into_iter()
            .find(|b| tool_on_path(b))
        else {
            eprintln!("skipping consumable fake game; lua not on PATH");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main.lua");
        std::fs::write(&main, source).unwrap();
        let harness = dir.path().join("harness.lua");
        std::fs::write(&harness, CARD_HARNESS).unwrap();
        let out = std::process::Command::new(bin)
            .arg(&harness)
            .arg(&main)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "consumable run failed: {}\n{stdout}",
            String::from_utf8_lossy(&out.stderr)
        );
        let expect = [
            "type\trune\t4",
            "can_kit\t0\tfalse",
            "can_kit\t1\ttrue",
            "can_kit\t3\tfalse",
            "can_cash\t0\ttrue",
            "can_summon_full\tfalse",
            "can_summon_room\ttrue",
            "juice_self",
            "flip",
            "juice_card",
            "set_ability:m_gold",
            "change_base:Hearts:nil",
            "modify_rank:2",
            "set_seal:Gold:nil:true",
            "set_edition:foil:true",
            "copy_card:1",
            "emplace",
            "destroy:1",
            "ease_dollars:10",
            "ease_dollars:20",
            "level_up_hand:Flush:2",
            "level_up_hand:Flush:1",
            "update_hand_text:Flush",
            "update_hand_text:",
            "playing_card_added:1",
            "unhighlight",
            "add_card:Joker:myjokers_kit",
            "joker_edition:holo:true",
            "joker_juice",
        ];
        for line in expect {
            assert!(
                stdout.lines().any(|l| l == line),
                "missing {line:?} in:\n{stdout}"
            );
        }
        assert!(
            !stdout.lines().any(|l| l == "calculate_context"),
            "destroy_cards already calculates context; use must not call it again:\n{stdout}"
        );
    }

    const CARD_HARNESS: &str = r#"
local cons, types = {}, {}
function HEX(s) return s end
SMODS = {
  Atlas = function() end,
  Rarity = function() end,
  Joker = function() end,
  ConsumableType = function(t) types[#types + 1] = t end,
  Consumable = function(t) cons[#cons + 1] = t end,
  change_base = function(_, suit, rank)
    print("change_base:" .. tostring(suit) .. ":" .. tostring(rank))
    return true
  end,
  modify_rank = function(_, amount)
    print("modify_rank:" .. tostring(amount))
    return true
  end,
  destroy_cards = function(cards)
    print("destroy:" .. tostring(#cards))
    if cards[1] then cards[1].destroyed = true end
  end,
  add_card = function(t)
    print("add_card:" .. tostring(t.set) .. ":" .. tostring(t.key_append))
  end,
  calculate_context = function()
    print("calculate_context")
  end,
}
function localize(k) return k end
function ease_dollars(n) print("ease_dollars:" .. tostring(n)) end
function level_up_hand(_, hand, _, amount)
  print("level_up_hand:" .. tostring(hand) .. ":" .. tostring(amount))
end
function update_hand_text(_, vals)
  print("update_hand_text:" .. tostring(vals.handname))
end
function playing_card_joker_effects(cards)
  print("playing_card_added:" .. tostring(#cards))
end
function copy_card(_, _, _, id)
  print("copy_card:" .. tostring(id))
  return {
    add_to_deck = function() end,
    start_materialize = function() end,
  }
end
function pseudorandom_element(t) return t[1] end
function pseudoseed(s) return s end
function Event(t) return t end
local events = {}
local function playing()
  return {
    destroyed = false,
    flip = function() print("flip") end,
    juice_up = function() print("juice_card") end,
    set_ability = function(_, a) print("set_ability:" .. tostring(a)) end,
    set_seal = function(_, seal, silent, immediate)
      print("set_seal:" .. tostring(seal) .. ":" .. tostring(silent) .. ":" .. tostring(immediate))
    end,
    set_edition = function(_, ed, immediate)
      local name = "?"
      if ed.foil then name = "foil" elseif ed.holo then name = "holo" elseif ed.polychrome then name = "polychrome" end
      print("set_edition:" .. name .. ":" .. tostring(immediate))
    end,
  }
end
G = {
  C = {},
  GAME = {
    dollars = 40,
    hands = { ["High Card"] = { played = 1 }, Flush = { played = 9 }, Pair = { played = 3 } },
    probabilities = { normal = 1 },
  },
  hand = {
    highlighted = {},
    emplace = function() print("emplace") end,
    unhighlight_all = function() print("unhighlight") end,
  },
  deck = { config = { card_limit = 52 } },
  playing_cards = {},
  playing_card = 0,
  jokers = {
    cards = {
      {
        set_edition = function(_, ed, immediate)
          local name = ed.holo and "holo" or "?"
          print("joker_edition:" .. name .. ":" .. tostring(immediate))
        end,
        juice_up = function() print("joker_juice") end,
      },
    },
    config = { card_limit = 1 },
  },
  consumeables = { cards = { 1, 2 }, config = { card_limit = 2 } },
  E_MANAGER = { add_event = function(_, e) events[#events + 1] = e end },
  P_CENTERS = {
    m_bonus = "m_bonus", m_mult = "m_mult", m_wild = "m_wild", m_glass = "m_glass",
    m_steel = "m_steel", m_stone = "m_stone", m_gold = "m_gold", m_lucky = "m_lucky",
  },
}
dofile(arg[1])
print("type\t" .. types[1].key .. "\t" .. tostring(types[1].shop_rate))
local function find(key)
  for _, c in ipairs(cons) do if c.key == key then return c end end
end
local kit, cash, summon = find("kit"), find("cash"), find("summon")
local function can(name, c, n)
  G.hand.highlighted = {}
  for i = 1, n do G.hand.highlighted[i] = playing() end
  print(name .. "\t" .. tostring(n) .. "\t" .. tostring(c.can_use(c, {})))
end
can("can_kit", kit, 0)
can("can_kit", kit, 1)
can("can_kit", kit, 3)
G.hand.highlighted = {}
print("can_cash\t0\t" .. tostring(cash.can_use(cash, {})))
print("can_summon_full\t" .. tostring(summon.can_use(summon, {})))
G.jokers.config.card_limit = 5
print("can_summon_room\t" .. tostring(summon.can_use(summon, {})))
G.hand.highlighted = { playing() }
events = {}
kit.use(kit, { juice_up = function() print("juice_self") end }, nil, nil)
for _, e in ipairs(events) do e.func() end
"#;

    #[test]
    fn v2_validation_errors_name_the_field() {
        let mut m = sample("my_jokers");
        m.jokers[0].rules = vec![rule(
            Trigger::HandScored,
            vec![],
            vec![Effect::Grow {
                stat: Stat::Mult,
                amount: 2.0,
            }],
        )];
        must_err(&m, "jokers[0].stored.mult: must be set");
        m.jokers[0].stored.mult = Some(f64::NAN);
        must_err(&m, "jokers[0].stored.mult: must be a finite number");
        m.jokers[0].stored.mult = Some(0.0);
        m.jokers[0].rules[0].effects = vec![Effect::Grow {
            stat: Stat::Mult,
            amount: f64::INFINITY,
        }];
        must_err(
            &m,
            "jokers[0].rules[0].effects[0].amount: must be a finite number",
        );

        m.jokers[0].stored = Stored::default();
        m.jokers[0].rules = vec![rule(
            Trigger::RetriggerScored,
            vec![],
            vec![Effect::Grow {
                stat: Stat::Mult,
                amount: 1.0,
            }],
        )];
        must_err(&m, "grow mult is not valid for retrigger_scored");
        m.jokers[0].rules = vec![rule(
            Trigger::CardHeld,
            vec![],
            vec![Effect::GiveStored {
                stat: Stat::Dollars,
            }],
        )];
        must_err(&m, "give_stored dollars is not valid for card_held");
        m.jokers[0].rules = vec![rule(
            Trigger::EndOfRound,
            vec![],
            vec![Effect::GiveStored { stat: Stat::Chips }],
        )];
        must_err(&m, "give_stored chips is not valid for end_of_round");
        m.jokers[0].rules = vec![rule(
            Trigger::BeforeScoring,
            vec![],
            vec![Effect::GiveStored { stat: Stat::Mult }],
        )];
        must_err(&m, "give_stored mult is not valid for before_scoring");
        m.jokers[0].rules = vec![rule(
            Trigger::BeforeScoring,
            vec![Condition::CardSuit { suit: Suit::Hearts }],
            vec![Effect::Grow {
                stat: Stat::Chips,
                amount: 1.0,
            }],
        )];
        must_err(&m, "card_suit is not valid for before_scoring");

        m.jokers[0].rules = vec![];
        m.jokers[0].rarity = JokerRarity::Custom("nope".into());
        must_err(
            &m,
            "rarities[0]: cannot remove rarity \"nope\" while jokers[0].rarity uses it",
        );
        m.rarities = vec![rarity("mythic")];
        m.jokers[0].rarity = JokerRarity::Custom("mythic".into());
        assert!(build(&m).is_ok());
        m.jokers[0].rarity = JokerRarity::Custom("gone".into());
        must_err(&m, "rarities[1]:");
        m.jokers[0].rarity = JokerRarity::Custom("Bad".into());
        must_err(&m, "jokers[0].rarity: must be 1..4 or a rarity key");

        m.jokers[0].rarity = JokerRarity::Vanilla(1);
        m.rarities.push(rarity("mythic"));
        must_err(&m, "rarities[1].key: duplicate key");
        m.rarities.pop();
        m.rarities[0].weight = 0.0;
        must_err(&m, "rarities[0].weight: must be > 0 and <= 1");
        m.rarities[0].weight = 1.5;
        must_err(&m, "rarities[0].weight");
        m.rarities[0].weight = 0.02;

        m.consumables = vec![card(
            "lucky_fan",
            "Tarot",
            (0, 0),
            vec![Action::Money { amount: 1.0 }],
        )];
        must_err(&m, "consumables[0].key: duplicate key");
        m.consumables[0].key = "gild".into();
        m.consumables[0].cost = 0;
        must_err(&m, "consumables[0].cost: must be 1..20");
        m.consumables[0].cost = 21;
        must_err(&m, "consumables[0].cost: must be 1..20");
        m.consumables[0].cost = 4;
        m.consumables[0].set = "Rune".into();
        must_err(&m, "consumables[0].set:");
        m.consumables[0].set = "Tarot".into();
        m.consumables[0].select = SelectRange { min: 3, max: 1 };
        must_err(&m, "consumables[0].select.min: must be <= select.max");
        m.consumables[0].select = SelectRange { min: 0, max: 6 };
        must_err(&m, "consumables[0].select.max: must be 0..5");
        m.consumables[0].select = SelectRange { min: 0, max: 2 };
        m.consumables[0].actions = vec![Action::Enhance {
            enhancement: EnhancementPick::Vanilla(Enhancement::Gold),
        }];
        must_err(
            &m,
            "consumables[0].select.min: must be at least 1 when an action uses the selection",
        );
        m.consumables[0].select = SelectRange { min: 0, max: 0 };
        m.consumables[0].actions = vec![Action::AddEdition {
            edition: EditionPick::Vanilla(Edition::Foil),
            target: EditionTarget::Selected,
        }];
        must_err(
            &m,
            "consumables[0].actions[0].target: selected needs select.max >= 1",
        );
        m.consumables[0].actions.clear();
        must_err(&m, "consumables[0].actions: add at least one action");
        m.consumables[0].select = SelectRange { min: 1, max: 1 };
        m.consumables[0].actions = vec![Action::RankUp { amount: 13 }];
        must_err(&m, "consumables[0].actions[0].amount: must be 1..12");
        m.consumables[0].actions = vec![Action::CopySelected { copies: 6 }];
        must_err(&m, "consumables[0].actions[0].copies: must be 1..5");
        m.consumables[0].actions = vec![Action::Money { amount: -51.0 }];
        must_err(&m, "consumables[0].actions[0].amount: must be -50..100");
        m.consumables[0].actions = vec![Action::Money { amount: 101.0 }];
        must_err(&m, "must be -50..100");
        m.consumables[0].actions = vec![Action::DoubleMoney { max: 0 }];
        must_err(&m, "consumables[0].actions[0].max: must be 1..100");
        m.consumables[0].actions = vec![Action::LevelUpHand {
            hand: LevelHand::MostPlayed(MostPlayedHand::MostPlayed),
            levels: 11,
        }];
        must_err(&m, "consumables[0].actions[0].levels: must be 1..10");
        m.consumables[0].actions = vec![Action::Create {
            set: "nope".into(),
            count: 1,
        }];
        must_err(&m, "consumables[0].actions[0].set:");
        m.consumables[0].actions = vec![Action::Create {
            set: "Joker".into(),
            count: 6,
        }];
        must_err(&m, "consumables[0].actions[0].count: must be 1..5");

        m.consumables[0].actions = vec![Action::Money { amount: 1.0 }];
        m.consumables[0].select = SelectRange { min: 0, max: 0 };
        m.consumable_types = vec![card_type("rune"), card_type("rune")];
        must_err(&m, "consumable_types[1].key: duplicate key");
        m.consumable_types.pop();
        m.consumable_types[0].shop_rate = 11.0;
        must_err(&m, "consumable_types[0].shop_rate: must be 0..10");
        m.consumable_types[0].shop_rate = 4.0;
        m.consumables[0].set = "rune".into();
        assert!(build(&m).is_ok());
    }

    #[test]
    fn consumable_art_renames_and_install_writes_placeholder_pngs() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("creator"));
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        let mut m = sample("my_jokers");
        m.jokers.clear();
        m.consumables = vec![
            card(
                "gild",
                "Tarot",
                (1, 1),
                vec![Action::Enhance {
                    enhancement: EnhancementPick::Vanilla(Enhancement::Gold),
                }],
            ),
            card(
                "wind",
                "Planet",
                (0, 0),
                vec![Action::Money { amount: 3.0 }],
            ),
        ];
        store.save(m).unwrap();
        let png = placeholder_png(
            71,
            95,
            &Placeholder {
                bg: "112233".into(),
                fg: "FFEEDD".into(),
                glyph: "*".into(),
            },
        )
        .unwrap();
        let png2 = placeholder_png(
            142,
            190,
            &Placeholder {
                bg: "112233".into(),
                fg: "FFEEDD".into(),
                glyph: "*".into(),
            },
        )
        .unwrap();
        let b1 = BASE64.encode(&png);
        let b2 = BASE64.encode(&png2);
        store.set_art("my_jokers", "gild", &b1, &b2).unwrap();
        assert!(store.load("my_jokers").unwrap().consumables[0].has_art);
        let art = tmp.path().join("creator").join("my_jokers").join("art");
        assert!(art.join("gild.png").is_file());

        let mut m = store.load("my_jokers").unwrap();
        m.consumables[0].key = "gilded".into();
        let saved = store.save(m).unwrap();
        assert!(saved.consumables[0].has_art);
        assert!(!art.join("gild.png").exists());
        assert!(art.join("gilded.png").is_file());
        assert!(art.join("gilded@2x.png").is_file());
        let url = store.get_art("my_jokers", "gilded").unwrap().unwrap();
        assert!(url.starts_with("data:image/png;base64,"));

        let mut m = store.load("my_jokers").unwrap();
        m.consumables.retain(|c| c.key == "wind");
        let saved = store.save(m).unwrap();
        assert!(!saved.consumables[0].has_art);
        assert!(!art.join("gilded.png").exists());

        let installed = store.install("my_jokers", &mods).unwrap();
        let folder = mods.join(&installed.folder);
        let one = std::fs::read(folder.join("assets/1x/c_wind.png")).unwrap();
        let two = std::fs::read(folder.join("assets/2x/c_wind.png")).unwrap();
        assert!(one.starts_with(PNG_SIG));
        assert!(two.starts_with(PNG_SIG));
        assert!(folder.join("main.lua").is_file());
        let lua = std::fs::read_to_string(folder.join("main.lua")).unwrap();
        assert!(lua.contains("c_wind.png"));
    }

    fn ph() -> Placeholder {
        Placeholder {
            bg: "112233".into(),
            fg: "FFEEDD".into(),
            glyph: "*".into(),
        }
    }

    fn iref(source: ItemSource, key: &str) -> ItemRef {
        ItemRef {
            source,
            key: key.into(),
        }
    }

    fn setup_mod() -> CreatorMod {
        let mut m = sample("my_jokers");
        m.consumables = vec![card(
            "gild",
            "Tarot",
            (0, 0),
            vec![Action::Money { amount: 3.0 }],
        )];
        m.decks = vec![Deck {
            code: Default::default(),
            key: "gilded".into(),
            name: "Gilded Deck".into(),
            description: vec![],
            description_auto: true,
            placeholder: ph(),
            has_art: false,
            start: DeckStart {
                dollars: 5,
                hands: 1,
                discards: -1,
                hand_size: 2,
                joker_slots: 1,
                consumable_slots: -1,
                suits: Some(vec![
                    CardSuit::Vanilla(Suit::Spades),
                    CardSuit::Vanilla(Suit::Hearts),
                ]),
                ranks: Some(vec![CardRank::Vanilla(14), CardRank::Vanilla(10)]),
                enhancement: Some(EnhancementPick::Vanilla(Enhancement::Gold)),
                jokers: vec![
                    iref(ItemSource::Vanilla, "j_joker"),
                    iref(ItemSource::Mod, "lucky_fan"),
                ],
                consumables: vec![iref(ItemSource::Mod, "gild")],
                vouchers: vec![iref(ItemSource::Mod, "clearance")],
            },
        }];
        m.vouchers = vec![
            Voucher {
                code: Default::default(),
                key: "upgrade".into(),
                name: "Upgrade".into(),
                cost: 10,
                requires: Some(iref(ItemSource::Mod, "clearance")),
                description: vec![],
                description_auto: true,
                placeholder: ph(),
                has_art: false,
                effects: vec![VoucherEffect::Hands { amount: 1 }],
            },
            Voucher {
                code: Default::default(),
                key: "clearance".into(),
                name: "Clearance".into(),
                cost: 10,
                requires: None,
                description: vec![],
                description_auto: true,
                placeholder: ph(),
                has_art: false,
                effects: vec![
                    VoucherEffect::Dollars { amount: 8 },
                    VoucherEffect::ShopSlots { amount: 1 },
                    VoucherEffect::HandSize { amount: -1 },
                    VoucherEffect::InterestCap { amount: 25 },
                    VoucherEffect::RerollDiscount { amount: 2 },
                    VoucherEffect::ShopDiscount { percent: 25 },
                ],
            },
        ];
        m.challenges = vec![Challenge {
            code: Default::default(),
            key: "lucky_fan".into(),
            name: "Lucky Run".into(),
            deck: iref(ItemSource::Vanilla, "b_red"),
            rules: vec![ChallengeRule {
                id: "no_interest".into(),
            }],
            modifiers: ChallengeModifiers {
                dollars: Some(4),
                ..ChallengeModifiers::default()
            },
            jokers: vec![ChallengeJoker {
                item: iref(ItemSource::Vanilla, "j_joker"),
                eternal: true,
                edition: Some(ChallengeEdition::Foil),
            }],
            consumables: vec![iref(ItemSource::Vanilla, "c_fool")],
            vouchers: vec![iref(ItemSource::Vanilla, "v_overstock_norm")],
            banned: ChallengeBanned {
                jokers: vec![iref(ItemSource::Mod, "lucky_fan")],
                tags: vec![
                    iref(ItemSource::Vanilla, "tag_economy"),
                    iref(ItemSource::Mod, "payday"),
                ],
                blinds: vec![iref(ItemSource::Vanilla, "bl_hook")],
                ..ChallengeBanned::default()
            },
            suits: Some(vec![CardSuit::Vanilla(Suit::Spades)]),
            ranks: Some(vec![
                CardRank::Vanilla(2),
                CardRank::Vanilla(14),
                CardRank::Vanilla(10),
            ]),
        }];
        m.tags = vec![
            Tag {
                code: Default::default(),
                key: "payday".into(),
                name: "Payday".into(),
                description: vec![],
                description_auto: true,
                placeholder: ph(),
                has_art: false,
                min_ante: 3,
                reward: TagReward::Dollars { amount: 15 },
            },
            Tag {
                code: Default::default(),
                key: "pack".into(),
                name: "Pack".into(),
                description: vec![],
                description_auto: true,
                placeholder: ph(),
                has_art: false,
                min_ante: 1,
                reward: TagReward::Booster {
                    pack: iref(ItemSource::Vanilla, "p_arcana_normal_1"),
                },
            },
            Tag {
                code: Default::default(),
                key: "spawn".into(),
                name: "Spawn".into(),
                description: vec![],
                description_auto: true,
                placeholder: ph(),
                has_art: false,
                min_ante: 1,
                reward: TagReward::Create {
                    item: None,
                    set: "Joker".into(),
                    rarity: Some(JokerRarity::Vanilla(2)),
                },
            },
            Tag {
                code: Default::default(),
                key: "redo".into(),
                name: "Redo".into(),
                description: vec![],
                description_auto: true,
                placeholder: ph(),
                has_art: false,
                min_ante: 1,
                reward: TagReward::FreeReroll { count: 2 },
            },
        ];
        m
    }

    #[test]
    fn run_setup_emits_prefixed_refs_and_runs_hooks() {
        let bare: Voucher = serde_json::from_value(serde_json::json!({
            "key": "clearance",
            "name": "Clearance",
            "description": [],
            "description_auto": false,
            "placeholder": {"bg": "112233", "fg": "FFEEDD", "glyph": "*"},
            "has_art": false,
            "effects": [{"kind": "dollars", "amount": 8}]
        }))
        .unwrap();
        assert_eq!(bare.cost, 10);
        assert!(bare.requires.is_none());
        let bare_deck: Deck = serde_json::from_value(serde_json::json!({
            "key": "gilded",
            "name": "Gilded",
            "description": [],
            "description_auto": false,
            "placeholder": {"bg": "112233", "fg": "FFEEDD", "glyph": "*"},
            "has_art": false
        }))
        .unwrap();
        assert_eq!(bare_deck.start, DeckStart::default());
        let bare_tag: Tag = serde_json::from_value(serde_json::json!({
            "key": "payday",
            "name": "Payday",
            "description": [],
            "description_auto": false,
            "placeholder": {"bg": "112233", "fg": "FFEEDD", "glyph": "*"},
            "has_art": false,
            "reward": {"kind": "dollars", "amount": 15}
        }))
        .unwrap();
        assert_eq!(bare_tag.min_ante, 1);

        let m = setup_mod();
        let g = build(&m).unwrap();
        let lua = &g.main_lua;
        for needle in [
            "SMODS.Back {",
            "SMODS.Voucher {",
            "SMODS.Challenge {",
            "SMODS.Tag {",
            "name = \"b_myjokers_gilded\"",
            "j_myjokers_lucky_fan",
            "c_myjokers_gild",
            "v_myjokers_clearance",
            "tag_myjokers_payday",
            "type = \"Red Deck\"",
            "\"j_joker\"",
            "\"c_fool\"",
            "\"v_overstock_norm\"",
            "\"tag_economy\"",
            "\"bl_hook\"",
            "\"p_arcana_normal_1\"",
            "edition = \"foil\"",
            "consumeables = {",
            "min_ante = 3",
            "px = 34, py = 34",
            "[\"T\"] = true",
            "[\"2\"] = true",
            "[\"S\"] = true",
            "\"Ace\"",
            "\"10\"",
            "type = \"blind\"",
            "change_free_rerolls(2)",
            "change_shop_size(1)",
            "G.hand:change_size(-1)",
            "ease_dollars(8)",
            "ease_dollars(15)",
        ] {
            assert!(lua.contains(needle), "missing {needle}");
        }
        assert!(g.warnings.iter().any(|w| w.contains("decks[0]: no art")));
        assert!(g.warnings.iter().any(|w| w.contains("vouchers[0]: no art")));
        assert!(g.warnings.iter().any(|w| w.contains("tags[0]: no art")));
        assert!(!g.warnings.iter().any(|w| w.contains("no jokers")));
        syntax_check(lua);
        run_setup_in_fake_game(lua);
    }

    fn run_setup_in_fake_game(source: &str) {
        let Some(bin) = ["lua", "lua5.4", "lua5.1", "luajit"]
            .into_iter()
            .find(|b| tool_on_path(b))
        else {
            eprintln!("skipping setup fake game run; lua not on PATH");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main.lua");
        std::fs::write(&main, source).unwrap();
        let harness = dir.path().join("harness.lua");
        std::fs::write(&harness, SETUP_HARNESS).unwrap();
        let out = std::process::Command::new(bin)
            .arg(&harness)
            .arg(&main)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "setup fake game failed: {}\n{stdout}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            stdout.lines().any(|l| l == "setup ok"),
            "missing setup ok in:\n{stdout}"
        );
    }

    const SETUP_HARNESS: &str = r#"
local backs, vouchers, challenges, tags = {}, {}, {}, {}
local added = {}
local used = {}
local eased = 0
local rerolls = 0
SMODS = {
  Atlas = function() end,
  Joker = function() end,
  Consumable = function() end,
  ConsumableType = function() end,
  Rarity = function() end,
  Back = function(t) backs[#backs + 1] = t end,
  Voucher = function(t) vouchers[#vouchers + 1] = t end,
  Challenge = function(t) challenges[#challenges + 1] = t end,
  Tag = function(t) tags[#tags + 1] = t end,
  add_card = function(t) added[#added + 1] = t return {} end,
  change_free_rerolls = function(n) rerolls = n end,
}
function ease_dollars(n) eased = eased + n end
function change_shop_size(n) shop_delta = n end
function Event(t) return t end
Card = setmetatable({}, { __call = function(cls) return setmetatable({}, { __index = cls }) end })
Card.apply_to_run = function() voucher_applied = true end
local enhanced = nil
G = {
  GAME = {
    starting_params = { dollars = 4, hands = 4, discards = 3, hand_size = 8, joker_slots = 5, consumable_slots = 2 },
    round_resets = { hands = 4, discards = 3, ante = 1, reroll_cost = 5 },
    current_round = { hands_left = 4, discards_left = 3 },
    interest_cap = 5,
    discount_percent = 0,
    used_vouchers = {},
  },
  hand = { change_size = function(_, n) hand_delta = n end },
  jokers = { config = { card_limit = 5 } },
  consumeables = { config = { card_limit = 2 } },
  playing_cards = { { set_ability = function(_, c) enhanced = c end } },
  P_CENTERS = { m_gold = "m_gold" },
  P_CARDS = { empty = {} },
  C = { GREEN = "green" },
  E_MANAGER = { add_event = function(_, e) e.func() end },
  CARD_W = 1,
  CARD_H = 1,
  FUNCS = { use_card = function(e) used[#used + 1] = e.config.ref_table end },
}
G.P_CENTERS["v_myjokers_clearance"] = {}
dofile(arg[1])
local function find(list, key)
  for _, o in ipairs(list) do
    if o.key == key then return o end
  end
end
local back = find(backs, "gilded")
assert(back.name == "b_myjokers_gilded")
assert(back.config.jokers[1] == "j_joker")
assert(back.config.jokers[2] == "j_myjokers_lucky_fan")
assert(back.initial_deck.ranks[1] == "10")
assert(back.initial_deck.ranks[2] == "Ace")
assert(back.initial_deck.suits[1] == "Spades")
back.apply(back, back)
local p = G.GAME.starting_params
assert(p.dollars == 9 and p.hands == 5 and p.discards == 2)
assert(p.hand_size == 10 and p.joker_slots == 6 and p.consumable_slots == 1)
assert(G.GAME.used_vouchers["v_myjokers_clearance"] == true)
assert(voucher_applied == true)
assert(added[1].key == "c_myjokers_gild" and added[1].set == "Tarot")
assert(enhanced == "m_gold")
added = {}
eased = 0
local clearance = find(vouchers, "clearance")
local upgrade = find(vouchers, "upgrade")
assert(upgrade.requires[1] == "v_myjokers_clearance")
clearance.redeem(clearance, {})
assert(eased == 8 and hand_delta == -1 and shop_delta == 1)
assert(G.GAME.interest_cap == 25 and G.GAME.discount_percent == 25)
assert(G.GAME.round_resets.reroll_cost == 3)
upgrade.redeem(upgrade, {})
assert(G.GAME.round_resets.hands == 5)
local ch = find(challenges, "lucky_fan")
assert(ch.unlocked(ch) == true)
assert(ch.deck.type == "Red Deck")
assert(ch.jokers[1].id == "j_joker" and ch.jokers[1].edition == "foil" and ch.jokers[1].eternal == true)
assert(ch.consumeables[1].id == "c_fool")
assert(ch.vouchers[1].id == "v_overstock_norm")
assert(ch.restrictions.banned_cards[1].id == "j_myjokers_lucky_fan")
assert(ch.restrictions.banned_tags[1].id == "tag_economy")
assert(ch.restrictions.banned_tags[2].id == "tag_myjokers_payday")
assert(ch.restrictions.banned_other[1].id == "bl_hook")
assert(ch.restrictions.banned_other[1].type == "blind")
assert(ch.deck.yes_suits.S == true)
assert(ch.deck.yes_ranks["2"] == true and ch.deck.yes_ranks.T == true and ch.deck.yes_ranks.A == true)
assert(ch.rules.custom[1].id == "no_interest")
assert(ch.rules.modifiers[1].value == 4)
local payday = find(tags, "payday")
assert(payday.min_ante == 3)
assert(payday.in_pool(payday) == false)
G.GAME.round_resets.ante = 3
assert(payday.in_pool(payday) == true)
assert(payday.apply(payday, {}, { type = "eval" }) == nil)
local function run_tag(t)
  eased = 0
  local obj = {
    yep = function(_, msg, _, fn) yep_msg = msg fn() end,
    triggered = false,
  }
  local res = t.apply(t, obj, { type = "immediate" })
  return res, obj
end
local res, obj = run_tag(payday)
assert(res == true and obj.triggered == true and yep_msg == "Payday" and eased == 15)
run_tag(find(tags, "pack"))
assert(used[1].from_tag == true and used[1].cost == 0)
run_tag(find(tags, "spawn"))
assert(added[1].set == "Joker" and added[1].rarity == 2)
run_tag(find(tags, "redo"))
assert(rerolls == 2)
print("setup ok")
"#;

    #[test]
    fn run_setup_validation_names_fields() {
        let mut m = setup_mod();
        m.decks[0].start.dollars = 101;
        must_err(&m, "decks[0].start.dollars: must be -10..100");
        m.decks[0].start.dollars = 5;
        m.decks[0].start.hands = 6;
        must_err(&m, "decks[0].start.hands: must be -3..5");
        m.decks[0].start.hands = 1;
        m.decks[0].start.suits = Some(vec![]);
        must_err(&m, "decks[0].start.suits: must not be empty");
        m.decks[0].start.suits = Some(vec![CardSuit::Vanilla(Suit::Spades)]);
        m.decks[0].key = "lucky_fan".into();
        must_err(&m, "decks[0].key: duplicate key");
        m.decks[0].key = "gilded".into();

        m.vouchers[0].cost = 0;
        must_err(&m, "vouchers[0].cost: must be 1..50");
        m.vouchers[0].cost = 10;
        m.vouchers[0].effects.clear();
        must_err(&m, "vouchers[0].effects: must not be empty");
        m.vouchers[0].effects = vec![VoucherEffect::ShopDiscount { percent: 91 }];
        must_err(&m, "vouchers[0].effects[0].percent: must be 1..90");
        m.vouchers[0].effects = vec![VoucherEffect::Hands { amount: 1 }];
        m.vouchers[1].requires = Some(iref(ItemSource::Mod, "clearance"));
        must_err(&m, "vouchers[1].requires: must not require itself");
        m.vouchers[1].requires = None;

        m.challenges[0].rules[0].id = "discard_cost".into();
        must_err(
            &m,
            "challenges[0].rules[0].id: must be a supported challenge rule",
        );
        m.challenges[0].rules[0].id = "set_seed".into();
        must_err(&m, "challenges[0].rules[0].id:");
        m.challenges[0].rules[0].id = "daily".into();
        must_err(&m, "challenges[0].rules[0].id:");
        m.challenges[0].rules[0].id = "no_interest".into();
        m.challenges[0].deck = iref(ItemSource::Vanilla, "b_nope");
        must_err(&m, "challenges[0].deck.key: must be a vanilla deck key");
        m.challenges[0].deck = iref(ItemSource::Vanilla, "j_joker");
        must_err(&m, "challenges[0].deck.key: must start with b_");
        m.challenges[0].deck = iref(ItemSource::Vanilla, "b_red");
        m.challenges[0].banned.blinds = vec![iref(ItemSource::Mod, "hook")];
        must_err(
            &m,
            "challenges[0].banned.blinds[0].key: must be a key in this mod",
        );
        m.challenges[0].banned.blinds = vec![iref(ItemSource::Vanilla, "bl_hook")];

        m.tags[0].min_ante = 0;
        must_err(&m, "tags[0].min_ante: must be 1..8");
        m.tags[0].min_ante = 9;
        must_err(&m, "tags[0].min_ante: must be 1..8");
        m.tags[0].min_ante = 3;
        m.tags[0].reward = TagReward::Dollars { amount: 0 };
        must_err(&m, "tags[0].reward.amount: must be 1..50");
        m.tags[0].reward = TagReward::Dollars { amount: 15 };
        m.tags[3].reward = TagReward::FreeReroll { count: 6 };
        must_err(&m, "tags[3].reward.count: must be 1..5");
        m.tags[3].reward = TagReward::FreeReroll { count: 2 };
        m.tags[1].reward = TagReward::Booster {
            pack: iref(ItemSource::Mod, "arcana"),
        };
        must_err(&m, "tags[1].reward.pack.key: must be a key in this mod");
        m.tags[1].reward = TagReward::Booster {
            pack: iref(ItemSource::Vanilla, "p_arcana_normal_1"),
        };
        m.tags[2].reward = TagReward::Create {
            item: None,
            set: "Nope".into(),
            rarity: None,
        };
        must_err(&m, "tags[2].reward.set:");
        m.tags[2].reward = TagReward::Create {
            item: None,
            set: "Joker".into(),
            rarity: Some(JokerRarity::Custom("mythic".into())),
        };
        must_err(&m, "tags[2].reward.rarity: must be 1..4 or a rarity key");
    }

    #[test]
    fn art_sizes_are_checked_per_kind() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("creator"));
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        store.save(setup_mod()).unwrap();
        let art = tmp.path().join("creator").join("my_jokers").join("art");

        let small = placeholder_png(34, 34, &ph()).unwrap();
        let small2 = placeholder_png(68, 68, &ph()).unwrap();
        let card = placeholder_png(71, 95, &ph()).unwrap();
        let card2 = placeholder_png(142, 190, &ph()).unwrap();
        let b_small = BASE64.encode(&small);
        let b_small2 = BASE64.encode(&small2);
        let b_card = BASE64.encode(&card);
        let b_card2 = BASE64.encode(&card2);

        let err = store
            .set_art("my_jokers", "lucky_fan", &b_small, &b_small2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png1x: must be 71x95"), "{err}");
        assert!(!art.join("lucky_fan.png").exists());

        store
            .set_art("my_jokers", "lucky_fan", &b_card, &b_card2)
            .unwrap();
        assert!(store.load("my_jokers").unwrap().jokers[0].has_art);

        let err = store
            .set_art("my_jokers", "payday", &b_card, &b_card2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png1x: must be 34x34"), "{err}");
        assert!(!art.join("payday.png").exists());

        store
            .set_art("my_jokers", "payday", &b_small, &b_small2)
            .unwrap();
        assert!(store.load("my_jokers").unwrap().tags[0].has_art);

        let err = store
            .set_art("my_jokers", "gilded", &b_card, &b_card)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png2x: must be 142x190"), "{err}");
        assert!(!art.join("gilded.png").exists());

        store
            .set_art("my_jokers", "gilded", &b_card, &b_card2)
            .unwrap();

        let installed = store.install("my_jokers", &mods).unwrap();
        let folder = mods.join(&installed.folder);
        assert_png(
            &std::fs::read(folder.join("assets/1x/tag_payday.png")).unwrap(),
            34,
            34,
        );
        assert_png(
            &std::fs::read(folder.join("assets/2x/tag_payday.png")).unwrap(),
            68,
            68,
        );
        assert_png(
            &std::fs::read(folder.join("assets/1x/b_gilded.png")).unwrap(),
            71,
            95,
        );
        assert_png(
            &std::fs::read(folder.join("assets/2x/b_gilded.png")).unwrap(),
            142,
            190,
        );
        assert_png(
            &std::fs::read(folder.join("assets/1x/v_clearance.png")).unwrap(),
            71,
            95,
        );
        let lua = std::fs::read_to_string(folder.join("main.lua")).unwrap();
        assert!(lua.contains("SMODS.Back"));
        assert!(lua.contains("SMODS.Tag"));
    }

    fn assert_png(bytes: &[u8], w: u32, h: u32) {
        assert!(bytes.starts_with(PNG_SIG));
        let (iw, ih, _) = inflate_png(bytes);
        assert_eq!((iw, ih), (w, h));
    }

    fn inflate_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        assert!(bytes.starts_with(PNG_SIG));
        let mut i = 8usize;
        let mut w = 0u32;
        let mut h = 0u32;
        let mut idat = Vec::new();
        while i + 8 <= bytes.len() {
            let len = u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
            let tag = &bytes[i + 4..i + 8];
            let data = &bytes[i + 8..i + 8 + len];
            if tag == b"IHDR" {
                w = u32::from_be_bytes(data[0..4].try_into().unwrap());
                h = u32::from_be_bytes(data[4..8].try_into().unwrap());
            } else if tag == b"IDAT" {
                idat.extend_from_slice(data);
            }
            i += 12 + len;
        }
        use std::io::Read;
        let mut dec = flate2::read::ZlibDecoder::new(&idat[..]);
        let mut raw = Vec::new();
        dec.read_to_end(&mut raw).unwrap();
        let stride = 1 + (w as usize) * 3;
        assert_eq!(raw.len(), stride * h as usize);
        let mut px = Vec::with_capacity((w * h * 3) as usize);
        for row in raw.chunks(stride) {
            assert_eq!(row[0], 0);
            px.extend_from_slice(&row[1..]);
        }
        (w, h, px)
    }

    fn round2_json() -> &'static str {
        r#"{
            "id": "my_jokers",
            "name": "My Jokers",
            "author": "ayedat",
            "description": "desc",
            "version": "1.0.0",
            "prefix": "myjokers",
            "badge_colour": "E5484D",
            "created_at": 1,
            "updated_at": 1,
            "jokers": [{
                "key": "lucky_fan",
                "name": "Lucky Fan",
                "rarity": 1,
                "cost": 5,
                "blueprint_compat": true,
                "eternal_compat": true,
                "perishable_compat": true,
                "description": ["Lucky"],
                "description_auto": false,
                "placeholder": {"bg": "111111", "fg": "E5484D", "glyph": "A"},
                "has_art": false,
                "rules": []
            }],
            "consumables": [{
                "key": "gild",
                "name": "Gild",
                "set": "Tarot",
                "cost": 4,
                "description": [],
                "description_auto": true,
                "placeholder": {"bg": "111111", "fg": "E5484D", "glyph": "G"},
                "has_art": false,
                "select": {"min": 1, "max": 1},
                "actions": [
                    {"kind": "enhance", "enhancement": {"source": "mod", "key": "ember"}},
                    {"kind": "enhance", "enhancement": {"source": "vanilla", "key": "m_gold"}},
                    {"kind": "add_seal", "seal": {"source": "mod", "key": "echo"}},
                    {"kind": "add_seal", "seal": {"source": "vanilla", "key": "Red"}},
                    {"kind": "add_edition", "edition": {"source": "mod", "key": "gilt"}, "target": "selected"},
                    {"kind": "add_edition", "edition": {"source": "vanilla", "key": "e_foil"}, "target": "random_joker"}
                ]
            }],
            "decks": [{
                "key": "gilded",
                "name": "Gilded Deck",
                "description": [],
                "description_auto": true,
                "placeholder": {"bg": "111111", "fg": "E5484D", "glyph": "D"},
                "has_art": false,
                "start": {"enhancement": {"source": "mod", "key": "ember"}}
            }],
            "blinds": [{
                "key": "drought",
                "name": "The Drought",
                "description_auto": true,
                "boss": {"min_ante": 1, "showdown": false},
                "chips_mult": 2,
                "dollars": 5,
                "debuffs": [
                    {"kind": "suit", "suit": "Hearts"},
                    {"kind": "max_cards", "n": 3},
                    {"kind": "hand_size", "delta": -1},
                    {"kind": "lose_dollars_per_card", "amount": 2},
                    {"kind": "halve_base"}
                ]
            }],
            "boosters": [
                {
                    "key": "crate",
                    "name": "Joker Crate",
                    "description_auto": true,
                    "cost": 4,
                    "weight": 1,
                    "size": 3,
                    "choose": 1,
                    "contents": {"set": "Joker", "only_mod": true}
                },
                {
                    "key": "standard",
                    "name": "Standard",
                    "description_auto": true,
                    "contents": {"set": "Playing", "only_mod": false}
                }
            ],
            "enhancements": [{
                "key": "ember",
                "name": "Ember",
                "description_auto": true,
                "scored": [{"kind": "mult", "amount": 15}],
                "destroy_chance": 6,
                "weight": 5
            }],
            "seals": [{
                "key": "echo",
                "name": "Echo Seal",
                "description_auto": true,
                "scored": [{"kind": "repetitions", "amount": 1}],
                "end_of_round_held": [{"kind": "dollars", "amount": 3}],
                "on_discard": {"create": "Spectral"},
                "weight": 5
            }],
            "editions": [
                {
                    "key": "gilt",
                    "name": "Gilt",
                    "description_auto": true,
                    "look": "holo",
                    "xmult": 1.2,
                    "extra_cost": 2,
                    "in_shop": true
                },
                {
                    "key": "plain",
                    "name": "Plain",
                    "description_auto": true,
                    "look": "none"
                }
            ]
        }"#
    }

    fn round2_mod() -> CreatorMod {
        serde_json::from_str(round2_json()).unwrap()
    }

    #[test]
    fn legacy_center_strings_round_trip_and_item_refs_stay_objects() {
        let enhance: Action =
            serde_json::from_str(r#"{"kind":"enhance","enhancement":"gold"}"#).unwrap();
        assert!(matches!(
            enhance,
            Action::Enhance {
                enhancement: EnhancementPick::Vanilla(Enhancement::Gold)
            }
        ));
        assert_eq!(
            serde_json::to_value(&enhance).unwrap()["enhancement"],
            "gold"
        );

        let seal: Action = serde_json::from_str(r#"{"kind":"add_seal","seal":"red"}"#).unwrap();
        assert!(matches!(
            seal,
            Action::AddSeal {
                seal: SealPick::Vanilla(Seal::Red)
            }
        ));
        assert_eq!(serde_json::to_value(&seal).unwrap()["seal"], "Red");

        let edition: Action =
            serde_json::from_str(r#"{"kind":"add_edition","edition":"foil","target":"selected"}"#)
                .unwrap();
        assert!(matches!(
            edition,
            Action::AddEdition {
                edition: EditionPick::Vanilla(Edition::Foil),
                ..
            }
        ));
        assert_eq!(serde_json::to_value(&edition).unwrap()["edition"], "foil");

        let item: Action = serde_json::from_str(
            r#"{"kind":"enhance","enhancement":{"source":"mod","key":"ember"}}"#,
        )
        .unwrap();
        let back = serde_json::to_value(&item).unwrap();
        assert_eq!(back["enhancement"]["source"], "mod");
        assert_eq!(back["enhancement"]["key"], "ember");

        let start: DeckStart = serde_json::from_str(r#"{"enhancement":"gold"}"#).unwrap();
        assert!(matches!(
            start.enhancement,
            Some(EnhancementPick::Vanilla(Enhancement::Gold))
        ));
        assert_eq!(serde_json::to_value(&start).unwrap()["enhancement"], "gold");

        let referred: DeckStart =
            serde_json::from_str(r#"{"enhancement":{"source":"vanilla","key":"m_gold"}}"#).unwrap();
        let back = serde_json::to_value(&referred).unwrap();
        assert_eq!(back["enhancement"]["key"], "m_gold");
    }

    #[test]
    fn in_run_content_emits_prefixes_and_runs_hooks() {
        let m = round2_mod();
        let lua = build(&m).unwrap().main_lua;
        for needle in [
            "atlas_table = \"ANIMATION_ATLAS\"",
            "frames = 21",
            "px = 34",
            "py = 34",
            "SMODS.Blind {",
            "key = \"drought\"",
            "mult = 2",
            "recalc_debuff = function(self, card, from_blind)",
            "debuff_hand = function(self, cards, hand, handname, check)",
            "modify_hand = function(self, cards, poker_hands, text, mult, hand_chips)",
            "G.hand:change_size(-1)",
            "G.hand:change_size(1)",
            "ease_dollars(-(2) * n)",
            "SMODS.Booster {",
            "key = \"crate\"",
            "config = { extra = 3, choose = 1 }",
            "set = \"Joker\"",
            "\"j_myjokers_lucky_fan\"",
            "set = \"Base\"",
            "SMODS.Enhancement {",
            "key = \"ember\"",
            "replace_base_card = false",
            "shatters = true",
            "config = { extra = 6 }",
            "SMODS.Seal {",
            "key = \"echo\"",
            "label = \"Echo Seal\"",
            "get_p_dollars = function(self, card)",
            "SMODS.Edition {",
            "key = \"gilt\"",
            "shader = \"holo\"",
            "prefix_config = { shader = false }",
            "x_mult = 1.2",
            "extra_cost = 2",
            "in_shop = true",
            "shader = false",
            "c:set_ability(G.P_CENTERS.m_myjokers_ember)",
            "c:set_ability(G.P_CENTERS.m_gold)",
            "c:set_seal(\"myjokers_echo\", nil, true)",
            "c:set_seal(\"Red\", nil, true)",
            "c:set_edition(\"e_myjokers_gilt\", true)",
            "j:set_edition({ foil = true }, true)",
        ] {
            assert!(lua.contains(needle), "missing {needle}");
        }
        assert!(!lua.contains("seal_myjokers_echo"));
        assert!(!lua.contains("set_seal(\"echo\""));
        syntax_check(&lua);
        run_in_run(&lua);
    }

    #[test]
    fn in_run_validation_names_fields() {
        let mut m = round2_mod();
        m.enhancements[0].scored = vec![Effect::Repetitions { amount: 1 }];
        must_err(
            &m,
            "enhancements[0].scored[0]: repetitions is not valid for scored",
        );
        m = round2_mod();
        m.seals[0].scored = vec![Effect::Grow {
            stat: Stat::Chips,
            amount: 1.0,
        }];
        must_err(&m, "seals[0].scored[0]: grow chips is not valid for scored");
        m.seals[0].scored.clear();
        m.seals[0].end_of_round_held = vec![Effect::Mult { amount: 2.0 }];
        must_err(
            &m,
            "seals[0].end_of_round_held[0]: mult is not valid for end_of_round_held",
        );
        m = round2_mod();
        m.blinds[0].chips_mult = 11;
        must_err(&m, "blinds[0].chips_mult: must be 1..10");
        m.blinds[0].chips_mult = 2;
        m.blinds[0].boss.min_ante = 5;
        m.blinds[0].boss.max_ante = Some(2);
        must_err(&m, "blinds[0].boss.max_ante: must be >= min_ante");
        m.blinds[0].boss.min_ante = 1;
        m.blinds[0].boss.max_ante = None;
        m.blinds[0].debuffs = vec![BlindDebuff::MaxCards { n: 0 }];
        must_err(&m, "blinds[0].debuffs[0].n: must be 1..5");
        m.blinds[0].key = "lucky_fan".into();
        must_err(&m, "blinds[0].key: duplicate key");

        m = round2_mod();
        m.boosters[0].choose = 9;
        must_err(&m, "boosters[0].choose: must be 1..3");
        m.boosters[0].choose = 1;
        m.boosters[0].contents.set = "Playing".into();
        m.boosters[0].contents.only_mod = true;
        must_err(
            &m,
            "boosters[0].contents.set: this mod has no items of that set",
        );
        m.boosters[0].contents.set = "Nope".into();
        m.boosters[0].contents.only_mod = false;
        must_err(&m, "boosters[0].contents.set:");

        m = round2_mod();
        m.enhancements[0].destroy_chance = Some(0);
        must_err(&m, "enhancements[0].destroy_chance: must be 1..1000");
        m.enhancements[0].destroy_chance = Some(6);
        m.seals[0].on_discard.create = Some("Joker".into());
        must_err(
            &m,
            "seals[0].on_discard.create: must be Tarot, Planet, or Spectral",
        );
        m.seals[0].on_discard.create = Some("Spectral".into());
        m.editions[0].xmult = 0.0;
        must_err(&m, "editions[0].xmult: must be > 0");
        m.editions[0].xmult = 1.2;
        m.editions[0].key = "lucky_fan".into();
        m.consumables[0].actions[4] = Action::AddEdition {
            edition: EditionPick::Ref(iref(ItemSource::Mod, "lucky_fan")),
            target: EditionTarget::Selected,
        };
        assert!(build(&m).is_ok());

        m = round2_mod();
        m.consumables[0].actions[0] = Action::Enhance {
            enhancement: EnhancementPick::Ref(iref(ItemSource::Mod, "missing")),
        };
        must_err(
            &m,
            "consumables[0].actions[0].enhancement.key: must be a key in this mod",
        );
        m.consumables[0].actions[0] = Action::Enhance {
            enhancement: EnhancementPick::Ref(iref(ItemSource::Vanilla, "m_nope")),
        };
        must_err(
            &m,
            "consumables[0].actions[0].enhancement.key: must be a vanilla enhancement key",
        );
        m.consumables[0].actions[0] = Action::Enhance {
            enhancement: EnhancementPick::Vanilla(Enhancement::Gold),
        };
        m.consumables[0].actions[2] = Action::AddSeal {
            seal: SealPick::Ref(iref(ItemSource::Vanilla, "gold")),
        };
        must_err(
            &m,
            "consumables[0].actions[2].seal.key: must be Gold, Red, Blue, or Purple",
        );
        m.consumables[0].actions[2] = Action::AddSeal {
            seal: SealPick::Ref(iref(ItemSource::Vanilla, "Red")),
        };
        m.consumables[0].actions[4] = Action::AddEdition {
            edition: EditionPick::Ref(iref(ItemSource::Vanilla, "e_nope")),
            target: EditionTarget::Selected,
        };
        must_err(
            &m,
            "consumables[0].actions[4].edition.key: must be a vanilla edition key",
        );
        m.consumables[0].actions[4] = Action::AddEdition {
            edition: EditionPick::Ref(iref(ItemSource::Vanilla, "e_foil")),
            target: EditionTarget::RandomJoker,
        };
        m.decks[0].start.enhancement = Some(EnhancementPick::Ref(iref(ItemSource::Mod, "missing")));
        must_err(
            &m,
            "decks[0].start.enhancement.key: must be a key in this mod",
        );
    }

    #[test]
    fn in_run_art_sizes_and_blind_strip() {
        let tmp = tempfile::tempdir().unwrap();
        let store = Store::new(tmp.path().join("creator"));
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        store.save(round2_mod()).unwrap();

        let small = placeholder_png(34, 34, &ph()).unwrap();
        let small2 = placeholder_png(68, 68, &ph()).unwrap();
        let card = placeholder_png(71, 95, &ph()).unwrap();
        let card2 = placeholder_png(142, 190, &ph()).unwrap();
        let b_small = BASE64.encode(&small);
        let b_small2 = BASE64.encode(&small2);
        let b_card = BASE64.encode(&card);
        let b_card2 = BASE64.encode(&card2);

        let err = store
            .set_art("my_jokers", "drought", &b_card, &b_card2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png1x: must be 34x34"), "{err}");

        let err = store
            .set_art("my_jokers", "crate", &b_small, &b_small2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png1x: must be 71x95"), "{err}");

        let err = store
            .set_art("my_jokers", "ember", &b_small, &b_small2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png1x: must be 71x95"), "{err}");

        let err = store
            .set_art("my_jokers", "echo", &b_card, &b_card)
            .unwrap_err()
            .to_string();
        assert!(err.contains("png2x: must be 142x190"), "{err}");

        let err = store
            .set_art("my_jokers", "gilt", &b_card, &b_card2)
            .unwrap_err()
            .to_string();
        assert!(err.contains("no item with key gilt"), "{err}");

        store
            .set_art("my_jokers", "drought", &b_small, &b_small2)
            .unwrap();
        store
            .set_art("my_jokers", "crate", &b_card, &b_card2)
            .unwrap();
        store
            .set_art("my_jokers", "ember", &b_card, &b_card2)
            .unwrap();
        store
            .set_art("my_jokers", "echo", &b_card, &b_card2)
            .unwrap();
        assert!(store.load("my_jokers").unwrap().blinds[0].has_art);
        assert!(store.load("my_jokers").unwrap().seals[0].has_art);

        let installed = store.install("my_jokers", &mods).unwrap();
        let folder = mods.join(&installed.folder);
        assert_png(
            &std::fs::read(folder.join("assets/1x/bl_drought.png")).unwrap(),
            34 * 21,
            34,
        );
        assert_png(
            &std::fs::read(folder.join("assets/2x/bl_drought.png")).unwrap(),
            68 * 21,
            68,
        );
        assert_png(
            &std::fs::read(folder.join("assets/1x/p_crate.png")).unwrap(),
            71,
            95,
        );
        assert_png(
            &std::fs::read(folder.join("assets/2x/m_ember.png")).unwrap(),
            142,
            190,
        );
        assert_png(
            &std::fs::read(folder.join("assets/1x/seal_echo.png")).unwrap(),
            71,
            95,
        );
        assert!(!folder.join("assets/1x/e_gilt.png").exists());
    }

    const IN_RUN_HARNESS: &str = r#"
local objects = {}
local function ignore() end
SMODS = {
  Atlas = ignore,
  Joker = ignore,
  Consumable = ignore,
  Back = ignore,
}
local function take(kind)
  return function(o)
    o._kind = kind
    objects[#objects + 1] = o
  end
end
SMODS.Blind = take("blind")
SMODS.Booster = take("booster")
SMODS.Enhancement = take("enhancement")
SMODS.Seal = take("seal")
SMODS.Edition = take("edition")
function HEX(s) return s end
dofile(arg[1])

local function find(kind, key)
  for _, o in ipairs(objects) do
    if o._kind == kind and o.key == key then return o end
  end
  error("missing " .. kind .. " " .. tostring(key))
end

local play = {}
local hand = {}
G = {
  play = play,
  hand = hand,
  pack_cards = {},
  consumeables = {},
  C = { DYN_UI = { MAIN = {} }, BLACK = "black" },
}
hand.highlighted = { {}, {} }
function hand:change_size(n) print("hand\t" .. tostring(n)) end
function ease_dollars(n) print("dollars\t" .. tostring(n)) end
function ease_colour() end
function ease_background_colour(t) print("bg\t" .. tostring(t.new_colour)) end
function pseudorandom_element(list) return list[1] end
function pseudoseed() return "seed" end
function SMODS.pseudorandom_probability() return true end
function SMODS.add_card(t) print("add\t" .. tostring(t.set)) end

local heart = {
  is_suit = function(_, s) return s == "Hearts" end,
  is_face = function() return false end,
  get_id = function() return 14 end,
}
local spade = {
  is_suit = function(_, s) return s == "Spades" end,
  is_face = function() return false end,
  get_id = function() return 2 end,
}

local blind = find("blind", "drought")
assert(blind.mult == 2)
assert(blind.dollars == 5)
assert(blind:recalc_debuff(heart) == true)
assert(blind:recalc_debuff(spade) == false)
assert(blind:debuff_hand({ 1, 2, 3 }, nil, "Pair") == false)
assert(blind:debuff_hand({ 1, 2, 3, 4 }, nil, "Pair") == true)
local mult, chips, changed = blind:modify_hand({}, {}, {}, 10, 20)
assert(mult == 5 and chips == 10 and changed == true)
blind:set_blind()
blind:disable()
assert(blind:press_play() == true)

local pack = find("booster", "crate")
assert(pack.config.extra == 3 and pack.config.choose == 1)
local made = pack:create_card()
assert(made.key == "j_myjokers_lucky_fan")
assert(made.set == "Joker")
assert(made.area == G.pack_cards)
pack:ease_background_colour()
local standard = find("booster", "standard")
local base = standard:create_card()
assert(base.set == "Base")

local ember = find("enhancement", "ember")
assert(ember.replace_base_card == false)
assert(ember.shatters == true)
assert(ember.weight == 5)
local scored = ember:calculate(heart, { main_scoring = true, cardarea = play })
assert(scored and scored.mult == 15)
local broken = ember:calculate(heart, { destroy_card = heart, cardarea = play })
assert(broken and broken.remove == true)

local echo = find("seal", "echo")
assert(echo.weight == 5)
local rep = echo:calculate(heart, { repetition = true, cardarea = play })
assert(rep and rep.repetitions == 1)
assert(echo:get_p_dollars(heart) == 3)
echo:calculate(heart, { discard = true })

local gilt = find("edition", "gilt")
assert(gilt.shader == "holo")
assert(gilt.extra_cost == 2)
assert(gilt.in_shop == true)
assert(gilt.config.x_mult == 1.2)
local post = gilt:calculate(heart, { post_joker = true })
assert(post and post.xmult == 1.2)
local on_card = gilt:calculate(heart, { main_scoring = true, cardarea = play })
assert(on_card and on_card.xmult == 1.2)
local plain = find("edition", "plain")
assert(plain.shader == false)

print("round2 ok")
"#;

    fn run_in_run(source: &str) {
        let Some(bin) = ["lua", "lua5.4", "lua5.1", "luajit"]
            .into_iter()
            .find(|b| tool_on_path(b))
        else {
            eprintln!("skipping in-run fake game; lua not on PATH");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main.lua");
        std::fs::write(&main, source).unwrap();
        let harness = dir.path().join("harness.lua");
        std::fs::write(&harness, IN_RUN_HARNESS).unwrap();
        let out = std::process::Command::new(bin)
            .arg(&harness)
            .arg(&main)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success(),
            "in-run hooks failed: {}\n{stdout}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(stdout.contains("round2 ok"), "{stdout}");
    }

    fn syntax_check(source: &str) {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(tmp.path(), source).unwrap();
        if let Some(bin) = ["luac", "luac5.4", "luac5.1", "luac5.3"]
            .into_iter()
            .find(|b| tool_on_path(b))
        {
            let out = std::process::Command::new(bin)
                .arg("-p")
                .arg(tmp.path())
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "luac -p failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            return;
        }
        if let Some(bin) = ["lua", "lua5.4", "lua5.1", "luajit"]
            .into_iter()
            .find(|b| tool_on_path(b))
        {
            let path = tmp.path().to_string_lossy().replace('\\', "/");
            let code = format!("assert(loadfile([[{path}]]))");
            let out = std::process::Command::new(bin)
                .arg("-e")
                .arg(code)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "lua loadfile failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            return;
        }
        eprintln!("skipping lua syntax check; luac/lua not on PATH");
    }

    fn tool_on_path(bin: &str) -> bool {
        std::process::Command::new(bin)
            .arg("-v")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    mod code_view;
}
