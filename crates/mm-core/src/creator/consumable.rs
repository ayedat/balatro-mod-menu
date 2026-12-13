//! Consumable validation, auto descriptions, and `SMODS.Consumable` emission.

use std::collections::HashSet;

use super::lua::{Buf, emit_loc_text, format_number, lua_amount, lua_quote};
use super::{
    Action, CreatorMod, CustomConsumable, EditionTarget, LevelHand, NameBook, Result,
    book_edition_label, book_enhancement_label, book_seal_label, check_display_name,
    check_edition_pick, check_enhancement_pick, check_key, check_seal_pick, edition_set_arg,
    enhancement_center_key, field_err, has_control, lua_center, normalise_hex, seal_set_arg,
    trim_edition_pick, trim_enhancement_pick, trim_seal_pick,
};

const VANILLA_SETS: [&str; 3] = ["Tarot", "Planet", "Spectral"];
const CREATE_SETS: [&str; 4] = ["Tarot", "Planet", "Spectral", "Joker"];

fn known_set(set: &str, type_keys: &HashSet<String>) -> bool {
    VANILLA_SETS.contains(&set) || type_keys.contains(set)
}

pub(super) fn known_create_set(set: &str, type_keys: &HashSet<String>) -> bool {
    CREATE_SETS.contains(&set) || type_keys.contains(set)
}

pub(super) fn normalise_consumable(
    i: usize,
    c: &mut CustomConsumable,
    seen: &mut HashSet<String>,
    type_keys: &HashSet<String>,
    names: &NameBook,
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
        c.description = auto_consumable_description(c, names);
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
        Action::Enhance { enhancement } => trim_enhancement_pick(enhancement),
        Action::AddSeal { seal } => trim_seal_pick(seal),
        Action::AddEdition { edition, .. } => trim_edition_pick(edition),
        _ => {}
    }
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

fn auto_consumable_description(c: &CustomConsumable, names: &NameBook) -> Vec<String> {
    c.actions
        .iter()
        .map(|a| describe_action(c, a, names))
        .collect()
}

pub(super) fn check_consumable_refs(m: &CreatorMod) -> Result<()> {
    for (i, c) in m.consumables.iter().enumerate() {
        for (ai, action) in c.actions.iter().enumerate() {
            let p = format!("consumables[{i}].actions[{ai}]");
            match action {
                Action::Enhance { enhancement } => {
                    check_enhancement_pick(&format!("{p}.enhancement"), enhancement, m)?;
                }
                Action::AddSeal { seal } => {
                    check_seal_pick(&format!("{p}.seal"), seal, m)?;
                }
                Action::AddEdition { edition, .. } => {
                    check_edition_pick(&format!("{p}.edition"), edition, m)?;
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn describe_action(c: &CustomConsumable, a: &Action, names: &NameBook) -> String {
    let n = c.select.max;
    match a {
        Action::Enhance { enhancement } => format!(
            "Enhances up to {{C:attention}}{n}{{}} selected cards to {{C:attention}}{}{{}}",
            book_enhancement_label(names, enhancement, n != 1)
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
            book_seal_label(names, seal)
        ),
        Action::AddEdition { edition, target } => match target {
            EditionTarget::Selected => format!(
                "Adds {{C:attention}}{}{{}} to up to {{C:attention}}{n}{{}} selected cards",
                book_edition_label(names, edition)
            ),
            EditionTarget::RandomJoker => format!(
                "Adds {{C:attention}}{}{{}} to a random Joker",
                book_edition_label(names, edition)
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

fn consumable_needs_flip(c: &CustomConsumable) -> bool {
    c.actions.iter().any(Action::needs_selection)
}

pub(super) fn emit_consumable(buf: &mut Buf, m: &CreatorMod, c: &CustomConsumable) {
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
            emit_action(buf, 4, m, action, &seed);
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

fn emit_action(buf: &mut Buf, indent: usize, m: &CreatorMod, action: &Action, seed: &str) {
    match action {
        Action::Enhance { enhancement } => {
            let center = lua_center(&enhancement_center_key(m, enhancement));
            emit_for_selected(buf, indent, |buf, at| {
                buf.line(at, &format!("c:set_ability({center})"));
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
            let arg = seal_set_arg(m, seal);
            emit_for_selected(buf, indent, |buf, at| {
                buf.line(at, &format!("c:set_seal({arg}, nil, true)"));
            });
        }
        Action::AddEdition { edition, target } => match target {
            EditionTarget::Selected => {
                let arg = edition_set_arg(m, edition);
                emit_for_selected(buf, indent, |buf, at| {
                    buf.line(at, &format!("c:set_edition({arg}, true)"));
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
                let arg = edition_set_arg(m, edition);
                buf.line(indent + 3, &format!("j:set_edition({arg}, true)"));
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
