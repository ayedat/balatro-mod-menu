//! Boss blind validation and `SMODS.Blind` emission.
//!
//! `boss.min` / `boss.max` / `boss.showdown` are what `SMODS.create_blind_pool`
//! reads. The atlas is one 34×34 frame repeated into `frames = 21` with
//! `atlas_table = "ANIMATION_ATLAS"`. Card debuffs use `recalc_debuff`. Hand
//! limits use `debuff_hand`. `halve_base` uses `modify_hand`. Hand size uses
//! `G.hand:change_size` from `set_blind`, reverted in `disable` and `defeat`.

use std::collections::HashSet;

use super::lua::{Buf, emit_loc_text, lua_bool, lua_quote};
use super::{
    Blind, BlindDebuff, HandLimit, Result, check_display_name, check_i64, check_key, check_lines,
    check_placeholder, field_err, normalise_hex, normalise_ranks,
};

pub(super) fn normalise_blind(i: usize, b: &mut Blind, seen: &mut HashSet<String>) -> Result<()> {
    let p = format!("blinds[{i}]");
    b.key = b.key.trim().to_string();
    b.name = b.name.trim().to_string();
    check_key(&format!("{p}.key"), &b.key, seen)?;
    check_display_name(&format!("{p}.name"), &b.name)?;
    check_placeholder(&format!("{p}.placeholder"), &mut b.placeholder)?;
    check_i64(&format!("{p}.chips_mult"), b.chips_mult, 1, 10)?;
    check_i64(&format!("{p}.dollars"), b.dollars, 0, 20)?;
    check_i64(&format!("{p}.boss.min_ante"), b.boss.min_ante, 1, 100)?;
    if let Some(max) = b.boss.max_ante {
        check_i64(&format!("{p}.boss.max_ante"), max, 1, 100)?;
        if max < b.boss.min_ante {
            return Err(field_err(
                &format!("{p}.boss.max_ante"),
                "must be >= min_ante",
            ));
        }
    }
    if b.colour.trim().is_empty() {
        b.colour = "4C6EF5".into();
    }
    b.colour = normalise_hex(&b.colour)
        .ok_or_else(|| field_err(&format!("{p}.colour"), "must be RRGGBB"))?;
    for (j, d) in b.debuffs.iter_mut().enumerate() {
        let dp = format!("{p}.debuffs[{j}]");
        match d {
            BlindDebuff::Ranks { ranks } => normalise_ranks(&format!("{dp}.ranks"), ranks)?,
            BlindDebuff::HandTypes { hands, .. } => {
                if hands.is_empty() {
                    return Err(field_err(&format!("{dp}.hands"), "must not be empty"));
                }
                let mut seen_hands = Vec::new();
                for hand in hands.drain(..) {
                    if !seen_hands.contains(&hand) {
                        seen_hands.push(hand);
                    }
                }
                *hands = seen_hands;
            }
            BlindDebuff::MaxCards { n } | BlindDebuff::MinCards { n } => {
                if !(1..=5).contains(n) {
                    return Err(field_err(&format!("{dp}.n"), "must be 1..5"));
                }
            }
            BlindDebuff::HandSize { delta } => {
                check_i64(&format!("{dp}.delta"), *delta, -3, -1)?;
            }
            BlindDebuff::LoseDollarsPerCard { amount } => {
                check_i64(&format!("{dp}.amount"), *amount, 1, 20)?;
            }
            BlindDebuff::Suit { .. } | BlindDebuff::Face | BlindDebuff::HalveBase => {}
        }
    }
    if b.description_auto {
        b.description = auto_description(b);
    }
    check_lines(&format!("{p}.description"), &b.description)?;
    Ok(())
}

fn auto_description(b: &Blind) -> Vec<String> {
    let mut lines = Vec::new();
    if b.boss.showdown {
        lines.push("Showdown boss".into());
    }
    if b.chips_mult != 2 {
        lines.push(format!("{{C:chips}}{}x{{}} chip requirement", b.chips_mult));
    }
    for d in &b.debuffs {
        match d {
            BlindDebuff::Suit { suit } => {
                lines.push(format!(
                    "All {{C:attention}}{}{{}} cards are debuffed",
                    suit.as_str()
                ));
            }
            BlindDebuff::Face => {
                lines.push("All {{C:attention}}face{{}} cards are debuffed".into())
            }
            BlindDebuff::Ranks { ranks } => {
                lines.push(format!(
                    "{{C:attention}}{}{{}} ranks are debuffed",
                    ranks.len()
                ));
            }
            BlindDebuff::HandTypes { mode, .. } => match mode {
                HandLimit::Banned => lines.push("Some hands do not score".into()),
                HandLimit::Only => lines.push("Only some hands score".into()),
            },
            BlindDebuff::MaxCards { n } => {
                lines.push(format!(
                    "Hands over {{C:attention}}{n}{{}} cards do not score"
                ));
            }
            BlindDebuff::MinCards { n } => {
                lines.push(format!(
                    "Hands under {{C:attention}}{n}{{}} cards do not score"
                ));
            }
            BlindDebuff::HandSize { delta } => {
                lines.push(format!("{{C:attention}}{delta}{{}} hand size"));
            }
            BlindDebuff::LoseDollarsPerCard { amount } => {
                lines.push(format!("Lose {{C:money}}${amount}{{}} per card played"));
            }
            BlindDebuff::HalveBase => lines.push("Halves base chips and mult".into()),
        }
    }
    if lines.is_empty() {
        lines.push(format!("Score {{C:chips}}{}x{{}} the base", b.chips_mult));
    }
    lines
}

pub(super) fn emit_blind(buf: &mut Buf, b: &Blind) {
    let atlas = format!("bl_{}", b.key);
    buf.line(0, "SMODS.Atlas {");
    buf.line(1, &format!("key = {},", lua_quote(&atlas)));
    buf.line(
        1,
        &format!("path = {},", lua_quote(&format!("{atlas}.png"))),
    );
    buf.line(1, "px = 34,");
    buf.line(1, "py = 34,");
    buf.line(1, "atlas_table = \"ANIMATION_ATLAS\",");
    buf.line(1, "frames = 21,");
    buf.line(0, "}");
    buf.line(0, "");
    buf.line(0, "SMODS.Blind {");
    buf.line(1, &format!("key = {},", lua_quote(&b.key)));
    emit_loc_text(buf, &b.name, &b.description);
    buf.line(1, &format!("dollars = {},", b.dollars));
    buf.line(1, &format!("mult = {},", b.chips_mult));
    buf.line(1, &format!("boss_colour = HEX({}),", lua_quote(&b.colour)));
    buf.line(1, "boss = {");
    buf.line(2, &format!("min = {},", b.boss.min_ante));
    if let Some(max) = b.boss.max_ante {
        buf.line(2, &format!("max = {max},"));
    }
    buf.line(2, &format!("showdown = {},", lua_bool(b.boss.showdown)));
    buf.line(1, "},");
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");
    emit_card_debuff(buf, b);
    emit_hand_debuff(buf, b);
    emit_hand_size(buf, b);
    emit_lose_dollars(buf, b);
    if b.debuffs
        .iter()
        .any(|d| matches!(d, BlindDebuff::HalveBase))
    {
        buf.line(
            1,
            "modify_hand = function(self, cards, poker_hands, text, mult, hand_chips)",
        );
        buf.line(2, "return mult / 2, hand_chips / 2, true");
        buf.line(1, "end,");
    }
    buf.line(0, "}");
}

fn emit_card_debuff(buf: &mut Buf, b: &Blind) {
    let exprs: Vec<String> = b
        .debuffs
        .iter()
        .filter_map(|d| match d {
            BlindDebuff::Suit { suit } => {
                Some(format!("card:is_suit({})", lua_quote(suit.as_str())))
            }
            BlindDebuff::Face => Some("card:is_face()".into()),
            BlindDebuff::Ranks { ranks } => {
                let parts: Vec<String> = ranks.iter().map(|r| format!("id == {r}")).collect();
                Some(format!("({})", parts.join(" or ")))
            }
            _ => None,
        })
        .collect();
    if exprs.is_empty() {
        return;
    }
    let needs_id = b
        .debuffs
        .iter()
        .any(|d| matches!(d, BlindDebuff::Ranks { .. }));
    buf.line(1, "recalc_debuff = function(self, card, from_blind)");
    buf.line(2, "if not card then return false end");
    if needs_id {
        buf.line(2, "local id = (card.get_id and card:get_id()) or 0");
    }
    for expr in exprs {
        buf.line(2, &format!("if {expr} then return true end"));
    }
    buf.line(2, "return false");
    buf.line(1, "end,");
}

fn emit_hand_debuff(buf: &mut Buf, b: &Blind) {
    let exprs: Vec<String> = b
        .debuffs
        .iter()
        .filter_map(|d| match d {
            BlindDebuff::HandTypes { hands, mode } => {
                let parts: Vec<String> = hands
                    .iter()
                    .map(|h| format!("handname == {}", lua_quote(h.as_str())))
                    .collect();
                let joined = parts.join(" or ");
                Some(match mode {
                    HandLimit::Banned => format!("({joined})"),
                    HandLimit::Only => format!("not ({joined})"),
                })
            }
            BlindDebuff::MaxCards { n } => Some(format!("n > {n}")),
            BlindDebuff::MinCards { n } => Some(format!("n < {n}")),
            _ => None,
        })
        .collect();
    if exprs.is_empty() {
        return;
    }
    buf.line(
        1,
        "debuff_hand = function(self, cards, hand, handname, check)",
    );
    buf.line(2, "local n = 0");
    buf.line(2, "if type(cards) == \"table\" then n = #cards end");
    for expr in exprs {
        buf.line(2, &format!("if {expr} then return true end"));
    }
    buf.line(2, "return false");
    buf.line(1, "end,");
}

fn hand_delta(b: &Blind) -> i64 {
    b.debuffs
        .iter()
        .map(|d| match d {
            BlindDebuff::HandSize { delta } => *delta,
            _ => 0,
        })
        .sum()
}

fn emit_hand_size(buf: &mut Buf, b: &Blind) {
    let delta = hand_delta(b);
    if delta == 0 {
        return;
    }
    let revert = -delta;
    buf.line(1, "set_blind = function(self)");
    buf.line(
        2,
        "if G.hand and G.hand.change_size and not self.bmm_hand_applied then",
    );
    buf.line(3, &format!("G.hand:change_size({delta})"));
    buf.line(3, "self.bmm_hand_applied = true");
    buf.line(2, "end");
    buf.line(1, "end,");
    for hook in ["disable", "defeat"] {
        buf.line(1, &format!("{hook} = function(self)"));
        buf.line(
            2,
            "if G.hand and G.hand.change_size and self.bmm_hand_applied then",
        );
        buf.line(3, &format!("G.hand:change_size({revert})"));
        buf.line(3, "self.bmm_hand_applied = nil");
        buf.line(2, "end");
        buf.line(1, "end,");
    }
}

fn emit_lose_dollars(buf: &mut Buf, b: &Blind) {
    let amount: i64 = b
        .debuffs
        .iter()
        .map(|d| match d {
            BlindDebuff::LoseDollarsPerCard { amount } => *amount,
            _ => 0,
        })
        .sum();
    if amount == 0 {
        return;
    }
    buf.line(1, "press_play = function(self)");
    buf.line(2, "local n = 0");
    buf.line(
        2,
        "if G.hand and G.hand.highlighted then n = #G.hand.highlighted end",
    );
    buf.line(
        2,
        &format!("if n > 0 then ease_dollars(-({amount}) * n) end"),
    );
    buf.line(2, "return true");
    buf.line(1, "end,");
}
