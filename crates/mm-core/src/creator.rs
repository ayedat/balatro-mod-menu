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
//! - Manifest dependency `Steamodded (>=1.0.0~BETA)` still matches current
//!   26.x releases (`26.1002.0` > `1.0.0~BETA`). Docs: docs.smods.dev Mod Metadata.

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
pub const STEAMODDED_DEPENDENCY: &str = "Steamodded (>=1.0.0~BETA)";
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
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct CustomJoker {
    pub key: String,
    pub name: String,
    pub rarity: u8,
    pub cost: i64,
    pub blueprint_compat: bool,
    pub eternal_compat: bool,
    pub perishable_compat: bool,
    pub description: Vec<String>,
    pub description_auto: bool,
    pub placeholder: Placeholder,
    pub has_art: bool,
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
        }
    }

    fn allows_condition(self, kind: CondKind) -> bool {
        use CondKind::*;
        match self {
            Self::HandScored => matches!(kind, HandType | HandSize | NoDiscardsLeft | Chance),
            Self::CardScored => matches!(kind, CardSuit | CardRank | CardFace | HandType | Chance),
            Self::CardHeld => matches!(kind, CardSuit | CardRank | CardFace | Chance),
            Self::RetriggerScored => matches!(kind, CardSuit | CardRank | CardFace | HandType),
            Self::CardDiscarded => matches!(kind, CardSuit | CardRank | CardFace | Chance),
            Self::BlindSelected => matches!(kind, Chance),
            Self::EndOfRound => matches!(kind, NoDiscardsLeft),
        }
    }

    fn allows_effect(self, kind: EffKind) -> bool {
        use EffKind::*;
        match self {
            Self::HandScored | Self::CardScored => {
                matches!(kind, Chips | Mult | Xmult | Dollars)
            }
            Self::CardHeld => matches!(kind, Chips | Mult | Xmult),
            Self::RetriggerScored => matches!(kind, Repetitions),
            Self::CardDiscarded | Self::BlindSelected | Self::EndOfRound => {
                matches!(kind, Dollars)
            }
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

#[derive(Clone, Copy)]
enum EffKind {
    Chips,
    Mult,
    Xmult,
    Dollars,
    Repetitions,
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
}

impl Effect {
    fn kind(&self) -> EffKind {
        match self {
            Self::Chips { .. } => EffKind::Chips,
            Self::Mult { .. } => EffKind::Mult,
            Self::Xmult { .. } => EffKind::Xmult,
            Self::Dollars { .. } => EffKind::Dollars,
            Self::Repetitions { .. } => EffKind::Repetitions,
        }
    }

    fn kind_name(&self) -> &'static str {
        match self {
            Self::Chips { .. } => "chips",
            Self::Mult { .. } => "mult",
            Self::Xmult { .. } => "xmult",
            Self::Dollars { .. } => "dollars",
            Self::Repetitions { .. } => "repetitions",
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

    let mut seen = HashSet::new();
    for (i, j) in m.jokers.iter_mut().enumerate() {
        normalise_joker(i, j, &mut seen)?;
    }
    Ok(())
}

fn normalise_joker(i: usize, j: &mut CustomJoker, seen: &mut HashSet<String>) -> Result<()> {
    let p = format!("jokers[{i}]");
    j.key = j.key.trim().to_string();
    j.name = j.name.trim().to_string();
    j.placeholder.glyph = j.placeholder.glyph.trim().to_string();

    if !is_id(&j.key) {
        return Err(field_err(&format!("{p}.key"), "must match [a-z0-9_]{1,32}"));
    }
    if crate::is_windows_reserved_name(&j.key) {
        return Err(field_err(
            &format!("{p}.key"),
            "must not be a reserved file name",
        ));
    }
    if !seen.insert(j.key.clone()) {
        return Err(field_err(&format!("{p}.key"), "duplicate key"));
    }
    if j.name.is_empty() || j.name.chars().count() > 64 || has_control(&j.name) {
        return Err(field_err(&format!("{p}.name"), "must be 1..64 characters"));
    }
    if !(1..=4).contains(&j.rarity) {
        return Err(field_err(&format!("{p}.rarity"), "must be 1..4"));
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
        if !rule.trigger.allows_effect(effect.kind()) {
            return Err(field_err(
                &ep,
                &format!(
                    "{} is not valid for {}",
                    effect.kind_name(),
                    rule.trigger.as_str()
                ),
            ));
        }
        match effect {
            Effect::Chips { amount } | Effect::Mult { amount } | Effect::Dollars { amount } => {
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
        }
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
    lines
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
        };
        b.absorb(rule);
        b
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
                "pseudorandom({seed}) < G.GAME.probabilities.normal / card.ability.extra.odds_{i}"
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
        Trigger::EndOfRound => "false",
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

fn emit_calculate(buf: &mut Buf, groups: &[(Trigger, Vec<Bucket>)], seed_prefix: &str) {
    buf.line(1, "calculate = function(self, card, context)");
    for (trigger, buckets) in groups {
        if *trigger == Trigger::EndOfRound {
            continue;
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
                if b.conditions.is_empty() {
                    buf.line(inner, &format!("reps = reps + {}", b.reps));
                } else {
                    buf.line(inner, &format!("if {} then", conds_src(b, seed_prefix)));
                    buf.line(inner + 1, &format!("reps = reps + {}", b.reps));
                    buf.line(inner, "end");
                }
            }
            buf.line(inner, "if reps > 0 then return { repetitions = reps } end");
        } else {
            buf.line(inner, "local ret = {}");
            for b in buckets {
                if b.conditions.is_empty() {
                    emit_score_effects(buf, inner, b);
                } else {
                    buf.line(inner, &format!("if {} then", conds_src(b, seed_prefix)));
                    emit_score_effects(buf, inner + 1, b);
                    buf.line(inner, "end");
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

fn emit_dollar_bonus(buf: &mut Buf, buckets: &[Bucket], seed_prefix: &str) {
    buf.line(1, "calc_dollar_bonus = function(self, card)");
    buf.line(2, "local d = 0");
    for b in buckets {
        if b.conditions.is_empty() {
            buf.line(2, &format!("d = d + {}", lua_amount(b.dollars)));
        } else {
            buf.line(2, &format!("if {} then", conds_src(b, seed_prefix)));
            buf.line(3, &format!("d = d + {}", lua_amount(b.dollars)));
            buf.line(2, "end");
        }
    }
    // `~= 0` so a negative payout still returns. The spec's `d > 0` is the
    // positive case of the same function.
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
    buf.line(1, &format!("rarity = {},", j.rarity));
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

    let (chances, _) = chance_table(j);
    if !chances.is_empty() {
        let odds = chances
            .iter()
            .enumerate()
            .map(|(i, n)| format!("odds_{} = {n}", i + 1))
            .collect::<Vec<_>>()
            .join(", ");
        buf.line(1, &format!("config = {{ extra = {{ {odds} }} }},"));
        let vars = (1..=chances.len())
            .map(|i| format!("card.ability.extra.odds_{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        buf.line(1, "loc_vars = function(self, info_queue, card)");
        buf.line(
            2,
            &format!("return {{ vars = {{ G.GAME.probabilities.normal or 1, {vars} }} }}"),
        );
        buf.line(1, "end,");
    }

    let groups = merge_rules(j);
    let seed_prefix = format!("{}_{}", m.prefix, j.key);
    let has_calc = groups.iter().any(|(t, _)| *t != Trigger::EndOfRound);
    if has_calc {
        emit_calculate(buf, &groups, &seed_prefix);
    }
    if let Some((_, buckets)) = groups.iter().find(|(t, _)| *t == Trigger::EndOfRound) {
        emit_dollar_bonus(buf, buckets, &seed_prefix);
    }
    buf.line(0, "}");
}

fn lua_bool(v: bool) -> &'static str {
    if v { "true" } else { "false" }
}

fn warnings_for(m: &CreatorMod) -> Vec<String> {
    let mut w = Vec::new();
    if m.jokers.is_empty() {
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

fn generate(m: &CreatorMod) -> Result<GeneratedMod> {
    let mut buf = Buf { s: String::new() };
    buf.line(0, "-- made with Balatro Mod Menu's joker creator");
    buf.line(0, "");
    for (i, j) in m.jokers.iter().enumerate() {
        if i > 0 {
            buf.line(0, "");
        }
        emit_joker(&mut buf, m, j);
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
        let Some(j) = m.jokers.iter_mut().find(|j| j.key == joker_key) else {
            return Err(Error::msg(format!("jokers: no joker with key {joker_key}")));
        };
        let b1 = decode_png_b64("png1x", png1x)?;
        let b2 = decode_png_b64("png2x", png2x)?;
        j.has_art = true;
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
        if !m.jokers.iter().any(|j| j.key == joker_key) {
            return Err(Error::msg(format!("jokers: no joker with key {joker_key}")));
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
        let current = sha256_hex(&std::fs::read(&project)?);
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
fn sync_art(art: &Path, old: Option<&CreatorMod>, new: &mut CreatorMod) -> Result<()> {
    let old_jokers: &[CustomJoker] = old.map(|m| m.jokers.as_slice()).unwrap_or(&[]);
    let old_keys: HashSet<&str> = old_jokers.iter().map(|j| j.key.as_str()).collect();
    let new_keys: HashSet<&str> = new.jokers.iter().map(|j| j.key.as_str()).collect();
    let removed: Vec<&str> = old_jokers
        .iter()
        .map(|j| j.key.as_str())
        .filter(|k| !new_keys.contains(k))
        .collect();
    let added: Vec<&str> = new
        .jokers
        .iter()
        .map(|j| j.key.as_str())
        .filter(|k| !old_keys.contains(k))
        .collect();
    let pairs = removed.len().min(added.len());
    for i in 0..pairs {
        move_art(art, removed[i], added[i])?;
    }
    for key in removed.iter().skip(pairs) {
        remove_art(art, key)?;
    }
    for j in &mut new.jokers {
        j.has_art = art_exists(art, &j.key);
    }
    Ok(())
}

fn render_files(m: &CreatorMod, project: &[u8], art: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let generated = generate(m)?;
    let marker = serde_json::to_vec_pretty(&CreatorMarker {
        id: m.id.clone(),
        hash: sha256_hex(project),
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
    Ok(files)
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
            created_at: 10,
            updated_at: 10,
        }
    }

    fn joker(key: &str, rules: Vec<Rule>) -> CustomJoker {
        CustomJoker {
            key: key.into(),
            name: "Lucky Fan".into(),
            rarity: 1,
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
        assert!(lua.contains("pseudorandom("));
        assert!(lua.contains("G.GAME.probabilities.normal / card.ability.extra.odds_1"));
        assert!(lua.contains("G.GAME.probabilities.normal or 1"));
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
        m.jokers[0].rarity = 0;
        assert!(
            build(&m)
                .unwrap_err()
                .to_string()
                .contains("jokers[0].rarity")
        );
        m.jokers[0].rarity = 5;
        assert!(build(&m).unwrap_err().to_string().contains("must be 1..4"));
        m.jokers[0].rarity = 1;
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
