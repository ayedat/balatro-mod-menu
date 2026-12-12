//! Deck validation and `SMODS.Back` emission.
//!
//! `initial_deck.ranks` / `suits` match `lovely/playing_card.toml` (`v.value`,
//! `v.suit`). `config.jokers` is the list `lovely/back.toml` turns into cards.
//! Starting stats are written in `apply` onto `G.GAME.starting_params`.

use std::collections::HashSet;

use super::lua::{Buf, emit_loc_text, lua_quote};
use super::{
    CreatorMod, Deck, ItemRef, ItemSource, NameBook, RefClass, Result, Suit,
    book_enhancement_label, check_display_name, check_enhancement_pick, check_i64, check_item_ref,
    check_key, check_lines, check_placeholder, enhancement_center_key, full_item_key, lua_center,
    normalise_ranks, normalise_suits, rank_value_name, signed_delta, trim_enhancement_pick,
    trim_ref,
};

pub(super) fn normalise_deck(
    i: usize,
    d: &mut Deck,
    seen: &mut HashSet<String>,
    names: &NameBook,
) -> Result<()> {
    let p = format!("decks[{i}]");
    d.key = d.key.trim().to_string();
    d.name = d.name.trim().to_string();
    check_key(&format!("{p}.key"), &d.key, seen)?;
    check_display_name(&format!("{p}.name"), &d.name)?;
    check_placeholder(&format!("{p}.placeholder"), &mut d.placeholder)?;
    check_i64(&format!("{p}.start.dollars"), d.start.dollars, -10, 100)?;
    check_i64(&format!("{p}.start.hands"), d.start.hands, -3, 5)?;
    check_i64(&format!("{p}.start.discards"), d.start.discards, -3, 5)?;
    check_i64(&format!("{p}.start.hand_size"), d.start.hand_size, -3, 5)?;
    check_i64(
        &format!("{p}.start.joker_slots"),
        d.start.joker_slots,
        -2,
        5,
    )?;
    check_i64(
        &format!("{p}.start.consumable_slots"),
        d.start.consumable_slots,
        -2,
        5,
    )?;
    if let Some(suits) = d.start.suits.as_mut() {
        normalise_suits(&format!("{p}.start.suits"), suits)?;
    }
    if let Some(ranks) = d.start.ranks.as_mut() {
        normalise_ranks(&format!("{p}.start.ranks"), ranks)?;
    }
    for r in &mut d.start.jokers {
        trim_ref(r);
    }
    for r in &mut d.start.consumables {
        trim_ref(r);
    }
    for r in &mut d.start.vouchers {
        trim_ref(r);
    }
    if let Some(enh) = d.start.enhancement.as_mut() {
        trim_enhancement_pick(enh);
    }
    if d.description_auto {
        d.description = auto_description(d, names);
    }
    check_lines(&format!("{p}.description"), &d.description)?;
    Ok(())
}

pub(super) fn check_deck_refs(m: &CreatorMod) -> Result<()> {
    for (i, d) in m.decks.iter().enumerate() {
        let p = format!("decks[{i}].start");
        for (j, r) in d.start.jokers.iter().enumerate() {
            check_item_ref(&format!("{p}.jokers[{j}]"), RefClass::Joker, r, m)?;
        }
        for (j, r) in d.start.consumables.iter().enumerate() {
            check_item_ref(&format!("{p}.consumables[{j}]"), RefClass::Consumable, r, m)?;
        }
        for (j, r) in d.start.vouchers.iter().enumerate() {
            check_item_ref(&format!("{p}.vouchers[{j}]"), RefClass::Voucher, r, m)?;
        }
        if let Some(enh) = &d.start.enhancement {
            check_enhancement_pick(&format!("{p}.enhancement"), enh, m)?;
        }
    }
    Ok(())
}

fn auto_description(d: &Deck, names: &NameBook) -> Vec<String> {
    let s = &d.start;
    let mut lines = Vec::new();
    if s.dollars != 0 {
        let n = if s.dollars < 0 {
            format!("-${}", -s.dollars)
        } else {
            format!("+${}", s.dollars)
        };
        lines.push(format!("{{C:money}}{n}{{}}"));
    }
    if s.hands != 0 {
        let word = if s.hands.abs() == 1 { "hand" } else { "hands" };
        lines.push(format!("{{C:blue}}{}{{}} {word}", signed_delta(s.hands)));
    }
    if s.discards != 0 {
        let word = if s.discards.abs() == 1 {
            "discard"
        } else {
            "discards"
        };
        lines.push(format!("{{C:red}}{}{{}} {word}", signed_delta(s.discards)));
    }
    if s.hand_size != 0 {
        lines.push(format!(
            "{{C:attention}}{}{{}} hand size",
            signed_delta(s.hand_size)
        ));
    }
    if s.joker_slots != 0 {
        let word = if s.joker_slots.abs() == 1 {
            "Joker slot"
        } else {
            "Joker slots"
        };
        lines.push(format!(
            "{{C:attention}}{}{{}} {word}",
            signed_delta(s.joker_slots)
        ));
    }
    if s.consumable_slots != 0 {
        let word = if s.consumable_slots.abs() == 1 {
            "consumable slot"
        } else {
            "consumable slots"
        };
        lines.push(format!(
            "{{C:attention}}{}{{}} {word}",
            signed_delta(s.consumable_slots)
        ));
    }
    if let Some(suits) = &s.suits {
        let names = suits
            .iter()
            .map(|s| suit_name(*s))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!("Only {{C:attention}}{names}{{}}"));
    }
    if let Some(ranks) = &s.ranks {
        let names = ranks
            .iter()
            .map(|r| rank_value_name(*r))
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!("Only ranks {{C:attention}}{names}{{}}"));
    }
    if let Some(enh) = &s.enhancement {
        lines.push(format!(
            "All cards are {{C:attention}}{}{{}}",
            book_enhancement_label(names, enh, true)
        ));
    }
    if !s.jokers.is_empty() {
        lines.push(format!(
            "Start with {{C:attention}}{}{{}} Jokers",
            s.jokers.len()
        ));
    }
    if !s.consumables.is_empty() {
        lines.push(format!(
            "Start with {{C:attention}}{}{{}} consumables",
            s.consumables.len()
        ));
    }
    if !s.vouchers.is_empty() {
        lines.push(format!(
            "Start with {{C:attention}}{}{{}} Vouchers",
            s.vouchers.len()
        ));
    }
    if lines.is_empty() {
        lines.push("No starting changes".into());
    }
    lines
}

pub(super) fn emit_deck(buf: &mut Buf, m: &CreatorMod, d: &Deck) {
    let atlas = format!("b_{}", d.key);
    emit_atlas(buf, &atlas);
    buf.line(0, "");
    buf.line(0, "SMODS.Back {");
    buf.line(1, &format!("key = {},", lua_quote(&d.key)));
    // `Back:register` keeps an explicit name. Challenges look decks up by it.
    let internal = ItemRef {
        source: ItemSource::Mod,
        key: d.key.clone(),
    };
    buf.line(
        1,
        &format!(
            "name = {},",
            lua_quote(&full_item_key(&m.prefix, RefClass::Deck, &internal))
        ),
    );
    emit_loc_text(buf, &d.name, &d.description);
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");
    if !d.start.jokers.is_empty() {
        let keys = d
            .start
            .jokers
            .iter()
            .map(|r| lua_quote(&full_item_key(&m.prefix, RefClass::Joker, r)))
            .collect::<Vec<_>>()
            .join(", ");
        buf.line(1, &format!("config = {{ jokers = {{ {keys} }} }},"));
    }
    if d.start.suits.is_some() || d.start.ranks.is_some() {
        buf.line(1, "initial_deck = {");
        if let Some(suits) = &d.start.suits {
            let list = suits
                .iter()
                .map(|s| lua_quote(suit_name(*s)))
                .collect::<Vec<_>>()
                .join(", ");
            buf.line(2, &format!("suits = {{ {list} }},"));
        }
        if let Some(ranks) = &d.start.ranks {
            let list = ranks
                .iter()
                .map(|r| lua_quote(rank_value_name(*r)))
                .collect::<Vec<_>>()
                .join(", ");
            buf.line(2, &format!("ranks = {{ {list} }},"));
        }
        buf.line(1, "},");
    }
    if needs_apply(d) {
        emit_apply(buf, m, d);
    }
    buf.line(0, "}");
}

fn needs_apply(d: &Deck) -> bool {
    let s = &d.start;
    s.dollars != 0
        || s.hands != 0
        || s.discards != 0
        || s.hand_size != 0
        || s.joker_slots != 0
        || s.consumable_slots != 0
        || s.enhancement.is_some()
        || !s.consumables.is_empty()
        || !s.vouchers.is_empty()
}

fn emit_apply(buf: &mut Buf, m: &CreatorMod, d: &Deck) {
    let s = &d.start;
    buf.line(1, "apply = function(self, back)");
    let stats = [
        ("dollars", s.dollars),
        ("hands", s.hands),
        ("discards", s.discards),
        ("hand_size", s.hand_size),
        ("joker_slots", s.joker_slots),
        ("consumable_slots", s.consumable_slots),
    ];
    if stats.iter().any(|(_, n)| *n != 0) {
        buf.line(2, "if G.GAME and G.GAME.starting_params then");
        buf.line(3, "local p = G.GAME.starting_params");
        for (field, n) in stats {
            if n != 0 {
                buf.line(3, &format!("p.{field} = (p.{field} or 0) + {n}"));
            }
        }
        buf.line(2, "end");
    }
    for r in &s.vouchers {
        let key = lua_quote(&full_item_key(&m.prefix, RefClass::Voucher, r));
        buf.line(2, "do");
        buf.line(3, &format!("local key = {key}"));
        buf.line(3, "if G.GAME then");
        buf.line(4, "G.GAME.used_vouchers = G.GAME.used_vouchers or {}");
        buf.line(4, "G.GAME.used_vouchers[key] = true");
        buf.line(
            4,
            "if G.P_CENTERS and G.P_CENTERS[key] and Card.apply_to_run then",
        );
        buf.line(5, "Card.apply_to_run(nil, G.P_CENTERS[key])");
        buf.line(4, "end");
        buf.line(3, "end");
        buf.line(2, "end");
    }
    if !s.consumables.is_empty() || s.enhancement.is_some() {
        buf.line(2, "G.E_MANAGER:add_event(Event({");
        buf.line(3, "trigger = \"after\",");
        buf.line(3, "delay = 0.4,");
        buf.line(3, "func = function()");
        for r in &s.consumables {
            let key = lua_quote(&full_item_key(&m.prefix, RefClass::Consumable, r));
            let set = consumable_set(m, r);
            buf.line(
                4,
                &format!(
                    "SMODS.add_card({{ set = {}, area = G.consumeables, key = {key}, key_append = \"deck\" }})",
                    lua_quote(set)
                ),
            );
        }
        if let Some(enh) = &s.enhancement {
            emit_enhancement(buf, m, enh);
        }
        buf.line(4, "return true");
        buf.line(3, "end");
        buf.line(2, "}))");
    }
    buf.line(1, "end,");
}

fn consumable_set<'a>(m: &'a CreatorMod, r: &'a ItemRef) -> &'a str {
    if r.source == ItemSource::Mod
        && let Some(c) = m.consumables.iter().find(|c| c.key == r.key)
    {
        return c.set.as_str();
    }
    "Tarot"
}

fn emit_enhancement(buf: &mut Buf, m: &CreatorMod, enh: &super::EnhancementPick) {
    let center = lua_center(&enhancement_center_key(m, enh));
    buf.line(4, "if G.playing_cards then");
    buf.line(5, "for i = 1, #G.playing_cards do");
    buf.line(6, "local c = G.playing_cards[i]");
    buf.line(6, "if c then");
    buf.line(7, &format!("c:set_ability({center})"));
    buf.line(6, "end");
    buf.line(5, "end");
    buf.line(4, "end");
}

fn emit_atlas(buf: &mut Buf, atlas: &str) {
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
}

fn suit_name(s: Suit) -> &'static str {
    match s {
        Suit::Spades => "Spades",
        Suit::Hearts => "Hearts",
        Suit::Clubs => "Clubs",
        Suit::Diamonds => "Diamonds",
    }
}
