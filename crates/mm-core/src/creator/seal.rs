//! Seal validation and `SMODS.Seal` emission.
//!
//! Seals have no class prefix. `weight` is what `SMODS.poll_seal` reads.
//! `calculate` runs from `Card:calculate_seal`. End-of-round dollars use
//! `get_p_dollars`, the hook `lovely/seal.toml` calls for a Gold seal.
//! `loc_txt.label` is the badge text.

use std::collections::HashSet;

use super::lua::{Buf, format_number, lua_amount, lua_quote};
use super::{
    CreatorMod, CustomSeal, Effect, EffectSlot, Result, check_display_name, check_i64, check_key,
    check_lines, check_placeholder, check_slot_effects, field_err, normalise_hex,
};

const CREATE_SETS: [&str; 3] = ["Tarot", "Planet", "Spectral"];

pub(super) fn normalise_seal(
    i: usize,
    s: &mut CustomSeal,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("seals[{i}]");
    s.key = s.key.trim().to_string();
    s.name = s.name.trim().to_string();
    if let Some(set) = s.on_discard.create.as_mut() {
        *set = set.trim().to_string();
        if set.is_empty() {
            s.on_discard.create = None;
        }
    }
    check_key(&format!("{p}.key"), &s.key, seen)?;
    check_display_name(&format!("{p}.name"), &s.name)?;
    check_placeholder(&format!("{p}.placeholder"), &mut s.placeholder)?;
    if s.badge_colour.trim().is_empty() {
        s.badge_colour = "FFFFFF".into();
    }
    s.badge_colour = normalise_hex(&s.badge_colour)
        .ok_or_else(|| field_err(&format!("{p}.badge_colour"), "must be RRGGBB"))?;
    check_slot_effects(&format!("{p}.scored"), EffectSlot::ScoredRep, &s.scored)?;
    check_slot_effects(
        &format!("{p}.end_of_round_held"),
        EffectSlot::EndDollars,
        &s.end_of_round_held,
    )?;
    if let Some(set) = &s.on_discard.create
        && !CREATE_SETS.contains(&set.as_str())
    {
        return Err(field_err(
            &format!("{p}.on_discard.create"),
            "must be Tarot, Planet, or Spectral",
        ));
    }
    check_i64(&format!("{p}.weight"), s.weight, 0, 10)?;
    if s.description_auto {
        s.description = auto_description(s);
    }
    check_lines(&format!("{p}.description"), &s.description)?;
    Ok(())
}

fn auto_description(s: &CustomSeal) -> Vec<String> {
    let mut lines = Vec::new();
    for effect in &s.scored {
        match effect {
            Effect::Repetitions { amount } => {
                let word = if *amount == 1 { "time" } else { "times" };
                lines.push(format!("Retrigger {{C:attention}}{amount}{{}} {word}"));
            }
            Effect::Chips { amount } => {
                lines.push(format!("{{C:chips}}+{}{{}} Chips", format_number(*amount)));
            }
            Effect::Mult { amount } => {
                lines.push(format!("{{C:mult}}+{}{{}} Mult", format_number(*amount)));
            }
            Effect::Xmult { amount } => lines.push(format!(
                "{{X:mult,C:white}}X{}{{}} Mult",
                format_number(*amount)
            )),
            Effect::Dollars { amount } => {
                lines.push(format!("{{C:money}}+${}{{}}", format_number(*amount)));
            }
            _ => {}
        }
    }
    let cash: f64 = s
        .end_of_round_held
        .iter()
        .map(|e| match e {
            Effect::Dollars { amount } => *amount,
            _ => 0.0,
        })
        .sum();
    if s.end_of_round_held
        .iter()
        .any(|e| matches!(e, Effect::Dollars { .. }))
    {
        lines.push(format!(
            "{{C:money}}+${}{{}} at end of round",
            format_number(cash)
        ));
    }
    if let Some(set) = &s.on_discard.create {
        lines.push(format!("Creates a {{C:attention}}{set}{{}} when discarded"));
    }
    if lines.is_empty() {
        lines.push(s.name.clone());
    }
    lines
}

struct Totals {
    chips: f64,
    mult: f64,
    xmult: f64,
    dollars: f64,
    reps: u32,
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
        reps: 0,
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
            Effect::Repetitions { amount } => t.reps = t.reps.saturating_add(*amount),
            _ => {}
        }
    }
    t
}

pub(super) fn emit_seal(buf: &mut Buf, m: &CreatorMod, s: &CustomSeal) {
    let atlas = format!("seal_{}", s.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Seal {");
    buf.line(1, &format!("key = {},", lua_quote(&s.key)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&s.name)));
    buf.line(2, &format!("label = {},", lua_quote(&s.name)));
    buf.line(2, "text = {");
    if s.description.is_empty() {
        buf.line(3, "\"\",");
    } else {
        for line in &s.description {
            buf.line(3, &format!("{},", lua_quote(line)));
        }
    }
    buf.line(2, "},");
    buf.line(1, "},");
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(
        1,
        &format!("badge_colour = HEX({}),", lua_quote(&s.badge_colour)),
    );
    buf.line(1, &format!("weight = {},", s.weight));
    buf.line(1, "discovered = true,");
    emit_calculate(buf, m, s);
    let cash = totals(&s.end_of_round_held);
    if cash.has_dollars {
        buf.line(1, "get_p_dollars = function(self, card)");
        buf.line(2, &format!("return {}", lua_amount(cash.dollars)));
        buf.line(1, "end,");
    }
    buf.line(0, "}");
}

fn emit_calculate(buf: &mut Buf, m: &CreatorMod, s: &CustomSeal) {
    let scored = totals(&s.scored);
    let has_score = scored.has_chips || scored.has_mult || scored.has_xmult || scored.has_dollars;
    if scored.reps == 0 && !has_score && s.on_discard.create.is_none() {
        return;
    }
    buf.line(1, "calculate = function(self, card, context)");
    if scored.reps > 0 {
        buf.line(
            2,
            "if context.repetition and context.cardarea == G.play then",
        );
        buf.line(3, &format!("return {{ repetitions = {} }}", scored.reps));
        buf.line(2, "end");
    }
    if has_score {
        buf.line(
            2,
            "if context.main_scoring and context.cardarea == G.play then",
        );
        buf.line(3, "local ret = {}");
        if scored.has_chips {
            buf.line(3, &format!("ret.chips = {}", lua_amount(scored.chips)));
        }
        if scored.has_mult {
            buf.line(3, &format!("ret.mult = {}", lua_amount(scored.mult)));
        }
        if scored.has_xmult {
            buf.line(3, &format!("ret.xmult = {}", lua_amount(scored.xmult)));
        }
        if scored.has_dollars {
            buf.line(3, &format!("ret.dollars = {}", lua_amount(scored.dollars)));
        }
        buf.line(3, "if next(ret) then return ret end");
        buf.line(2, "end");
    }
    if let Some(set) = &s.on_discard.create {
        let seed = format!("{}_{}_discard", m.prefix, s.key);
        buf.line(2, "if context.discard then");
        buf.line(
            3,
            &format!(
                "SMODS.add_card({{ set = {}, area = G.consumeables, key_append = {} }})",
                lua_quote(set),
                lua_quote(&seed)
            ),
        );
        buf.line(2, "end");
    }
    buf.line(1, "end,");
}
