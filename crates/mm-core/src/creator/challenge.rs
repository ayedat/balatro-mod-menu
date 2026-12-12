//! Challenge validation and `SMODS.Challenge` emission.
//!
//! Rules are only the ones whose `value` defaults to true in
//! `lovely/challenge.toml` (see the module docs on `creator`). Rules that need
//! a number, a hand, or a seed are rejected: this spec's rule is `{ id }` only.
//! `consumeables` is the game's spelling. `deck.yes_ranks` / `yes_suits` are
//! card-key maps. Edition strings have no `e_` prefix.

use std::collections::HashSet;

use super::lua::{Buf, lua_quote};
use super::{
    Challenge, ChallengeJoker, CreatorMod, ItemRef, ItemSource, RefClass, Result,
    check_display_name, check_item_ref, check_key, field_err, full_item_key,
    rank::normalise_card_ranks, suit::normalise_card_suits, trim_ref, vanilla_deck_name,
};

const BOOL_RULES: &[&str] = &[
    "all_eternal",
    "chips_dollar_cap",
    "debuff_played_cards",
    "flipped_cards",
    "inflation",
    "no_extra_hand_money",
    "no_interest",
    "no_reward",
    "no_shop_jokers",
];

pub(super) fn normalise_challenge(
    i: usize,
    c: &mut Challenge,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("challenges[{i}]");
    c.key = c.key.trim().to_string();
    c.name = c.name.trim().to_string();
    check_key(&format!("{p}.key"), &c.key, seen)?;
    check_display_name(&format!("{p}.name"), &c.name)?;
    trim_ref(&mut c.deck);
    for (j, rule) in c.rules.iter_mut().enumerate() {
        rule.id = rule.id.trim().to_string();
        if !BOOL_RULES.contains(&rule.id.as_str()) {
            return Err(field_err(
                &format!("{p}.rules[{j}].id"),
                "must be a supported challenge rule",
            ));
        }
    }
    if let Some(suits) = c.suits.as_mut() {
        normalise_card_suits(&format!("{p}.suits"), suits)?;
    }
    if let Some(ranks) = c.ranks.as_mut() {
        normalise_card_ranks(&format!("{p}.ranks"), ranks)?;
    }
    for j in &mut c.jokers {
        trim_ref(&mut j.item);
    }
    for r in &mut c.consumables {
        trim_ref(r);
    }
    for r in &mut c.vouchers {
        trim_ref(r);
    }
    for r in &mut c.banned.jokers {
        trim_ref(r);
    }
    for r in &mut c.banned.consumables {
        trim_ref(r);
    }
    for r in &mut c.banned.vouchers {
        trim_ref(r);
    }
    for r in &mut c.banned.tags {
        trim_ref(r);
    }
    for r in &mut c.banned.blinds {
        trim_ref(r);
    }
    Ok(())
}

pub(super) fn check_challenge_refs(m: &CreatorMod) -> Result<()> {
    for (i, c) in m.challenges.iter().enumerate() {
        let p = format!("challenges[{i}]");
        check_item_ref(&format!("{p}.deck"), RefClass::Deck, &c.deck, m)?;
        for (j, row) in c.jokers.iter().enumerate() {
            check_item_ref(
                &format!("{p}.jokers[{j}].item"),
                RefClass::Joker,
                &row.item,
                m,
            )?;
        }
        check_list(&p, "consumables", &c.consumables, RefClass::Consumable, m)?;
        check_list(&p, "vouchers", &c.vouchers, RefClass::Voucher, m)?;
        check_list(
            &format!("{p}.banned"),
            "jokers",
            &c.banned.jokers,
            RefClass::Joker,
            m,
        )?;
        check_list(
            &format!("{p}.banned"),
            "consumables",
            &c.banned.consumables,
            RefClass::Consumable,
            m,
        )?;
        check_list(
            &format!("{p}.banned"),
            "vouchers",
            &c.banned.vouchers,
            RefClass::Voucher,
            m,
        )?;
        check_list(
            &format!("{p}.banned"),
            "tags",
            &c.banned.tags,
            RefClass::Tag,
            m,
        )?;
        check_list(
            &format!("{p}.banned"),
            "blinds",
            &c.banned.blinds,
            RefClass::Blind,
            m,
        )?;
    }
    Ok(())
}

fn check_list(
    parent: &str,
    field: &str,
    refs: &[ItemRef],
    class: RefClass,
    m: &CreatorMod,
) -> Result<()> {
    for (j, r) in refs.iter().enumerate() {
        check_item_ref(&format!("{parent}.{field}[{j}]"), class, r, m)?;
    }
    Ok(())
}

pub(super) fn emit_challenge(buf: &mut Buf, m: &CreatorMod, c: &Challenge) {
    buf.line(0, "SMODS.Challenge {");
    buf.line(1, &format!("key = {},", lua_quote(&c.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&c.name)));
    buf.line(1, "},");
    // The harness has no class metatable, so the default unlocked function
    // would not be found. Emit it on the object.
    buf.line(1, "unlocked = function(self) return true end,");
    emit_rules(buf, c);
    emit_jokers(buf, m, &c.jokers);
    emit_id_list(buf, m, "consumeables", &c.consumables, RefClass::Consumable);
    emit_id_list(buf, m, "vouchers", &c.vouchers, RefClass::Voucher);
    emit_restrictions(buf, m, c);
    emit_deck(buf, m, c);
    buf.line(0, "}");
}

fn emit_rules(buf: &mut Buf, c: &Challenge) {
    let mods = &c.modifiers;
    let any_mod = mods.dollars.is_some()
        || mods.hands.is_some()
        || mods.discards.is_some()
        || mods.hand_size.is_some()
        || mods.joker_slots.is_some()
        || mods.consumable_slots.is_some()
        || mods.reroll_cost.is_some();
    if c.rules.is_empty() && !any_mod {
        return;
    }
    buf.line(1, "rules = {");
    if !c.rules.is_empty() {
        buf.line(2, "custom = {");
        for rule in &c.rules {
            buf.line(3, &format!("{{ id = {} }},", lua_quote(&rule.id)));
        }
        buf.line(2, "},");
    }
    if any_mod {
        buf.line(2, "modifiers = {");
        emit_mod(buf, "dollars", mods.dollars);
        emit_mod(buf, "hands", mods.hands);
        emit_mod(buf, "discards", mods.discards);
        emit_mod(buf, "hand_size", mods.hand_size);
        emit_mod(buf, "joker_slots", mods.joker_slots);
        emit_mod(buf, "consumable_slots", mods.consumable_slots);
        emit_mod(buf, "reroll_cost", mods.reroll_cost);
        buf.line(2, "},");
    }
    buf.line(1, "},");
}

fn emit_mod(buf: &mut Buf, id: &str, value: Option<i64>) {
    if let Some(n) = value {
        buf.line(3, &format!("{{ id = {}, value = {n} }},", lua_quote(id)));
    }
}

fn emit_jokers(buf: &mut Buf, m: &CreatorMod, jokers: &[ChallengeJoker]) {
    if jokers.is_empty() {
        return;
    }
    buf.line(1, "jokers = {");
    for j in jokers {
        let id = lua_quote(&full_item_key(&m.prefix, RefClass::Joker, &j.item));
        let eternal = if j.eternal { "true" } else { "false" };
        if let Some(ed) = j.edition {
            buf.line(
                2,
                &format!(
                    "{{ id = {id}, eternal = {eternal}, edition = {} }},",
                    lua_quote(ed.as_str())
                ),
            );
        } else {
            buf.line(2, &format!("{{ id = {id}, eternal = {eternal} }},"));
        }
    }
    buf.line(1, "},");
}

fn emit_id_list(buf: &mut Buf, m: &CreatorMod, field: &str, refs: &[ItemRef], class: RefClass) {
    if refs.is_empty() {
        return;
    }
    buf.line(1, &format!("{field} = {{"));
    for r in refs {
        let id = lua_quote(&full_item_key(&m.prefix, class, r));
        buf.line(2, &format!("{{ id = {id} }},"));
    }
    buf.line(1, "},");
}

fn emit_restrictions(buf: &mut Buf, m: &CreatorMod, c: &Challenge) {
    let b = &c.banned;
    if b.jokers.is_empty()
        && b.consumables.is_empty()
        && b.vouchers.is_empty()
        && b.tags.is_empty()
        && b.blinds.is_empty()
    {
        return;
    }
    buf.line(1, "restrictions = {");
    let mut cards = Vec::new();
    cards.extend(b.jokers.iter().map(|r| (RefClass::Joker, r)));
    cards.extend(b.consumables.iter().map(|r| (RefClass::Consumable, r)));
    cards.extend(b.vouchers.iter().map(|r| (RefClass::Voucher, r)));
    if !cards.is_empty() {
        buf.line(2, "banned_cards = {");
        for (class, r) in &cards {
            let id = lua_quote(&full_item_key(&m.prefix, *class, r));
            buf.line(3, &format!("{{ id = {id} }},"));
        }
        buf.line(2, "},");
    }
    if !b.tags.is_empty() {
        buf.line(2, "banned_tags = {");
        for r in &b.tags {
            let id = lua_quote(&full_item_key(&m.prefix, RefClass::Tag, r));
            buf.line(3, &format!("{{ id = {id} }},"));
        }
        buf.line(2, "},");
    }
    if !b.blinds.is_empty() {
        buf.line(2, "banned_other = {");
        for r in &b.blinds {
            let id = lua_quote(&full_item_key(&m.prefix, RefClass::Blind, r));
            buf.line(3, &format!("{{ id = {id}, type = \"blind\" }},"));
        }
        buf.line(2, "},");
    }
    buf.line(1, "},");
}

fn emit_deck(buf: &mut Buf, m: &CreatorMod, c: &Challenge) {
    buf.line(1, "deck = {");
    let ty = match c.deck.source {
        ItemSource::Vanilla => vanilla_deck_name(&c.deck.key)
            .unwrap_or("Red Deck")
            .to_string(),
        ItemSource::Mod => full_item_key(&m.prefix, RefClass::Deck, &c.deck),
    };
    buf.line(2, &format!("type = {},", lua_quote(&ty)));
    if let Some(suits) = &c.suits {
        buf.line(2, "yes_suits = {");
        for s in suits {
            buf.line(
                3,
                &format!(
                    "[{}] = true,",
                    lua_quote(&super::suit::suit_challenge_key(&m.prefix, s))
                ),
            );
        }
        buf.line(2, "},");
    }
    if let Some(ranks) = &c.ranks {
        buf.line(2, "yes_ranks = {");
        for r in ranks {
            buf.line(
                3,
                &format!(
                    "[{}] = true,",
                    lua_quote(&super::rank::rank_challenge_key(&m.prefix, r))
                ),
            );
        }
        buf.line(2, "},");
    }
    buf.line(1, "},");
}
