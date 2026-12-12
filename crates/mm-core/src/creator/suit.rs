//! Custom suits (`SMODS.Suit`).
//!
//! Checked against Steamodded `main` on 2026-12-12 (`src/game_object.lua`):
//! `required_params` are `key`, `card_key`, `pos`, `ui_pos`. `lc_atlas` /
//! `hc_atlas` default to `cards_1` / `cards_2` and are prefixed with the mod
//! id (`prefix_config.atlas`). `lc_colour` / `hc_colour` may be hex strings;
//! `process_loc_text` runs them through `HEX`. `in_pool` is what
//! `SMODS.add_to_pool` calls (`src/utils.lua`). `lovely/playing_card.toml`
//! skips a suit when that returns false, then applies `initial_deck.suits`
//! as a whitelist of suit keys (`v.suit`). Challenge `yes_suits` is a
//! `card_key` map. `card_key` is prefixed unless `prefix_config.card_key`
//! is false. `create_default_deck_skin` builds a skin for any suit that is
//! not Hearts/Diamonds/Clubs/Spades, using this suit's atlases.
//!
//! Face sheets are generated here (one row, vanilla `rank.pos.x` columns
//! 2..Ace). The 18×18 icon is the uploaded art when `has_icon` is set, and
//! a generated mark otherwise. Emoji glyphs fall back to a shape plus a
//! letter; see `face.rs`.

use std::collections::HashSet;
use std::path::Path;

use super::face::{self, CardPaint, Mark};
use super::lua::{Buf, lua_quote};
use super::{
    CardSuit, CreatorMod, CustomSuit, PoolMode, Result, Suit, check_display_name, check_key,
    field_err, has_control, is_id, normalise_hex,
};

const VANILLA_RANKS: &[(&str, u8, bool)] = &[
    ("2", 2, false),
    ("3", 3, false),
    ("4", 4, false),
    ("5", 5, false),
    ("6", 6, false),
    ("7", 7, false),
    ("8", 8, false),
    ("9", 9, false),
    ("10", 10, false),
    ("J", 1, true),
    ("Q", 1, true),
    ("K", 1, true),
    ("A", 1, true),
];

pub(super) fn normalise_suit(
    i: usize,
    s: &mut CustomSuit,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("suits[{i}]");
    s.key = s.key.trim().to_string();
    s.name = s.name.trim().to_string();
    s.glyph = s.glyph.trim().to_string();
    check_key(&format!("{p}.key"), &s.key, seen)?;
    check_display_name(&format!("{p}.name"), &s.name)?;
    if s.glyph.is_empty() || s.glyph.chars().count() > 16 || has_control(&s.glyph) {
        return Err(field_err(&format!("{p}.glyph"), "must be 1..16 characters"));
    }
    s.lc_colour = normalise_hex(&s.lc_colour)
        .ok_or_else(|| field_err(&format!("{p}.lc_colour"), "must be RRGGBB"))?;
    s.hc_colour = normalise_hex(&s.hc_colour)
        .ok_or_else(|| field_err(&format!("{p}.hc_colour"), "must be RRGGBB"))?;
    Ok(())
}

pub(super) fn check_listed_suits(path: &str, suits: &[CardSuit], m: &CreatorMod) -> Result<()> {
    for (i, s) in suits.iter().enumerate() {
        if let CardSuit::Mod(key) = s
            && !m.suits.iter().any(|suit| suit.key == *key)
        {
            return Err(field_err(
                &format!("{path}[{i}]"),
                "must be a suit in this mod",
            ));
        }
    }
    Ok(())
}

pub(super) fn normalise_card_suits(path: &str, suits: &mut Vec<CardSuit>) -> Result<()> {
    if suits.is_empty() {
        return Err(field_err(path, "must not be empty"));
    }
    for s in suits.iter_mut() {
        if let CardSuit::Mod(key) = s {
            *key = key.trim().to_string();
            if let Some(v) = vanilla_suit_name(key) {
                *s = CardSuit::Vanilla(v);
                continue;
            }
            if !is_id(key) {
                return Err(field_err(
                    path,
                    "must be Spades, Hearts, Clubs, Diamonds, or a suit key",
                ));
            }
        }
    }
    let mut out = Vec::new();
    for s in suits.drain(..) {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    *suits = out;
    Ok(())
}

fn vanilla_suit_name(name: &str) -> Option<Suit> {
    match name.to_ascii_lowercase().as_str() {
        "spades" => Some(Suit::Spades),
        "hearts" => Some(Suit::Hearts),
        "clubs" => Some(Suit::Clubs),
        "diamonds" => Some(Suit::Diamonds),
        _ => None,
    }
}

pub(super) fn emit_suit(buf: &mut Buf, s: &CustomSuit) {
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&format!("{}_lc", s.key)),
            lua_quote(&format!("{}_lc.png", s.key))
        ),
    );
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&format!("{}_hc", s.key)),
            lua_quote(&format!("{}_hc.png", s.key))
        ),
    );
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 18, py = 18 }}",
            lua_quote(&format!("{}_ui", s.key)),
            lua_quote(&format!("{}_ui.png", s.key))
        ),
    );
    buf.line(0, "SMODS.Suit {");
    buf.line(1, &format!("key = {},", lua_quote(&s.key)));
    buf.line(1, &format!("card_key = {},", lua_quote(&s.key)));
    buf.line(1, "pos = { y = 0 },");
    buf.line(1, "ui_pos = { x = 0, y = 0 },");
    buf.line(
        1,
        &format!("lc_atlas = {},", lua_quote(&format!("{}_lc", s.key))),
    );
    buf.line(
        1,
        &format!("hc_atlas = {},", lua_quote(&format!("{}_hc", s.key))),
    );
    buf.line(
        1,
        &format!("lc_ui_atlas = {},", lua_quote(&format!("{}_ui", s.key))),
    );
    buf.line(
        1,
        &format!("hc_ui_atlas = {},", lua_quote(&format!("{}_ui", s.key))),
    );
    buf.line(1, &format!("lc_colour = {},", lua_quote(&s.lc_colour)));
    buf.line(1, &format!("hc_colour = {},", lua_quote(&s.hc_colour)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("singular = {},", lua_quote(&s.name)));
    buf.line(2, &format!("plural = {},", lua_quote(&s.name)));
    buf.line(1, "},");
    if s.in_pool == PoolMode::DeckOnly {
        emit_deck_only(buf, "suits", "yes_suits");
    }
    buf.line(0, "}");
}

pub(super) fn emit_deck_only(buf: &mut Buf, list_field: &str, yes_field: &str) {
    buf.line(1, "in_pool = function(self, args)");
    buf.line(
        2,
        "if not (args and args.initial_deck) then return true end",
    );
    buf.line(2, "local game = (G and G.GAME) or {}");
    buf.line(
        2,
        "local center = game.selected_back and game.selected_back.effect and game.selected_back.effect.center",
    );
    buf.line(2, "if not center then center = game.selected_back_key end");
    buf.line(2, "local deck = center and center.initial_deck");
    let capped = cap_field(list_field);
    buf.line(
        2,
        &format!("local list = deck and (deck.{list_field} or deck.{capped})"),
    );
    buf.line(2, "if list then");
    buf.line(3, "for i = 1, #list do");
    buf.line(4, "if list[i] == self.key then return true end");
    buf.line(3, "end");
    buf.line(2, "end");
    buf.line(2, "local function allows(ch)");
    buf.line(
        3,
        &format!(
            "return ch and ch.deck and ch.deck.{yes_field} and ch.deck.{yes_field}[self.card_key]"
        ),
    );
    buf.line(2, "end");
    buf.line(2, "if allows(game.challenge_tab) then return true end");
    buf.line(2, "if game.challenge and G.CHALLENGES then");
    buf.line(3, "for i = 1, #G.CHALLENGES do");
    buf.line(4, "local ch = G.CHALLENGES[i]");
    buf.line(
        4,
        "if ch.id == game.challenge and allows(ch) then return true end",
    );
    buf.line(3, "end");
    buf.line(2, "end");
    buf.line(2, "return false");
    buf.line(1, "end,");
}

fn cap_field(field: &str) -> String {
    let mut c = field.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

pub(super) fn suit_files(m: &CreatorMod, art: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    for s in &m.suits {
        let mark = face::mark_for_glyph(&s.glyph, &s.name);
        let lc = hex_rgb(&s.lc_colour);
        let hc = hex_rgb(&s.hc_colour);
        let lc_sheet = suit_sheet(&mark, lc, [244, 237, 228])?;
        let hc_sheet = suit_sheet(&mark, hc, [255, 255, 255])?;
        files.push((format!("assets/1x/{}_lc.png", s.key), lc_sheet.clone()));
        files.push((
            format!("assets/2x/{}_lc.png", s.key),
            face::scale_png(&lc_sheet, 2)?,
        ));
        files.push((format!("assets/1x/{}_hc.png", s.key), hc_sheet.clone()));
        files.push((
            format!("assets/2x/{}_hc.png", s.key),
            face::scale_png(&hc_sheet, 2)?,
        ));
        let (ui1, ui2) = icon_pair(art, &s.key, &mark, lc)?;
        files.push((format!("assets/1x/{}_ui.png", s.key), ui1));
        files.push((format!("assets/2x/{}_ui.png", s.key), ui2));
    }
    Ok(files)
}

fn suit_sheet(mark: &Mark, ink: [u8; 3], paper: [u8; 3]) -> Result<Vec<u8>> {
    let mut cards = Vec::new();
    for (label, pips, face) in VANILLA_RANKS {
        let paint = CardPaint {
            shorthand: label,
            mark: mark.clone(),
            ink,
            paper,
            pips: if *face { 1 } else { *pips },
        };
        cards.push(face::card_png(&paint)?);
    }
    face::hstack_pngs(&cards)
}

fn icon_pair(art: &Path, key: &str, mark: &Mark, ink: [u8; 3]) -> Result<(Vec<u8>, Vec<u8>)> {
    let p1 = art.join(format!("{key}.png"));
    let p2 = art.join(format!("{key}@2x.png"));
    if p1.is_file() && p2.is_file() {
        return Ok((std::fs::read(p1)?, std::fs::read(p2)?));
    }
    let ui1 = face::icon_png(mark, ink, 18, 18)?;
    let ui2 = face::scale_png(&ui1, 2)?;
    Ok((ui1, ui2))
}

fn hex_rgb(hex: &str) -> [u8; 3] {
    let n = u32::from_str_radix(hex, 16).unwrap_or(0);
    [
        ((n >> 16) & 0xff) as u8,
        ((n >> 8) & 0xff) as u8,
        (n & 0xff) as u8,
    ]
}

pub(super) fn suit_value_name(prefix: &str, s: &CardSuit) -> String {
    match s {
        CardSuit::Vanilla(v) => match v {
            Suit::Spades => "Spades",
            Suit::Hearts => "Hearts",
            Suit::Clubs => "Clubs",
            Suit::Diamonds => "Diamonds",
        }
        .to_string(),
        CardSuit::Mod(k) => format!("{prefix}_{k}"),
    }
}

pub(super) fn suit_challenge_key(prefix: &str, s: &CardSuit) -> String {
    match s {
        CardSuit::Vanilla(v) => super::suit_card_key(*v).to_string(),
        CardSuit::Mod(k) => format!("{prefix}_{k}"),
    }
}

pub(super) fn suit_label(s: &CardSuit) -> String {
    match s {
        CardSuit::Vanilla(v) => match v {
            Suit::Spades => "Spades",
            Suit::Hearts => "Hearts",
            Suit::Clubs => "Clubs",
            Suit::Diamonds => "Diamonds",
        }
        .to_string(),
        CardSuit::Mod(k) => k.clone(),
    }
}
