//! Enhancement validation and `SMODS.Enhancement` emission.
//!
//! The SMODS flag is `replace_base_card` (the project field is `replace_base`).
//! `weight` is what `SMODS.poll_enhancement` reads (its fallback is 5).
//! Glass-like destruction is `shatters` plus `context.destroy_card`.

use std::collections::HashSet;

use super::lua::{Buf, emit_loc_text, format_number, lua_amount, lua_bool, lua_quote};
use super::{
    CreatorMod, CustomEnhancement, Effect, EffectSlot, Result, check_display_name, check_i64,
    check_key, check_lines, check_placeholder, check_slot_effects, field_err,
};

pub(super) fn normalise_enhancement(
    i: usize,
    e: &mut CustomEnhancement,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("enhancements[{i}]");
    e.key = e.key.trim().to_string();
    e.name = e.name.trim().to_string();
    check_key(&format!("{p}.key"), &e.key, seen)?;
    check_display_name(&format!("{p}.name"), &e.name)?;
    check_placeholder(&format!("{p}.placeholder"), &mut e.placeholder)?;
    check_slot_effects(&format!("{p}.scored"), EffectSlot::Scored, &e.scored)?;
    check_slot_effects(&format!("{p}.held"), EffectSlot::Held, &e.held)?;
    if let Some(n) = e.destroy_chance
        && !(1..=1000).contains(&n)
    {
        return Err(field_err(&format!("{p}.destroy_chance"), "must be 1..1000"));
    }
    check_i64(&format!("{p}.weight"), e.weight, 0, 10)?;
    if e.description_auto {
        e.description = auto_description(e);
    }
    check_lines(&format!("{p}.description"), &e.description)?;
    Ok(())
}

fn auto_description(e: &CustomEnhancement) -> Vec<String> {
    let mut lines = Vec::new();
    for effect in e.scored.iter().chain(e.held.iter()) {
        lines.push(describe(effect));
    }
    if let Some(n) = e.destroy_chance {
        lines.push(format!("{{C:green}}1 in {n}{{}} chance to be destroyed"));
    }
    if e.no_suit {
        lines.push("No suit".into());
    }
    if e.no_rank {
        lines.push("No rank".into());
    }
    if lines.is_empty() {
        lines.push(e.name.clone());
    }
    lines
}

fn describe(effect: &Effect) -> String {
    match effect {
        Effect::Chips { amount } => format!("{{C:chips}}+{}{{}} Chips", format_number(*amount)),
        Effect::Mult { amount } => format!("{{C:mult}}+{}{{}} Mult", format_number(*amount)),
        Effect::Xmult { amount } => {
            format!("{{X:mult,C:white}}X{}{{}} Mult", format_number(*amount))
        }
        Effect::Dollars { amount } => format!("{{C:money}}+${}{{}}", format_number(*amount)),
        Effect::Repetitions { .. }
        | Effect::Grow { .. }
        | Effect::Reset { .. }
        | Effect::GiveStored { .. } => String::new(),
    }
}

pub(super) fn emit_enhancement(buf: &mut Buf, m: &CreatorMod, e: &CustomEnhancement) {
    let atlas = format!("m_{}", e.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Enhancement {");
    buf.line(1, &format!("key = {},", lua_quote(&e.key)));
    emit_loc_text(buf, &e.name, &e.description);
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(
        1,
        &format!("replace_base_card = {},", lua_bool(e.replace_base)),
    );
    buf.line(1, &format!("no_rank = {},", lua_bool(e.no_rank)));
    buf.line(1, &format!("no_suit = {},", lua_bool(e.no_suit)));
    buf.line(
        1,
        &format!("always_scores = {},", lua_bool(e.always_scores)),
    );
    buf.line(1, &format!("weight = {},", e.weight));
    if e.destroy_chance.is_some() {
        buf.line(1, "shatters = true,");
    }
    if let Some(n) = e.destroy_chance {
        buf.line(1, &format!("config = {{ extra = {n} }},"));
    }
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");
    emit_calculate(buf, m, e);
    buf.line(0, "}");
}

struct Totals {
    chips: f64,
    mult: f64,
    xmult: f64,
    dollars: f64,
    has_chips: bool,
    has_mult: bool,
    has_xmult: bool,
    has_dollars: bool,
}

fn totals(effects: &[Effect]) -> Totals {
    let mut t = Totals {
        chips: 0.0,
        mult: 0.0,
        xmult: 1.0,
        dollars: 0.0,
        has_chips: false,
        has_mult: false,
        has_xmult: false,
        has_dollars: false,
    };
    for effect in effects {
        match effect {
            Effect::Chips { amount } => {
                t.chips += amount;
                t.has_chips = true;
            }
            Effect::Mult { amount } => {
                t.mult += amount;
                t.has_mult = true;
            }
            Effect::Xmult { amount } => {
                t.xmult *= amount;
                t.has_xmult = true;
            }
            Effect::Dollars { amount } => {
                t.dollars += amount;
                t.has_dollars = true;
            }
            _ => {}
        }
    }
    t
}

fn emit_return(buf: &mut Buf, indent: usize, t: &Totals, dollars: bool, chips: bool) {
    buf.line(indent, "local ret = {}");
    if chips && t.has_chips {
        buf.line(indent, &format!("ret.chips = {}", lua_amount(t.chips)));
    }
    if t.has_mult {
        buf.line(indent, &format!("ret.mult = {}", lua_amount(t.mult)));
    }
    if t.has_xmult {
        buf.line(indent, &format!("ret.xmult = {}", lua_amount(t.xmult)));
    }
    if dollars && t.has_dollars {
        buf.line(indent, &format!("ret.dollars = {}", lua_amount(t.dollars)));
    }
    buf.line(indent, "if next(ret) then return ret end");
}

fn emit_calculate(buf: &mut Buf, m: &CreatorMod, e: &CustomEnhancement) {
    let scored = totals(&e.scored);
    let held = totals(&e.held);
    let held_score = held.has_mult || held.has_xmult;
    let held_cash = held.has_dollars;
    if !scored.has_chips
        && !scored.has_mult
        && !scored.has_xmult
        && !scored.has_dollars
        && !held_score
        && !held_cash
        && e.destroy_chance.is_none()
    {
        return;
    }
    buf.line(1, "calculate = function(self, card, context)");
    if scored.has_chips || scored.has_mult || scored.has_xmult || scored.has_dollars {
        buf.line(
            2,
            "if context.main_scoring and context.cardarea == G.play then",
        );
        emit_return(buf, 3, &scored, true, true);
        buf.line(2, "end");
    }
    if held_score {
        buf.line(
            2,
            "if context.cardarea == G.hand and not context.end_of_round then",
        );
        emit_return(buf, 3, &held, false, false);
        buf.line(2, "end");
    }
    if held_cash {
        buf.line(
            2,
            "if context.end_of_round and context.cardarea == G.hand then",
        );
        buf.line(3, "local ret = {}");
        buf.line(3, &format!("ret.dollars = {}", lua_amount(held.dollars)));
        buf.line(3, "if next(ret) then return ret end");
        buf.line(2, "end");
    }
    if let Some(n) = e.destroy_chance {
        let seed = format!("{}_{}_break", m.prefix, e.key);
        buf.line(
            2,
            "if context.destroy_card and context.cardarea == G.play and context.destroy_card == card then",
        );
        buf.line(
            3,
            &format!(
                "if SMODS.pseudorandom_probability(card, {}, 1, {n}) then",
                lua_quote(&seed)
            ),
        );
        buf.line(4, "return { remove = true }");
        buf.line(3, "end");
        buf.line(2, "end");
    }
    buf.line(1, "end,");
}
