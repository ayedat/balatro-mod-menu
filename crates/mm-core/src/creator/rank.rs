//! Custom ranks (`SMODS.Rank`) and the straight chain.
//!
//! Checked against Steamodded `main` on 2026-12-12 (`src/game_object.lua`):
//! `required_params` are `key`, `pos`, `nominal`. `next` is the list of rank
//! keys a straight can step to (`inject` also fills `prev`). Vanilla keys are
//! `"2"`..`"10"`, `"Jack"`, `"Queen"`, `"King"`, `"Ace"`; Ace's `next` is
//! `"2"` and `straight_edge` is true. `face` marks face cards. `shorthand`
//! defaults to `key`. `card_key` is mod-prefixed. `suit_map` forces the card
//! onto this rank's `lc_atlas` / `hc_atlas` (also prefixed) at `pos.y` equal
//! to the map value; suits missing from the map use the suit atlas at
//! `rank.pos.x`, which would be wrong for an inserted rank, so every vanilla
//! suit and every suit in this mod is listed.
//!
//! `after` splices this rank into that chain: the previous rank's `next`
//! becomes this rank, and this rank's `next` is what used to follow. Vanilla
//! ranks are updated with `SMODS.Rank:take_ownership` (it copies fields onto
//! the existing object). Several ranks that share an `after` are chained in
//! definition order.
//!
//! Faces are generated, one row per suit. Emoji glyphs fall back to a shape
//! plus a letter; see `face.rs`.

use std::collections::HashSet;

use super::face::{self, CardPaint};
use super::lua::{Buf, lua_bool, lua_quote};
use super::suit::emit_deck_only;
use super::{
    CardRank, CreatorMod, CustomRank, PoolMode, Result, check_display_name, check_i64, check_key,
    field_err, has_control, is_id, rank_value_name,
};

const VANILLA_SUITS: &[&str] = &["Hearts", "Clubs", "Diamonds", "Spades"];

/// Ink for generated faces of the four vanilla suits. Typed by hand as
/// approximate low-contrast / high-contrast colours, not sampled from the game.
fn vanilla_ink(suit: &str, hc: bool) -> [u8; 3] {
    match (suit, hc) {
        ("Hearts", _) => [0xFE, 0x5F, 0x55],
        ("Diamonds", false) => [0xFE, 0x5F, 0x55],
        ("Diamonds", true) => [0xF0, 0x6B, 0x3F],
        ("Spades", false) => [0x37, 0x42, 0x44],
        ("Spades", true) => [0x3C, 0x43, 0x68],
        ("Clubs", false) => [0x37, 0x42, 0x44],
        ("Clubs", true) => [0x1F, 0x6F, 0xB5],
        _ => [0x22, 0x22, 0x22],
    }
}

pub(super) fn normalise_rank(
    i: usize,
    r: &mut CustomRank,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("ranks[{i}]");
    r.key = r.key.trim().to_string();
    r.name = r.name.trim().to_string();
    r.shorthand = r.shorthand.trim().to_string();
    check_key(&format!("{p}.key"), &r.key, seen)?;
    check_display_name(&format!("{p}.name"), &r.name)?;
    if r.shorthand.is_empty() || r.shorthand.chars().count() > 4 || has_control(&r.shorthand) {
        return Err(field_err(
            &format!("{p}.shorthand"),
            "must be 1..4 characters",
        ));
    }
    check_i64(&format!("{p}.nominal"), r.nominal, 0, 50)?;
    normalise_after(&format!("{p}.after"), &mut r.after)?;
    if let CardRank::Mod(k) = &r.after
        && k == &r.key
    {
        return Err(field_err(&format!("{p}.after"), "cycle"));
    }
    Ok(())
}

pub(super) fn check_rank_graph(m: &CreatorMod) -> Result<()> {
    for (i, r) in m.ranks.iter().enumerate() {
        let path = format!("ranks[{i}].after");
        if let CardRank::Mod(k) = &r.after
            && !m.ranks.iter().any(|o| o.key == *k)
        {
            return Err(field_err(&path, "must be 2..14 or a rank in this mod"));
        }
        if let Err(start) = walk_after(m, &r.key) {
            return Err(field_err(&format!("ranks[{start}].after"), "cycle"));
        }
    }
    Ok(())
}

fn walk_after(m: &CreatorMod, start_key: &str) -> std::result::Result<(), usize> {
    let mut guard = HashSet::new();
    guard.insert(start_key.to_string());
    let Some(start) = m.ranks.iter().position(|r| r.key == start_key) else {
        return Ok(());
    };
    let mut cursor = m.ranks[start].after.clone();
    loop {
        match cursor {
            CardRank::Vanilla(_) => return Ok(()),
            CardRank::Mod(k) => {
                if !guard.insert(k.clone()) {
                    return Err(start);
                }
                let Some(other) = m.ranks.iter().find(|r| r.key == k) else {
                    return Ok(());
                };
                cursor = other.after.clone();
            }
        }
    }
}

pub(super) fn check_listed_ranks(path: &str, ranks: &[CardRank], m: &CreatorMod) -> Result<()> {
    for (i, r) in ranks.iter().enumerate() {
        if let CardRank::Mod(key) = r
            && !m.ranks.iter().any(|rank| rank.key == *key)
        {
            return Err(field_err(
                &format!("{path}[{i}]"),
                "must be a rank in this mod",
            ));
        }
    }
    Ok(())
}

pub(super) fn normalise_card_ranks(path: &str, ranks: &mut Vec<CardRank>) -> Result<()> {
    if ranks.is_empty() {
        return Err(field_err(path, "must not be empty"));
    }
    for r in ranks.iter_mut() {
        normalise_after(path, r)?;
    }
    let mut vanilla = Vec::new();
    let mut mods = Vec::new();
    for r in ranks.drain(..) {
        match r {
            CardRank::Vanilla(n) => {
                if !vanilla.contains(&n) {
                    vanilla.push(n);
                }
            }
            CardRank::Mod(k) => {
                let item = CardRank::Mod(k);
                if !mods.contains(&item) {
                    mods.push(item);
                }
            }
        }
    }
    vanilla.sort_unstable();
    ranks.extend(vanilla.into_iter().map(CardRank::Vanilla));
    ranks.extend(mods);
    Ok(())
}

fn normalise_after(path: &str, rank: &mut CardRank) -> Result<()> {
    match rank {
        CardRank::Vanilla(n) => {
            if !(2..=14).contains(n) {
                return Err(field_err(path, "must be 2..14 or a rank key"));
            }
        }
        CardRank::Mod(k) => {
            *k = k.trim().to_string();
            if let Ok(n) = k.parse::<u8>()
                && (2..=14).contains(&n)
            {
                *rank = CardRank::Vanilla(n);
                return Ok(());
            }
            if !is_id(k) {
                return Err(field_err(path, "must be 2..14 or a rank key"));
            }
        }
    }
    Ok(())
}

pub(super) fn emit_ranks(buf: &mut Buf, m: &CreatorMod) {
    let mut next_of: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut owners: Vec<(u8, String)> = Vec::new();
    for n in 2u8..=14 {
        let chain = chain_from(m, &CardRank::Vanilla(n));
        if chain.is_empty() {
            continue;
        }
        let succ = vanilla_next(n);
        for (i, r) in chain.iter().enumerate() {
            let next = chain
                .get(i + 1)
                .map(|c| prefixed(&m.prefix, &c.key))
                .unwrap_or_else(|| succ.to_string());
            next_of.insert(r.key.clone(), next);
        }
        owners.push((n, prefixed(&m.prefix, &chain[0].key)));
    }
    for r in &m.ranks {
        let next = next_of.get(&r.key).map(String::as_str).unwrap_or("2");
        emit_one(buf, m, r, next);
    }
    for (n, next) in owners {
        let key = rank_value_name(n);
        buf.line(
            0,
            &format!("SMODS.Rank:take_ownership({}, {{", lua_quote(key)),
        );
        buf.line(1, &format!("next = {{ {} }},", lua_quote(&next)));
        buf.line(0, "})");
    }
}

fn chain_from<'a>(m: &'a CreatorMod, after: &CardRank) -> Vec<&'a CustomRank> {
    let mut out = Vec::new();
    for r in &m.ranks {
        if &r.after == after {
            out.push(r);
            out.extend(chain_from(m, &CardRank::Mod(r.key.clone())));
        }
    }
    out
}

fn vanilla_next(n: u8) -> &'static str {
    match n {
        2 => "3",
        3 => "4",
        4 => "5",
        5 => "6",
        6 => "7",
        7 => "8",
        8 => "9",
        9 => "10",
        10 => "Jack",
        11 => "Queen",
        12 => "King",
        13 => "Ace",
        _ => "2",
    }
}

fn prefixed(prefix: &str, key: &str) -> String {
    format!("{prefix}_{key}")
}

fn emit_one(buf: &mut Buf, m: &CreatorMod, r: &CustomRank, next: &str) {
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&format!("{}_lc", r.key)),
            lua_quote(&format!("{}_lc.png", r.key))
        ),
    );
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&format!("{}_hc", r.key)),
            lua_quote(&format!("{}_hc.png", r.key))
        ),
    );
    buf.line(0, "SMODS.Rank {");
    buf.line(1, &format!("key = {},", lua_quote(&r.key)));
    buf.line(1, &format!("card_key = {},", lua_quote(&r.key)));
    buf.line(1, &format!("shorthand = {},", lua_quote(&r.shorthand)));
    buf.line(1, "pos = { x = 0 },");
    buf.line(1, &format!("nominal = {},", r.nominal));
    if r.face {
        buf.line(1, "face = true,");
        buf.line(1, "face_nominal = 0.05,");
    }
    buf.line(
        1,
        &format!("straight_edge = {},", lua_bool(r.straight_edge)),
    );
    buf.line(1, &format!("next = {{ {} }},", lua_quote(next)));
    buf.line(
        1,
        &format!("lc_atlas = {},", lua_quote(&format!("{}_lc", r.key))),
    );
    buf.line(
        1,
        &format!("hc_atlas = {},", lua_quote(&format!("{}_hc", r.key))),
    );
    buf.line(1, "suit_map = {");
    for (i, name) in VANILLA_SUITS.iter().enumerate() {
        buf.line(2, &format!("{name} = {i},"));
    }
    for (i, s) in m.suits.iter().enumerate() {
        let y = VANILLA_SUITS.len() + i;
        buf.line(
            2,
            &format!("[{}] = {y},", lua_quote(&prefixed(&m.prefix, &s.key))),
        );
    }
    buf.line(1, "},");
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&r.name)));
    buf.line(1, "},");
    if r.in_pool == PoolMode::DeckOnly {
        emit_deck_only(buf, "ranks", "yes_ranks");
    }
    buf.line(0, "}");
}

pub(super) fn rank_files(m: &CreatorMod) -> Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    for r in &m.ranks {
        let lc = rank_sheet(m, r, false)?;
        let hc = rank_sheet(m, r, true)?;
        files.push((format!("assets/1x/{}_lc.png", r.key), lc.clone()));
        files.push((
            format!("assets/2x/{}_lc.png", r.key),
            face::scale_png(&lc, 2)?,
        ));
        files.push((format!("assets/1x/{}_hc.png", r.key), hc.clone()));
        files.push((
            format!("assets/2x/{}_hc.png", r.key),
            face::scale_png(&hc, 2)?,
        ));
    }
    Ok(files)
}

fn rank_sheet(m: &CreatorMod, r: &CustomRank, hc: bool) -> Result<Vec<u8>> {
    let pips = if r.face {
        1
    } else {
        r.nominal.clamp(1, 10) as u8
    };
    let paper = if hc { [255, 255, 255] } else { [244, 237, 228] };
    let mut rows = Vec::new();
    for name in VANILLA_SUITS {
        let paint = CardPaint {
            shorthand: &r.shorthand,
            mark: face::vanilla_mark(name),
            ink: vanilla_ink(name, hc),
            paper,
            pips,
        };
        rows.push(face::card_png(&paint)?);
    }
    for s in &m.suits {
        let ink = hex_rgb(if hc { &s.hc_colour } else { &s.lc_colour });
        let paint = CardPaint {
            shorthand: &r.shorthand,
            mark: face::mark_for_glyph(&s.glyph, &s.name),
            ink,
            paper,
            pips,
        };
        rows.push(face::card_png(&paint)?);
    }
    face::vstack_pngs(&rows)
}

fn hex_rgb(hex: &str) -> [u8; 3] {
    let n = u32::from_str_radix(hex, 16).unwrap_or(0);
    [
        ((n >> 16) & 0xff) as u8,
        ((n >> 8) & 0xff) as u8,
        (n & 0xff) as u8,
    ]
}

pub(super) fn rank_value_key(prefix: &str, r: &CardRank) -> String {
    match r {
        CardRank::Vanilla(n) => rank_value_name(*n).to_string(),
        CardRank::Mod(k) => format!("{prefix}_{k}"),
    }
}

pub(super) fn rank_challenge_key(prefix: &str, r: &CardRank) -> String {
    match r {
        CardRank::Vanilla(n) => super::rank_card_key(*n).to_string(),
        CardRank::Mod(k) => format!("{prefix}_{k}"),
    }
}

pub(super) fn rank_label(r: &CardRank) -> String {
    match r {
        CardRank::Vanilla(n) => rank_value_name(*n).to_string(),
        CardRank::Mod(k) => k.clone(),
    }
}
