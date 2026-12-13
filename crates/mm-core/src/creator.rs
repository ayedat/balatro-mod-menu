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
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomJoker {
    pub key: String,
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
    fn as_str(self) -> &'static str {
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
    pub name: String,
    pub badge_colour: String,
    pub weight: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomConsumableType {
    pub key: String,
    pub name: String,
    pub primary_colour: String,
    pub secondary_colour: String,
    pub shop_rate: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomConsumable {
    pub key: String,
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
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seal {
    Gold,
    Red,
    Blue,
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
}

impl Edition {
    fn display_name(self) -> &'static str {
        match self {
            Self::Foil => "Foil",
            Self::Holo => "Holographic",
            Self::Polychrome => "Polychrome",
        }
    }

    /// Table passed to `card:set_edition`.
    fn lua_table(self) -> &'static str {
        match self {
            Self::Foil => "{ foil = true }",
            Self::Holo => "{ holo = true }",
            Self::Polychrome => "{ polychrome = true }",
        }
    }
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
        enhancement: Enhancement,
    },
    SetSuit {
        suit: Suit,
    },
    RankUp {
        amount: u32,
    },
    AddSeal {
        seal: Seal,
    },
    AddEdition {
        edition: Edition,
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
    if m.author.is_empty() || m.author.chars().count() > 80 || has_control(&m.author) {
        return Err(field_err("author", "must be 1..80 characters"));
    }
    if m.description.chars().count() > 2000 || has_control(&m.description) {
        return Err(field_err("description", "must be at most 2000 characters"));
    }
    if !is_version(&m.version) {
        return Err(field_err("version", "must look like 1.0.0"));
    }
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
        normalise_rarity(i, r, &mut rarity_keys)?;
    }
    let mut type_keys = HashSet::new();
    for (i, t) in m.consumable_types.iter_mut().enumerate() {
        normalise_consumable_type(i, t, &mut type_keys)?;
    }

    let mut seen = HashSet::new();
    for (i, j) in m.jokers.iter_mut().enumerate() {
        normalise_joker(i, j, &mut seen, &rarity_keys)?;
    }
    for (i, c) in m.consumables.iter_mut().enumerate() {
        normalise_consumable(i, c, &mut seen, &type_keys)?;
    }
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

fn normalise_rarity(i: usize, r: &mut CustomRarity, seen: &mut HashSet<String>) -> Result<()> {
    let p = format!("rarities[{i}]");
    r.key = r.key.trim().to_string();
    r.name = r.name.trim().to_string();
    r.badge_colour = r.badge_colour.trim().to_string();
    check_key(&format!("{p}.key"), &r.key, seen)?;
    check_display_name(&format!("{p}.name"), &r.name)?;
    r.badge_colour = normalise_hex(&r.badge_colour)
        .ok_or_else(|| field_err(&format!("{p}.badge_colour"), "must be RRGGBB"))?;
    if !r.weight.is_finite() || r.weight <= 0.0 || r.weight > 1.0 {
        return Err(field_err(&format!("{p}.weight"), "must be > 0 and <= 1"));
    }
    Ok(())
}

fn normalise_consumable_type(
    i: usize,
    t: &mut CustomConsumableType,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("consumable_types[{i}]");
    t.key = t.key.trim().to_string();
    t.name = t.name.trim().to_string();
    t.primary_colour = t.primary_colour.trim().to_string();
    t.secondary_colour = t.secondary_colour.trim().to_string();
    check_key(&format!("{p}.key"), &t.key, seen)?;
    check_display_name(&format!("{p}.name"), &t.name)?;
    t.primary_colour = normalise_hex(&t.primary_colour)
        .ok_or_else(|| field_err(&format!("{p}.primary_colour"), "must be RRGGBB"))?;
    t.secondary_colour = normalise_hex(&t.secondary_colour)
        .ok_or_else(|| field_err(&format!("{p}.secondary_colour"), "must be RRGGBB"))?;
    if !t.shop_rate.is_finite() || !(0.0..=10.0).contains(&t.shop_rate) {
        return Err(field_err(&format!("{p}.shop_rate"), "must be 0..10"));
    }
    Ok(())
}

fn normalise_joker(
    i: usize,
    j: &mut CustomJoker,
    seen: &mut HashSet<String>,
    rarity_keys: &HashSet<String>,
) -> Result<()> {
    let p = format!("jokers[{i}]");
    j.key = j.key.trim().to_string();
    j.name = j.name.trim().to_string();
    j.placeholder.glyph = j.placeholder.glyph.trim().to_string();

    check_key(&format!("{p}.key"), &j.key, seen)?;
    check_display_name(&format!("{p}.name"), &j.name)?;
    match &mut j.rarity {
        JokerRarity::Vanilla(n) => {
            if !(1..=4).contains(n) {
                return Err(field_err(&format!("{p}.rarity"), "must be 1..4"));
            }
        }
        JokerRarity::Custom(key) => {
            *key = key.trim().to_string();
            if !is_id(key) {
                return Err(field_err(
                    &format!("{p}.rarity"),
                    "must be 1..4 or a rarity key",
                ));
            }
            // A joker pointing at a rarity that isn't in the list is the
            // "can't delete a rarity that's in use" case. The field path is
            // the missing rarity slot, not the joker.
            if !rarity_keys.contains(key) {
                let slot = rarity_keys.len();
                return Err(field_err(
                    &format!("rarities[{slot}]"),
                    &format!("cannot remove rarity \"{key}\" while {p}.rarity uses it"),
                ));
            }
        }
    }
    for stat in Stat::each() {
        if let Some(v) = j.stored.get(stat)
            && !v.is_finite()
        {
            return Err(field_err(
                &format!("{p}.stored.{}", stat.as_str()),
                "must be a finite number",
            ));
        }
    }
    if !(1..=50).contains(&j.cost) {
        return Err(field_err(&format!("{p}.cost"), "must be 1..50"));
    }
    j.placeholder.bg = normalise_hex(&j.placeholder.bg)
        .ok_or_else(|| field_err(&format!("{p}.placeholder.bg"), "must be RRGGBB"))?;
    j.placeholder.fg = normalise_hex(&j.placeholder.fg)
        .ok_or_else(|| field_err(&format!("{p}.placeholder.fg"), "must be RRGGBB"))?;
    if j.placeholder.glyph.chars().count() > 32 || has_control(&j.placeholder.glyph) {
        return Err(field_err(
            &format!("{p}.placeholder.glyph"),
            "must be at most 32 characters",
        ));
    }

    for (ri, rule) in j.rules.iter_mut().enumerate() {
        normalise_rule(&p, ri, rule)?;
    }
    let mut needed = [false; 4];
    for rule in &j.rules {
        for effect in &rule.effects {
            if let Some(stat) = effect.scale_stat() {
                needed[stat.index()] = true;
            }
        }
    }
    for stat in Stat::each() {
        if needed[stat.index()] && j.stored.get(stat).is_none() {
            return Err(field_err(
                &format!("{p}.stored.{}", stat.as_str()),
                "must be set",
            ));
        }
    }
    if j.description_auto {
        j.description = auto_description(j);
    }
    if j.description.len() > 200 {
        return Err(field_err(&format!("{p}.description"), "too many lines"));
    }
    for (li, line) in j.description.iter().enumerate() {
        if line.chars().count() > 400 || has_control(line) {
            return Err(field_err(
                &format!("{p}.description[{li}]"),
                "must be at most 400 characters",
            ));
        }
    }
    Ok(())
}

fn normalise_rule(p: &str, ri: usize, rule: &mut Rule) -> Result<()> {
    let rp = format!("{p}.rules[{ri}]");
    if rule.effects.is_empty() {
        return Err(field_err(
            &format!("{rp}.effects"),
            "add at least one effect",
        ));
    }
    for (ci, cond) in rule.conditions.iter_mut().enumerate() {
        let cp = format!("{rp}.conditions[{ci}]");
        if !rule.trigger.allows_condition(cond.kind()) {
            return Err(field_err(
                &cp,
                &format!(
                    "{} is not valid for {}",
                    cond.kind_name(),
                    rule.trigger.as_str()
                ),
            ));
        }
        match cond {
            Condition::CardRank { ranks } => {
                if ranks.is_empty() {
                    return Err(field_err(&format!("{cp}.ranks"), "must not be empty"));
                }
                for r in ranks.iter() {
                    if !(2..=14).contains(r) {
                        return Err(field_err(&format!("{cp}.ranks"), "must be 2..14"));
                    }
                }
                ranks.sort_unstable();
                ranks.dedup();
            }
            Condition::HandSize { n, .. } if !(1..=5).contains(n) => {
                return Err(field_err(&format!("{cp}.n"), "must be 1..5"));
            }
            Condition::Chance { one_in } if !(2..=1000).contains(one_in) => {
                return Err(field_err(&format!("{cp}.one_in"), "must be 2..1000"));
            }
            _ => {}
        }
    }
    for (ei, effect) in rule.effects.iter().enumerate() {
        let ep = format!("{rp}.effects[{ei}]");
        if !rule.trigger.allows_effect(effect) {
            return Err(field_err(
                &ep,
                &format!(
                    "{} is not valid for {}",
                    effect.error_label(),
                    rule.trigger.as_str()
                ),
            ));
        }
        match effect {
            Effect::Chips { amount }
            | Effect::Mult { amount }
            | Effect::Dollars { amount }
            | Effect::Grow { amount, .. } => {
                if !amount.is_finite() {
                    return Err(field_err(
                        &format!("{ep}.amount"),
                        "must be a finite number",
                    ));
                }
            }
            Effect::Xmult { amount } => {
                if !amount.is_finite() {
                    return Err(field_err(
                        &format!("{ep}.amount"),
                        "must be a finite number",
                    ));
                }
                if *amount <= 0.0 {
                    return Err(field_err(&format!("{ep}.amount"), "must be > 0"));
                }
            }
            Effect::Repetitions { amount } => {
                if !(1..=10).contains(amount) {
                    return Err(field_err(&format!("{ep}.amount"), "must be 1..10"));
                }
            }
            Effect::Reset { .. } | Effect::GiveStored { .. } => {}
        }
    }
    Ok(())
}

const VANILLA_SETS: [&str; 3] = ["Tarot", "Planet", "Spectral"];
const CREATE_SETS: [&str; 4] = ["Tarot", "Planet", "Spectral", "Joker"];

fn known_set(set: &str, type_keys: &HashSet<String>) -> bool {
    VANILLA_SETS.contains(&set) || type_keys.contains(set)
}

fn known_create_set(set: &str, type_keys: &HashSet<String>) -> bool {
    CREATE_SETS.contains(&set) || type_keys.contains(set)
}

fn normalise_consumable(
    i: usize,
    c: &mut CustomConsumable,
    seen: &mut HashSet<String>,
    type_keys: &HashSet<String>,
) -> Result<()> {
    let p = format!("consumables[{i}]");
    c.key = c.key.trim().to_string();
    c.name = c.name.trim().to_string();
    c.set = c.set.trim().to_string();
    c.placeholder.glyph = c.placeholder.glyph.trim().to_string();

    check_key(&format!("{p}.key"), &c.key, seen)?;
    check_display_name(&format!("{p}.name"), &c.name)?;
    if !known_set(&c.set, type_keys) {
        return Err(field_err(
            &format!("{p}.set"),
            "must be Tarot, Planet, Spectral, or a consumable type key",
        ));
    }
    if !(1..=20).contains(&c.cost) {
        return Err(field_err(&format!("{p}.cost"), "must be 1..20"));
    }
    c.placeholder.bg = normalise_hex(&c.placeholder.bg)
        .ok_or_else(|| field_err(&format!("{p}.placeholder.bg"), "must be RRGGBB"))?;
    c.placeholder.fg = normalise_hex(&c.placeholder.fg)
        .ok_or_else(|| field_err(&format!("{p}.placeholder.fg"), "must be RRGGBB"))?;
    if c.placeholder.glyph.chars().count() > 32 || has_control(&c.placeholder.glyph) {
        return Err(field_err(
            &format!("{p}.placeholder.glyph"),
            "must be at most 32 characters",
        ));
    }
    if c.select.min > 5 {
        return Err(field_err(&format!("{p}.select.min"), "must be 0..5"));
    }
    if c.select.max > 5 {
        return Err(field_err(&format!("{p}.select.max"), "must be 0..5"));
    }
    if c.select.min > c.select.max {
        return Err(field_err(
            &format!("{p}.select.min"),
            "must be <= select.max",
        ));
    }
    if c.actions.is_empty() {
        return Err(field_err(
            &format!("{p}.actions"),
            "add at least one action",
        ));
    }
    let select_max = c.select.max;
    for (ai, action) in c.actions.iter_mut().enumerate() {
        normalise_action(&p, ai, action, select_max, type_keys)?;
    }
    let needs_sel = c.actions.iter().any(Action::needs_selection);
    if needs_sel && c.select.min < 1 {
        return Err(field_err(
            &format!("{p}.select.min"),
            "must be at least 1 when an action uses the selection",
        ));
    }
    if c.description_auto {
        c.description = auto_consumable_description(c);
    }
    if c.description.len() > 200 {
        return Err(field_err(&format!("{p}.description"), "too many lines"));
    }
    for (li, line) in c.description.iter().enumerate() {
        if line.chars().count() > 400 || has_control(line) {
            return Err(field_err(
                &format!("{p}.description[{li}]"),
                "must be at most 400 characters",
            ));
        }
    }
    Ok(())
}

fn normalise_action(
    p: &str,
    ai: usize,
    action: &mut Action,
    select_max: u8,
    type_keys: &HashSet<String>,
) -> Result<()> {
    let ap = format!("{p}.actions[{ai}]");
    match action {
        Action::RankUp { amount } if !(1..=12).contains(amount) => {
            return Err(field_err(&format!("{ap}.amount"), "must be 1..12"));
        }
        Action::CopySelected { copies } if !(1..=5).contains(copies) => {
            return Err(field_err(&format!("{ap}.copies"), "must be 1..5"));
        }
        Action::Money { amount } => {
            if !amount.is_finite() || *amount < -50.0 || *amount > 100.0 {
                return Err(field_err(&format!("{ap}.amount"), "must be -50..100"));
            }
        }
        Action::DoubleMoney { max } if !(1..=100).contains(max) => {
            return Err(field_err(&format!("{ap}.max"), "must be 1..100"));
        }
        Action::LevelUpHand { levels, .. } if !(1..=10).contains(levels) => {
            return Err(field_err(&format!("{ap}.levels"), "must be 1..10"));
        }
        Action::Create { set, count } => {
            *set = set.trim().to_string();
            if !known_create_set(set, type_keys) {
                return Err(field_err(
                    &format!("{ap}.set"),
                    "must be Tarot, Planet, Spectral, Joker, or a consumable type key",
                ));
            }
            if !(1..=5).contains(count) {
                return Err(field_err(&format!("{ap}.count"), "must be 1..5"));
            }
        }
        Action::AddEdition {
            target: EditionTarget::Selected,
            ..
        } if select_max < 1 => {
            return Err(field_err(
                &format!("{ap}.target"),
                "selected needs select.max >= 1",
            ));
        }
        _ => {}
    }
    Ok(())
}

fn auto_description(j: &CustomJoker) -> Vec<String> {
    let mut lines = Vec::new();
    // `#1#` is always `G.GAME.probabilities.normal`. Each chance is `#2#`, `#3#`, ...
    let mut slot = 2u32;
    for rule in &j.rules {
        let effects = rule
            .effects
            .iter()
            .map(describe_effect)
            .collect::<Vec<_>>()
            .join(", ");
        let mut conds = Vec::new();
        for c in &rule.conditions {
            conds.push(describe_condition(c, &mut slot));
        }
        lines.push(effects);
        let phrase = trigger_phrase(rule.trigger);
        if conds.is_empty() {
            lines.push(phrase.to_string());
        } else {
            lines.push(format!("{phrase} if {}", conds.join(" and ")));
        }
    }
    // `#1#` is the probability. Chance odds take the next slots. Counters
    // follow, in chips, mult, xmult, dollars order.
    let mut slot = 2 + chance_count(j);
    for stat in Stat::each() {
        if joker_uses_stat(j, stat) {
            lines.push(currently_line(stat, slot));
            slot += 1;
        }
    }
    lines
}

fn chance_count(j: &CustomJoker) -> u32 {
    j.rules
        .iter()
        .flat_map(|r| &r.conditions)
        .filter(|c| matches!(c, Condition::Chance { .. }))
        .count() as u32
}

fn joker_uses_stat(j: &CustomJoker, stat: Stat) -> bool {
    j.rules
        .iter()
        .flat_map(|r| &r.effects)
        .any(|e| e.scale_stat() == Some(stat))
}

fn trigger_phrase(t: Trigger) -> &'static str {
    match t {
        Trigger::HandScored => "when a hand is scored",
        Trigger::CardScored => "when a card is scored",
        Trigger::CardHeld => "when a held card is scored",
        Trigger::RetriggerScored => "retrigger a scored card",
        Trigger::CardDiscarded => "when a card is discarded",
        Trigger::BlindSelected => "when a blind is selected",
        Trigger::EndOfRound => "at end of round",
        Trigger::BeforeScoring => "before the hand scores",
    }
}

fn describe_effect(e: &Effect) -> String {
    match e {
        Effect::Chips { amount } => {
            format!("{{C:chips}}{}{{}} Chips", signed_amount(*amount))
        }
        Effect::Mult { amount } => format!("{{C:mult}}{}{{}} Mult", signed_amount(*amount)),
        Effect::Xmult { amount } => {
            format!("{{X:mult,C:white}}X{}{{}} Mult", format_number(*amount))
        }
        Effect::Dollars { amount } => {
            format!("{{C:money}}{}{{}}", signed_dollars(*amount))
        }
        Effect::Repetitions { amount } => {
            let word = if *amount == 1 { "time" } else { "times" };
            format!("Retrigger {{C:attention}}{amount}{{}} {word}")
        }
        Effect::Grow { stat, amount } => match stat {
            Stat::Chips => format!(
                "This Joker gains {{C:chips}}{}{{}} Chips",
                signed_amount(*amount)
            ),
            Stat::Mult => format!(
                "This Joker gains {{C:mult}}{}{{}} Mult",
                signed_amount(*amount)
            ),
            Stat::Xmult => {
                let word = if *amount < 0.0 { "loses" } else { "gains" };
                format!(
                    "This Joker {word} {{X:mult,C:white}}X{}{{}} Mult",
                    format_number(amount.abs())
                )
            }
            Stat::Dollars => format!(
                "This Joker gains {{C:money}}{}{{}}",
                signed_dollars(*amount)
            ),
        },
        Effect::Reset { stat } => match stat {
            Stat::Chips => "Resets its {C:chips}Chips{}".into(),
            Stat::Mult => "Resets its {C:mult}Mult{}".into(),
            Stat::Xmult => "Resets its {X:mult,C:white}XMult{}".into(),
            Stat::Dollars => "Resets its {C:money}money{}".into(),
        },
        Effect::GiveStored { stat } => match stat {
            Stat::Chips => "Gives its {C:chips}Chips{}".into(),
            Stat::Mult => "Gives its {C:mult}Mult{}".into(),
            Stat::Xmult => "Gives its {X:mult,C:white}XMult{}".into(),
            Stat::Dollars => "Gives its {C:money}money{}".into(),
        },
    }
}

fn currently_line(stat: Stat, slot: u32) -> String {
    match stat {
        Stat::Chips => {
            format!("{{C:inactive}}(Currently {{C:chips}}+#{slot}#{{C:inactive}} Chips){{}}")
        }
        Stat::Mult => {
            format!("{{C:inactive}}(Currently {{C:mult}}+#{slot}#{{C:inactive}} Mult){{}}")
        }
        Stat::Xmult => {
            format!("{{C:inactive}}(Currently {{X:mult,C:white}}X#{slot}#{{C:inactive}} Mult){{}}")
        }
        Stat::Dollars => {
            format!("{{C:inactive}}(Currently {{C:money}}$#{slot}#{{C:inactive}}){{}}")
        }
    }
}

fn auto_consumable_description(c: &CustomConsumable) -> Vec<String> {
    c.actions.iter().map(|a| describe_action(c, a)).collect()
}

fn describe_action(c: &CustomConsumable, a: &Action) -> String {
    let n = c.select.max;
    match a {
        Action::Enhance { enhancement } => format!(
            "Enhances up to {{C:attention}}{n}{{}} selected cards to {{C:attention}}{}{{}}",
            enhancement.display_name(n != 1)
        ),
        Action::SetSuit { suit } => format!(
            "Converts up to {{C:attention}}{n}{{}} selected cards to {{C:attention}}{}{{}}",
            suit.as_str()
        ),
        Action::RankUp { amount } => format!(
            "Increases the rank of up to {{C:attention}}{n}{{}} selected cards by {{C:attention}}{amount}{{}}"
        ),
        Action::AddSeal { seal } => format!(
            "Adds a {{C:attention}}{} Seal{{}} to up to {{C:attention}}{n}{{}} selected cards",
            seal.as_str()
        ),
        Action::AddEdition { edition, target } => match target {
            EditionTarget::Selected => format!(
                "Adds {{C:attention}}{}{{}} to up to {{C:attention}}{n}{{}} selected cards",
                edition.display_name()
            ),
            EditionTarget::RandomJoker => format!(
                "Adds {{C:attention}}{}{{}} to a random Joker",
                edition.display_name()
            ),
        },
        Action::DestroySelected => {
            format!("Destroys up to {{C:attention}}{n}{{}} selected cards")
        }
        Action::CopySelected { copies } => format!(
            "Creates {{C:attention}}{copies}{{}} copies of up to {{C:attention}}{n}{{}} selected cards"
        ),
        Action::Money { amount } => {
            if *amount < 0.0 {
                format!("Loses {{C:money}}${}{{}}", format_number(-amount))
            } else {
                format!("Gives {{C:money}}${}{{}}", format_number(*amount))
            }
        }
        Action::DoubleMoney { max } => {
            format!("Doubles your money, up to {{C:money}}${max}{{}}")
        }
        Action::LevelUpHand { hand, levels } => {
            let name = match hand {
                LevelHand::MostPlayed(_) => "most played hand",
                LevelHand::Hand(h) => h.as_str(),
            };
            format!("Levels up {{C:attention}}{name}{{}} by {{C:attention}}{levels}{{}}")
        }
        Action::Create { set, count } => {
            if *count == 1 {
                format!("Creates a random {{C:attention}}{set}{{}}")
            } else {
                format!("Creates up to {{C:attention}}{count}{{}} random {{C:attention}}{set}{{}}")
            }
        }
    }
}

fn signed_amount(n: f64) -> String {
    if n < 0.0 {
        format!("-{}", format_number(-n))
    } else {
        format!("+{}", format_number(n))
    }
}

fn signed_dollars(n: f64) -> String {
    if n < 0.0 {
        format!("-${}", format_number(-n))
    } else {
        format!("+${}", format_number(n))
    }
}

fn describe_condition(c: &Condition, slot: &mut u32) -> String {
    match c {
        Condition::HandType { hand, mode } => {
            let how = match mode {
                HandMode::Is => "is",
                HandMode::Contains => "contains",
            };
            format!("played hand {how} a {{C:attention}}{}{{}}", hand.as_str())
        }
        Condition::CardSuit { suit } => {
            format!("card is {{C:attention}}{}{{}}", suit.as_str())
        }
        Condition::CardRank { ranks } => {
            let names = ranks
                .iter()
                .map(|r| rank_name(*r))
                .collect::<Vec<_>>()
                .join(", ");
            format!("rank is {{C:attention}}{names}{{}}")
        }
        Condition::CardFace => "card is a {C:attention}face{} card".into(),
        Condition::HandSize { op, n } => match op {
            SizeOp::Lte => format!("{n} or fewer cards played"),
            SizeOp::Gte => format!("{n} or more cards played"),
        },
        Condition::NoDiscardsLeft => "no discards left".into(),
        Condition::Chance { .. } => {
            let n = *slot;
            *slot += 1;
            format!("{{C:green}}#1# in #{n}#{{}} chance")
        }
    }
}

fn rank_name(r: u8) -> String {
    match r {
        11 => "J".into(),
        12 => "Q".into(),
        13 => "K".into(),
        14 => "A".into(),
        n => n.to_string(),
    }
}

// ---------------------------------------------------------------------------
// Lua
// ---------------------------------------------------------------------------

/// Quote `s` as a Lua `"..."` string. Every user string in generated Lua goes
/// through this, so quotes, backslashes, newlines and control characters cannot
/// break out of the literal. `]]` needs no special case inside quotes.
pub fn lua_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let n = c as u32;
                out.push_str(&format!("\\{n:03}"));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Plain decimal. Whole numbers have no `.0`. Never emits `nan` or `inf`.
fn format_number(n: f64) -> String {
    if !n.is_finite() || n == 0.0 {
        return "0".into();
    }
    let rounded = n.round();
    if (n - rounded).abs() < 1e-9 && rounded.abs() < 1e15 {
        return format!("{}", rounded as i64);
    }
    let mut s = format!("{n:.8}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s
    }
}

fn lua_amount(n: f64) -> String {
    let s = format_number(n);
    if s.starts_with('-') {
        format!("({s})")
    } else {
        s
    }
}

struct Buf {
    s: String,
}

impl Buf {
    fn line(&mut self, indent: usize, text: &str) {
        for _ in 0..indent {
            self.s.push_str("  ");
        }
        self.s.push_str(text);
        self.s.push('\n');
    }
}

struct Bucket {
    conditions: Vec<Condition>,
    /// 1-based `odds_N` index parallel to `conditions` (`None` when not a chance).
    odds: Vec<Option<usize>>,
    chips: f64,
    has_chips: bool,
    mult: f64,
    has_mult: bool,
    xmult: f64,
    has_xmult: bool,
    dollars: f64,
    has_dollars: bool,
    reps: u32,
    has_reps: bool,
    /// Grow / reset / give_stored in rule order. Not collapsed, so a grow
    /// that sits before a give is applied first.
    ops: Vec<ScaleOp>,
}

#[derive(Clone, Debug)]
enum ScaleOp {
    Grow(Stat, f64),
    Reset(Stat),
    Give(Stat),
}

impl Bucket {
    fn new(rule: &Rule, odds: &[Option<usize>]) -> Self {
        let mut b = Self {
            conditions: rule.conditions.clone(),
            odds: odds.to_vec(),
            chips: 0.0,
            has_chips: false,
            mult: 0.0,
            has_mult: false,
            xmult: 1.0,
            has_xmult: false,
            dollars: 0.0,
            has_dollars: false,
            reps: 0,
            has_reps: false,
            ops: Vec::new(),
        };
        b.absorb(rule);
        b
    }

    fn has_mutate(&self) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, ScaleOp::Grow(_, _) | ScaleOp::Reset(_)))
    }

    fn has_give(&self) -> bool {
        self.ops.iter().any(|op| matches!(op, ScaleOp::Give(_)))
    }

    fn absorb(&mut self, rule: &Rule) {
        for e in &rule.effects {
            match e {
                Effect::Chips { amount } => {
                    self.chips += amount;
                    self.has_chips = true;
                }
                Effect::Mult { amount } => {
                    self.mult += amount;
                    self.has_mult = true;
                }
                Effect::Xmult { amount } => {
                    if !self.has_xmult {
                        self.xmult = 1.0;
                        self.has_xmult = true;
                    }
                    self.xmult *= amount;
                }
                Effect::Dollars { amount } => {
                    self.dollars += amount;
                    self.has_dollars = true;
                }
                Effect::Repetitions { amount } => {
                    self.reps = self.reps.saturating_add(*amount);
                    self.has_reps = true;
                }
                Effect::Grow { stat, amount } => self.ops.push(ScaleOp::Grow(*stat, *amount)),
                Effect::Reset { stat } => self.ops.push(ScaleOp::Reset(*stat)),
                Effect::GiveStored { stat } => self.ops.push(ScaleOp::Give(*stat)),
            }
        }
    }
}

fn chance_table(j: &CustomJoker) -> (Vec<u32>, Vec<Vec<Option<usize>>>) {
    let mut values = Vec::new();
    let mut rows = Vec::new();
    for rule in &j.rules {
        let mut row = Vec::new();
        for c in &rule.conditions {
            if let Condition::Chance { one_in } = c {
                values.push(*one_in);
                row.push(Some(values.len()));
            } else {
                row.push(None);
            }
        }
        rows.push(row);
    }
    (values, rows)
}

fn merge_rules(j: &CustomJoker) -> Vec<(Trigger, Vec<Bucket>)> {
    let (_, rows) = chance_table(j);
    let mut groups: Vec<(Trigger, Vec<Bucket>)> = Vec::new();
    for (ri, rule) in j.rules.iter().enumerate() {
        if let Some((_, buckets)) = groups.iter_mut().find(|(t, _)| *t == rule.trigger) {
            if let Some(b) = buckets.iter_mut().find(|b| b.conditions == rule.conditions) {
                b.absorb(rule);
            } else {
                buckets.push(Bucket::new(rule, &rows[ri]));
            }
        } else {
            groups.push((rule.trigger, vec![Bucket::new(rule, &rows[ri])]));
        }
    }
    groups
}

fn cond_src(c: &Condition, odds: Option<usize>, seed_prefix: &str) -> String {
    match c {
        Condition::HandType { hand, mode } => match mode {
            HandMode::Is => format!("context.scoring_name == {}", lua_quote(hand.as_str())),
            HandMode::Contains => format!(
                "context.poker_hands and context.poker_hands[{}] and next(context.poker_hands[{}])",
                lua_quote(hand.as_str()),
                lua_quote(hand.as_str())
            ),
        },
        Condition::CardSuit { suit } => format!("c:is_suit({})", lua_quote(suit.as_str())),
        Condition::CardRank { ranks } => {
            let parts: Vec<String> = ranks.iter().map(|r| format!("c:get_id() == {r}")).collect();
            if parts.len() == 1 {
                parts[0].clone()
            } else {
                parts.join(" or ")
            }
        }
        Condition::CardFace => "c:is_face()".into(),
        Condition::HandSize { op, n } => {
            let op = match op {
                SizeOp::Lte => "<=",
                SizeOp::Gte => ">=",
            };
            format!("#context.full_hand {op} {n}")
        }
        Condition::NoDiscardsLeft => "G.GAME.current_round.discards_left == 0".into(),
        Condition::Chance { .. } => {
            let i = odds.unwrap_or(1);
            let seed = lua_quote(&format!("{seed_prefix}_{i}"));
            format!(
                "SMODS.pseudorandom_probability(card, {seed}, 1, card.ability.extra.odds_{i})"
            )
        }
    }
}

fn conds_src(b: &Bucket, seed_prefix: &str) -> String {
    b.conditions
        .iter()
        .zip(b.odds.iter())
        .map(|(c, odds)| format!("({})", cond_src(c, *odds, seed_prefix)))
        .collect::<Vec<_>>()
        .join(" and ")
}

fn context_test(t: Trigger) -> &'static str {
    match t {
        Trigger::HandScored => "context.joker_main",
        Trigger::CardScored => "context.individual and context.cardarea == G.play",
        Trigger::CardHeld => {
            "context.individual and context.cardarea == G.hand and not context.end_of_round"
        }
        Trigger::RetriggerScored => "context.repetition and context.cardarea == G.play",
        Trigger::CardDiscarded => "context.discard",
        Trigger::BlindSelected => "context.setting_blind",
        Trigger::BeforeScoring => "context.before",
        Trigger::EndOfRound => {
            "context.end_of_round and context.main_eval and not context.blueprint"
        }
    }
}

fn stat_colour(stat: Stat) -> &'static str {
    match stat {
        Stat::Chips => "G.C.CHIPS",
        Stat::Mult | Stat::Xmult => "G.C.MULT",
        Stat::Dollars => "G.C.MONEY",
    }
}

fn emit_under_conds(
    buf: &mut Buf,
    indent: usize,
    b: &Bucket,
    seed_prefix: &str,
    emit: impl FnOnce(&mut Buf, usize),
) {
    if b.conditions.is_empty() {
        emit(buf, indent);
    } else {
        buf.line(indent, &format!("if {} then", conds_src(b, seed_prefix)));
        emit(buf, indent + 1);
        buf.line(indent, "end");
    }
}

fn emit_mutate(buf: &mut Buf, indent: usize, b: &Bucket, j: &CustomJoker) {
    for op in &b.ops {
        match op {
            ScaleOp::Grow(stat, amount) => {
                let field = stat.extra_field();
                buf.line(
                    indent,
                    &format!(
                        "card.ability.extra.{field} = card.ability.extra.{field} + {}",
                        lua_amount(*amount)
                    ),
                );
                buf.line(indent, "ret.message = localize('k_upgrade_ex')");
                buf.line(indent, &format!("ret.colour = {}", stat_colour(*stat)));
            }
            ScaleOp::Reset(stat) => {
                let field = stat.extra_field();
                let start = j.stored.get(*stat).unwrap_or(0.0);
                buf.line(
                    indent,
                    &format!("card.ability.extra.{field} = {}", lua_amount(start)),
                );
                buf.line(indent, "ret.message = localize('k_reset')");
                buf.line(indent, &format!("ret.colour = {}", stat_colour(*stat)));
            }
            ScaleOp::Give(_) => {}
        }
    }
}

fn emit_give(buf: &mut Buf, indent: usize, b: &Bucket) {
    for op in &b.ops {
        let ScaleOp::Give(stat) = op else {
            continue;
        };
        let field = stat.extra_field();
        buf.line(indent, "do");
        buf.line(indent + 1, &format!("local v = card.ability.extra.{field}"));
        let (guard, apply) = match stat {
            Stat::Xmult => ("if v > 1 then", "ret.xmult = (ret.xmult or 1) * v"),
            Stat::Chips => ("if v ~= 0 then", "ret.chips = (ret.chips or 0) + v"),
            Stat::Mult => ("if v ~= 0 then", "ret.mult = (ret.mult or 0) + v"),
            Stat::Dollars => ("if v ~= 0 then", "ret.dollars = (ret.dollars or 0) + v"),
        };
        buf.line(indent + 1, guard);
        buf.line(indent + 2, apply);
        buf.line(indent + 1, "end");
        buf.line(indent, "end");
    }
}

fn emit_score_effects(buf: &mut Buf, indent: usize, b: &Bucket) {
    if b.has_chips {
        buf.line(
            indent,
            &format!("ret.chips = (ret.chips or 0) + {}", lua_amount(b.chips)),
        );
    }
    if b.has_mult {
        buf.line(
            indent,
            &format!("ret.mult = (ret.mult or 0) + {}", lua_amount(b.mult)),
        );
    }
    if b.has_xmult {
        buf.line(
            indent,
            &format!("ret.xmult = (ret.xmult or 1) * {}", lua_amount(b.xmult)),
        );
    }
    if b.has_dollars {
        buf.line(
            indent,
            &format!(
                "ret.dollars = (ret.dollars or 0) + {}",
                lua_amount(b.dollars)
            ),
        );
    }
}

fn emit_calculate(
    buf: &mut Buf,
    groups: &[(Trigger, Vec<Bucket>)],
    seed_prefix: &str,
    j: &CustomJoker,
) {
    buf.line(1, "calculate = function(self, card, context)");
    for (trigger, buckets) in groups {
        let mutate = buckets.iter().any(Bucket::has_mutate);
        if *trigger == Trigger::EndOfRound && !mutate {
            continue;
        }
        if *trigger != Trigger::EndOfRound && *trigger != Trigger::RetriggerScored && !mutate {
            let any_score = buckets
                .iter()
                .any(|b| b.has_chips || b.has_mult || b.has_xmult || b.has_dollars || b.has_give());
            if !any_score && buckets.iter().all(|b| !b.has_reps) {
                continue;
            }
        }
        buf.line(2, &format!("if {} then", context_test(*trigger)));
        let inner = if trigger.needs_card() { 4 } else { 3 };
        if trigger.needs_card() {
            buf.line(3, "local c = context.other_card");
            buf.line(3, "if c then");
        }
        if *trigger == Trigger::RetriggerScored {
            buf.line(inner, "local reps = 0");
            for b in buckets {
                emit_under_conds(buf, inner, b, seed_prefix, |buf, at| {
                    buf.line(at, &format!("reps = reps + {}", b.reps));
                });
            }
            buf.line(inner, "if reps > 0 then return { repetitions = reps } end");
        } else {
            buf.line(inner, "local ret = {}");
            if mutate {
                // end_of_round already requires `not context.blueprint`.
                let guard = *trigger != Trigger::EndOfRound;
                if guard {
                    buf.line(inner, "if not context.blueprint then");
                }
                let at = if guard { inner + 1 } else { inner };
                for b in buckets {
                    emit_under_conds(buf, at, b, seed_prefix, |buf, line| {
                        emit_mutate(buf, line, b, j);
                    });
                }
                if guard {
                    buf.line(inner, "end");
                }
            }
            if *trigger != Trigger::EndOfRound {
                for b in buckets {
                    emit_under_conds(buf, inner, b, seed_prefix, |buf, at| {
                        emit_score_effects(buf, at, b);
                        emit_give(buf, at, b);
                    });
                }
            }
            buf.line(inner, "if next(ret) then return ret end");
        }
        if trigger.needs_card() {
            buf.line(3, "end");
        }
        buf.line(2, "end");
    }
    buf.line(1, "end,");
}

fn bucket_pays(b: &Bucket) -> bool {
    b.has_dollars
        || b.ops
            .iter()
            .any(|op| matches!(op, ScaleOp::Give(Stat::Dollars)))
}

fn emit_dollar_bonus(buf: &mut Buf, buckets: &[Bucket], seed_prefix: &str) {
    buf.line(1, "calc_dollar_bonus = function(self, card)");
    buf.line(2, "local d = 0");
    for b in buckets {
        if !bucket_pays(b) {
            continue;
        }
        emit_under_conds(buf, 2, b, seed_prefix, |buf, at| {
            if b.has_dollars {
                buf.line(at, &format!("d = d + {}", lua_amount(b.dollars)));
            }
            for op in &b.ops {
                if matches!(op, ScaleOp::Give(Stat::Dollars)) {
                    buf.line(at, "do");
                    buf.line(at + 1, "local v = card.ability.extra.s_dollars");
                    buf.line(at + 1, "if v ~= 0 then");
                    buf.line(at + 2, "d = d + v");
                    buf.line(at + 1, "end");
                    buf.line(at, "end");
                }
            }
        });
    }
    // Positive payout matches the spec snippet. A zero total returns nothing.
    buf.line(2, "if d > 0 then return d end");
    buf.line(1, "end,");
}

fn emit_joker(buf: &mut Buf, m: &CreatorMod, j: &CustomJoker) {
    let atlas = format!("j_{}", j.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Joker {");
    buf.line(1, &format!("key = {},", lua_quote(&j.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&j.name)));
    buf.line(2, "text = {");
    if j.description.is_empty() {
        buf.line(3, "\"\",");
    } else {
        for line in &j.description {
            buf.line(3, &format!("{},", lua_quote(line)));
        }
    }
    buf.line(2, "},");
    buf.line(1, "},");
    buf.line(
        1,
        &format!("rarity = {},", rarity_lua(&m.prefix, &j.rarity)),
    );
    buf.line(1, &format!("cost = {},", j.cost));
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(
        1,
        &format!("blueprint_compat = {},", lua_bool(j.blueprint_compat)),
    );
    buf.line(
        1,
        &format!("eternal_compat = {},", lua_bool(j.eternal_compat)),
    );
    buf.line(
        1,
        &format!("perishable_compat = {},", lua_bool(j.perishable_compat)),
    );
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");

    let extra = extra_fields(j);
    if !extra.is_empty() {
        buf.line(
            1,
            &format!("config = {{ extra = {{ {} }} }},", extra.join(", ")),
        );
    }
    let vars = loc_var_exprs(j);
    if !vars.is_empty() {
        buf.line(1, "loc_vars = function(self, info_queue, card)");
        buf.line(2, &format!("return {{ vars = {{ {} }} }}", vars.join(", ")));
        buf.line(1, "end,");
    }

    let groups = merge_rules(j);
    let seed_prefix = format!("{}_{}", m.prefix, j.key);
    let has_calc = groups.iter().any(|(t, buckets)| {
        if *t == Trigger::EndOfRound {
            buckets.iter().any(Bucket::has_mutate)
        } else {
            true
        }
    });
    if has_calc {
        emit_calculate(buf, &groups, &seed_prefix, j);
    }
    if let Some((_, buckets)) = groups.iter().find(|(t, _)| *t == Trigger::EndOfRound)
        && buckets.iter().any(bucket_pays)
    {
        emit_dollar_bonus(buf, buckets, &seed_prefix);
    }
    buf.line(0, "}");
}

fn rarity_lua(prefix: &str, rarity: &JokerRarity) -> String {
    match rarity {
        JokerRarity::Vanilla(n) => n.to_string(),
        JokerRarity::Custom(key) => lua_quote(&format!("{prefix}_{key}")),
    }
}

fn extra_fields(j: &CustomJoker) -> Vec<String> {
    let (chances, _) = chance_table(j);
    let mut parts = Vec::new();
    for (i, n) in chances.iter().enumerate() {
        parts.push(format!("odds_{} = {n}", i + 1));
    }
    for stat in Stat::each() {
        if let Some(v) = j.stored.get(stat) {
            parts.push(format!("{} = {}", stat.extra_field(), lua_amount(v)));
        }
    }
    parts
}

fn loc_var_exprs(j: &CustomJoker) -> Vec<String> {
    let (chances, _) = chance_table(j);
    let mut rest = Vec::new();
    for i in 1..=chances.len() {
        rest.push(format!("card.ability.extra.odds_{i}"));
    }
    for stat in Stat::each() {
        if joker_uses_stat(j, stat) {
            rest.push(format!("card.ability.extra.{}", stat.extra_field()));
        }
    }
    if rest.is_empty() {
        return Vec::new();
    }
    let mut out = vec!["(G.GAME and G.GAME.probabilities.normal or 1)".to_string()];
    out.append(&mut rest);
    out
}

fn lua_bool(v: bool) -> &'static str {
    if v { "true" } else { "false" }
}

fn warnings_for(m: &CreatorMod) -> Vec<String> {
    let mut w = Vec::new();
    if m.jokers.is_empty() && m.consumables.is_empty() {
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

fn emit_rarity(buf: &mut Buf, r: &CustomRarity) {
    buf.line(0, "SMODS.Rarity {");
    buf.line(1, &format!("key = {},", lua_quote(&r.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&r.name)));
    buf.line(1, "},");
    buf.line(
        1,
        &format!("badge_colour = HEX({}),", lua_quote(&r.badge_colour)),
    );
    buf.line(1, &format!("default_weight = {},", format_number(r.weight)));
    buf.line(1, "pools = { [\"Joker\"] = true },");
    buf.line(0, "}");
}

fn emit_consumable_type(buf: &mut Buf, t: &CustomConsumableType) {
    buf.line(0, "SMODS.ConsumableType {");
    buf.line(1, &format!("key = {},", lua_quote(&t.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&t.name)));
    buf.line(
        2,
        &format!("collection = {},", lua_quote(&format!("{} Cards", t.name))),
    );
    buf.line(1, "},");
    buf.line(
        1,
        &format!("primary_colour = HEX({}),", lua_quote(&t.primary_colour)),
    );
    buf.line(
        1,
        &format!(
            "secondary_colour = HEX({}),",
            lua_quote(&t.secondary_colour)
        ),
    );
    buf.line(1, &format!("shop_rate = {},", format_number(t.shop_rate)));
    buf.line(0, "}");
}

fn emit_loc_text(buf: &mut Buf, name: &str, lines: &[String]) {
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(name)));
    buf.line(2, "text = {");
    if lines.is_empty() {
        buf.line(3, "\"\",");
    } else {
        for line in lines {
            buf.line(3, &format!("{},", lua_quote(line)));
        }
    }
    buf.line(2, "},");
    buf.line(1, "},");
}

fn consumable_needs_flip(c: &CustomConsumable) -> bool {
    c.actions.iter().any(Action::needs_selection)
}

fn emit_consumable(buf: &mut Buf, m: &CreatorMod, c: &CustomConsumable) {
    let atlas = format!("c_{}", c.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Consumable {");
    buf.line(1, &format!("key = {},", lua_quote(&c.key)));
    buf.line(1, &format!("set = {},", lua_quote(&c.set)));
    emit_loc_text(buf, &c.name, &c.description);
    buf.line(1, &format!("cost = {},", c.cost));
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");
    buf.line(1, "config = { extra = {} },");
    buf.line(1, "loc_vars = function(self, info_queue, card)");
    buf.line(2, "return { vars = {} }");
    buf.line(1, "end,");
    emit_can_use(buf, c);
    emit_use(buf, m, c);
    buf.line(0, "}");
}

fn emit_can_use(buf: &mut Buf, c: &CustomConsumable) {
    buf.line(1, "can_use = function(self, card)");
    if c.select.max > 0 {
        buf.line(
            2,
            "local n = (G.hand and G.hand.highlighted and #G.hand.highlighted) or 0",
        );
        buf.line(
            2,
            &format!(
                "if n < {} or n > {} then return false end",
                c.select.min, c.select.max
            ),
        );
    } else if c.actions.iter().any(|a| matches!(a, Action::Create { .. })) {
        let needs_joker = c
            .actions
            .iter()
            .any(|a| matches!(a, Action::Create { set, .. } if set == "Joker"));
        let needs_cons = c
            .actions
            .iter()
            .any(|a| matches!(a, Action::Create { set, .. } if set != "Joker"));
        if needs_joker {
            buf.line(
                2,
                "local jroom = (G.jokers and G.jokers.config and G.jokers.cards and (G.jokers.config.card_limit - #G.jokers.cards)) or 0",
            );
            buf.line(2, "if jroom < 1 then return false end");
        }
        if needs_cons {
            buf.line(
                2,
                "local croom = (G.consumeables and G.consumeables.config and G.consumeables.cards and (G.consumeables.config.card_limit - #G.consumeables.cards)) or 0",
            );
            // Like The Emperor: using a card from the consumable row frees its slot.
            buf.line(
                2,
                "if croom < 1 and not (card.area and card.area == G.consumeables) then return false end",
            );
        }
    }
    buf.line(2, "return true");
    buf.line(1, "end,");
}

fn emit_use(buf: &mut Buf, m: &CreatorMod, c: &CustomConsumable) {
    let seed = format!("{}_{}", m.prefix, c.key);
    buf.line(1, "use = function(self, card, area, copier)");
    buf.line(2, "local highlighted = {}");
    buf.line(2, "if G.hand and G.hand.highlighted then");
    buf.line(3, "for i = 1, #G.hand.highlighted do");
    buf.line(4, "highlighted[i] = G.hand.highlighted[i]");
    buf.line(3, "end");
    buf.line(2, "end");
    emit_event(buf, "0.2", |buf| {
        buf.line(4, "card:juice_up(0.3, 0.5)");
    });
    if consumable_needs_flip(c) {
        emit_event(buf, "0.15", |buf| {
            buf.line(4, "for i = 1, #highlighted do");
            buf.line(5, "local c = highlighted[i]");
            buf.line(5, "if c then");
            buf.line(6, "c:flip()");
            buf.line(6, "c:juice_up(0.3, 0.3)");
            buf.line(5, "end");
            buf.line(4, "end");
        });
    }
    emit_event(buf, "0.15", |buf| {
        for action in &c.actions {
            emit_action(buf, 4, action, &seed);
        }
    });
    if consumable_needs_flip(c) {
        emit_event(buf, "0.15", |buf| {
            buf.line(4, "for i = 1, #highlighted do");
            buf.line(5, "local c = highlighted[i]");
            buf.line(
                5,
                "if c and not c.destroyed and not c.shattered and not c.removed then",
            );
            buf.line(6, "c:flip()");
            buf.line(5, "end");
            buf.line(4, "end");
        });
        // Vanilla Tarots deselect the hand when they finish.
        emit_event(buf, "0.2", |buf| {
            buf.line(4, "if G.hand then G.hand:unhighlight_all() end");
        });
    }
    buf.line(1, "end,");
}

fn emit_event(buf: &mut Buf, delay: &str, body: impl FnOnce(&mut Buf)) {
    buf.line(2, "G.E_MANAGER:add_event(Event({");
    buf.line(3, "trigger = \"after\",");
    buf.line(3, &format!("delay = {delay},"));
    buf.line(3, "func = function()");
    body(buf);
    buf.line(4, "return true");
    buf.line(3, "end");
    buf.line(2, "}))");
}

fn emit_action(buf: &mut Buf, indent: usize, action: &Action, seed: &str) {
    match action {
        Action::Enhance { enhancement } => {
            emit_for_selected(buf, indent, |buf, at| {
                buf.line(
                    at,
                    &format!("c:set_ability(G.P_CENTERS.{})", enhancement.center_key()),
                );
            });
        }
        Action::SetSuit { suit } => {
            emit_for_selected(buf, indent, |buf, at| {
                buf.line(
                    at,
                    &format!("assert(SMODS.change_base(c, {}))", lua_quote(suit.as_str())),
                );
            });
        }
        Action::RankUp { amount } => {
            emit_for_selected(buf, indent, |buf, at| {
                buf.line(at, &format!("assert(SMODS.modify_rank(c, {amount}))"));
            });
        }
        Action::AddSeal { seal } => {
            emit_for_selected(buf, indent, |buf, at| {
                buf.line(
                    at,
                    &format!("c:set_seal({}, nil, true)", lua_quote(seal.as_str())),
                );
            });
        }
        Action::AddEdition { edition, target } => match target {
            EditionTarget::Selected => {
                emit_for_selected(buf, indent, |buf, at| {
                    buf.line(at, &format!("c:set_edition({}, true)", edition.lua_table()));
                });
            }
            EditionTarget::RandomJoker => {
                buf.line(indent, "do");
                // Like Wheel of Fortune: only jokers with no edition, so a
                // Negative joker is never overwritten (that loses a slot).
                buf.line(indent + 1, "local pool = {}");
                buf.line(indent + 1, "if G.jokers and G.jokers.cards then");
                buf.line(indent + 2, "for _, v in ipairs(G.jokers.cards) do");
                buf.line(indent + 3, "if not v.edition then pool[#pool + 1] = v end");
                buf.line(indent + 2, "end");
                buf.line(indent + 1, "end");
                buf.line(indent + 1, "if #pool > 0 then");
                buf.line(
                    indent + 2,
                    &format!(
                        "local j = pseudorandom_element(pool, pseudoseed({}))",
                        lua_quote(&format!("{seed}_edition"))
                    ),
                );
                buf.line(indent + 2, "if j then");
                buf.line(
                    indent + 3,
                    &format!("j:set_edition({}, true)", edition.lua_table()),
                );
                buf.line(indent + 3, "j:juice_up(0.3, 0.5)");
                buf.line(indent + 2, "end");
                buf.line(indent + 1, "end");
                buf.line(indent, "end");
            }
        },
        Action::DestroySelected => {
            buf.line(indent, "SMODS.destroy_cards(highlighted)");
        }
        Action::CopySelected { copies } => {
            buf.line(indent, &format!("for _copy = 1, {copies} do"));
            emit_for_selected(buf, indent + 1, |buf, at| {
                buf.line(at, "G.playing_card = (G.playing_card or 0) + 1");
                buf.line(at, "local copy = copy_card(c, nil, nil, G.playing_card)");
                buf.line(at, "if copy then");
                buf.line(at + 1, "copy:add_to_deck()");
                buf.line(at + 1, "if G.deck and G.deck.config then");
                buf.line(
                    at + 2,
                    "G.deck.config.card_limit = G.deck.config.card_limit + 1",
                );
                buf.line(at + 1, "end");
                buf.line(at + 1, "if G.playing_cards then");
                buf.line(at + 2, "G.playing_cards[#G.playing_cards + 1] = copy");
                buf.line(at + 1, "end");
                buf.line(at + 1, "if G.hand then");
                buf.line(at + 2, "G.hand:emplace(copy)");
                buf.line(at + 1, "end");
                buf.line(at + 1, "copy:start_materialize()");
                buf.line(at + 1, "playing_card_joker_effects({ copy })");
                buf.line(at, "end");
            });
            buf.line(indent, "end");
        }
        Action::Money { amount } => {
            buf.line(indent, &format!("ease_dollars({})", lua_amount(*amount)));
        }
        Action::DoubleMoney { max } => {
            buf.line(indent, "do");
            buf.line(indent + 1, "local have = (G.GAME and G.GAME.dollars) or 0");
            buf.line(indent + 1, "if have < 0 then have = 0 end");
            buf.line(
                indent + 1,
                &format!("if have > {max} then have = {max} end"),
            );
            buf.line(indent + 1, "ease_dollars(have)");
            buf.line(indent, "end");
        }
        Action::LevelUpHand { hand, levels } => match hand {
            LevelHand::Hand(h) => {
                emit_level_up(buf, indent, &lua_quote(h.as_str()), *levels);
            }
            LevelHand::MostPlayed(_) => {
                buf.line(indent, "do");
                buf.line(indent + 1, "local best, best_n = \"High Card\", -1");
                buf.line(indent + 1, "if G.GAME and G.GAME.hands then");
                buf.line(indent + 2, "for k, v in pairs(G.GAME.hands) do");
                buf.line(
                    indent + 3,
                    "if type(v) == \"table\" and type(v.played) == \"number\" and v.played > best_n then",
                );
                buf.line(indent + 4, "best = k");
                buf.line(indent + 4, "best_n = v.played");
                buf.line(indent + 3, "end");
                buf.line(indent + 2, "end");
                buf.line(indent + 1, "end");
                emit_level_up(buf, indent + 1, "best", *levels);
                buf.line(indent, "end");
            }
        },
        Action::Create { set, count } => {
            let area = if set == "Joker" {
                "G.jokers"
            } else {
                "G.consumeables"
            };
            buf.line(indent, "do");
            buf.line(indent + 1, &format!("local area = {area}"));
            buf.line(indent + 1, "local room = 0");
            buf.line(indent + 1, "if area and area.config and area.cards then");
            buf.line(indent + 2, "room = area.config.card_limit - #area.cards");
            buf.line(indent + 1, "end");
            buf.line(indent + 1, "if room < 0 then room = 0 end");
            buf.line(indent + 1, &format!("local n = math.min({count}, room)"));
            buf.line(indent + 1, "for _i = 1, n do");
            buf.line(
                indent + 2,
                &format!(
                    "SMODS.add_card({{ set = {}, area = area, key_append = {} }})",
                    lua_quote(set),
                    lua_quote(seed)
                ),
            );
            buf.line(indent + 1, "end");
            buf.line(indent, "end");
        }
    }
}

/// `level_up_hand` for `hand` (a Lua expression). Steamodded before
/// `1.0.0-beta-1221a` left the hand name blank and the chips/mult on screen
/// unless the caller wrapped it in `update_hand_text`, like vanilla planets.
fn emit_level_up(buf: &mut Buf, indent: usize, hand: &str, levels: u32) {
    buf.line(indent, "if SMODS.upgrade_poker_hands then");
    buf.line(indent + 1, &format!("level_up_hand(card, {hand}, nil, {levels})"));
    buf.line(indent, "else");
    buf.line(
        indent + 1,
        &format!(
            "update_hand_text({{ sound = \"button\", volume = 0.7, pitch = 0.8, delay = 0.3 }}, {{ handname = localize({hand}, \"poker_hands\"), chips = G.GAME.hands[{hand}].chips, mult = G.GAME.hands[{hand}].mult, level = G.GAME.hands[{hand}].level }})"
        ),
    );
    buf.line(indent + 1, &format!("level_up_hand(card, {hand}, nil, {levels})"));
    buf.line(
        indent + 1,
        "update_hand_text({ sound = \"button\", volume = 0.7, pitch = 1.1, delay = 0 }, { mult = 0, chips = 0, handname = \"\", level = \"\" })",
    );
    buf.line(indent, "end");
}

fn emit_for_selected(buf: &mut Buf, indent: usize, body: impl FnOnce(&mut Buf, usize)) {
    buf.line(indent, "for i = 1, #highlighted do");
    buf.line(indent + 1, "local c = highlighted[i]");
    buf.line(indent + 1, "if c then");
    body(buf, indent + 2);
    buf.line(indent + 1, "end");
    buf.line(indent, "end");
}

fn generate(m: &CreatorMod) -> Result<GeneratedMod> {
    let mut buf = Buf { s: String::new() };
    buf.line(0, "-- made with Balatro Mod Menu's joker creator");
    buf.line(0, "");
    let mut started = false;
    let mut sep = |buf: &mut Buf| {
        if started {
            buf.line(0, "");
        }
        started = true;
    };
    for r in &m.rarities {
        sep(&mut buf);
        emit_rarity(&mut buf, r);
    }
    for t in &m.consumable_types {
        sep(&mut buf);
        emit_consumable_type(&mut buf, t);
    }
    for j in &m.jokers {
        sep(&mut buf);
        emit_joker(&mut buf, m, j);
    }
    for c in &m.consumables {
        sep(&mut buf);
        emit_consumable(&mut buf, m, c);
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

fn is_png(bytes: &[u8]) -> bool {
    bytes.len() >= 24 && bytes.starts_with(PNG_SIG) && &bytes[12..16] == b"IHDR"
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
        let joker_idx = m.jokers.iter().position(|j| j.key == joker_key);
        let card_idx = m.consumables.iter().position(|c| c.key == joker_key);
        if joker_idx.is_none() && card_idx.is_none() {
            return Err(Error::msg(format!("no item with key {joker_key}")));
        }
        let b1 = decode_png_b64("png1x", png1x)?;
        let b2 = decode_png_b64("png2x", png2x)?;
        if let Some(i) = joker_idx {
            m.jokers[i].has_art = true;
        } else if let Some(i) = card_idx {
            m.consumables[i].has_art = true;
        }
        m.updated_at = now_unix();
        let art = self.art_dir(id);
        std::fs::create_dir_all(&art)?;
        crate::write_atomic(&art.join(format!("{joker_key}.png")), &b1)?;
        crate::write_atomic(&art.join(format!("{joker_key}@2x.png")), &b2)?;
        self.write_project(&m)?;
        Ok(())
    }

    pub fn get_art(&self, id: &str, joker_key: &str) -> Result<Option<String>> {
        let m = self.load(id)?;
        let known = m.jokers.iter().any(|j| j.key == joker_key)
            || m.consumables.iter().any(|c| c.key == joker_key);
        if !known {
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

    pub fn install(&self, id: &str, mods_dir: &Path) -> Result<InstallResult> {
        let m = self.load_normalised(id)?;
        let project = std::fs::read(self.project_path(id))?;
        let files = render_files(&m, &project, &self.art_dir(id))?;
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
        let files = render_files(&m, &project, &self.art_dir(id))?;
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
/// Jokers and consumables are paired separately so a new card doesn't take a
/// renamed joker's art.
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
    for j in &mut new.jokers {
        j.has_art = art_exists(art, &j.key);
    }
    for c in &mut new.consumables {
        c.has_art = art_exists(art, &c.key);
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

fn render_files(m: &CreatorMod, project: &[u8], art: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let generated = generate(m)?;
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
    Ok(files)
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
mod tests {
    use super::*;

    fn sample(id: &str) -> CreatorMod {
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
            created_at: 10,
            updated_at: 10,
        }
    }

    fn joker(key: &str, rules: Vec<Rule>) -> CustomJoker {
        CustomJoker {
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
            key: key.into(),
            name: "Mythic".into(),
            badge_colour: "8a2be2".into(),
            weight: 0.02,
        }
    }

    fn card_type(key: &str) -> CustomConsumableType {
        CustomConsumableType {
            key: key.into(),
            name: "Rune".into(),
            primary_colour: "aa00ff".into(),
            secondary_colour: "440066".into(),
            shop_rate: 4.0,
        }
    }

    fn card(key: &str, set: &str, select: (u8, u8), actions: Vec<Action>) -> CustomConsumable {
        CustomConsumable {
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
        assert_eq!(m.jokers[0].rarity, JokerRarity::Vanilla(1));
        assert_eq!(m.jokers[0].stored, Stored::default());
        let lua = build(&m).unwrap().main_lua;
        assert!(lua.contains("rarity = 1,"));
        assert!(!lua.contains("SMODS.Rarity"));
        assert!(!lua.contains("SMODS.Consumable"));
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
                        enhancement: Enhancement::Gold,
                    },
                    Action::SetSuit { suit: Suit::Hearts },
                    Action::RankUp { amount: 2 },
                    Action::AddSeal { seal: Seal::Gold },
                    Action::AddEdition {
                        edition: Edition::Foil,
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
                        edition: Edition::Holo,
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
            enhancement: Enhancement::Gold,
        }];
        must_err(
            &m,
            "consumables[0].select.min: must be at least 1 when an action uses the selection",
        );
        m.consumables[0].select = SelectRange { min: 0, max: 0 };
        m.consumables[0].actions = vec![Action::AddEdition {
            edition: Edition::Foil,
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
                    enhancement: Enhancement::Gold,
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
}
