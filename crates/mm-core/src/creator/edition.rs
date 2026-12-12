//! Edition validation and `SMODS.Edition` emission.
//!
//! No art. `shader` reuses a vanilla shader key, or `false` for none.
//! `prefix_config.shader = false` stops `SMODS.add_prefixes` from prefixing
//! that shader name. `config.card_limit` is the negative-style extra slot.
//! `in_shop` is what `lovely/pool.toml` checks before adding the edition.

use std::collections::HashSet;

use super::lua::{Buf, emit_loc_text, lua_amount, lua_bool, lua_quote};
use super::{
    CustomEdition, EditionLook, Result, check_display_name, check_i64, check_key, check_lines,
    field_err,
};

pub(super) fn normalise_edition(
    i: usize,
    e: &mut CustomEdition,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("editions[{i}]");
    e.key = e.key.trim().to_string();
    e.name = e.name.trim().to_string();
    check_key(&format!("{p}.key"), &e.key, seen)?;
    check_display_name(&format!("{p}.name"), &e.name)?;
    if !e.chips.is_finite() {
        return Err(field_err(&format!("{p}.chips"), "must be a finite number"));
    }
    if !e.mult.is_finite() {
        return Err(field_err(&format!("{p}.mult"), "must be a finite number"));
    }
    if !e.xmult.is_finite() || e.xmult <= 0.0 {
        return Err(field_err(&format!("{p}.xmult"), "must be > 0"));
    }
    check_i64(&format!("{p}.weight"), e.weight, 0, 100)?;
    check_i64(&format!("{p}.extra_cost"), e.extra_cost, 0, 50)?;
    if e.description_auto {
        e.description = auto_description(e);
    }
    check_lines(&format!("{p}.description"), &e.description)?;
    Ok(())
}

fn auto_description(e: &CustomEdition) -> Vec<String> {
    let mut lines = Vec::new();
    if e.chips != 0.0 {
        lines.push(format!("{{C:chips}}+{}{{}} Chips", lua_amount(e.chips)));
    }
    if e.mult != 0.0 {
        lines.push(format!("{{C:mult}}+{}{{}} Mult", lua_amount(e.mult)));
    }
    if (e.xmult - 1.0).abs() > 1e-9 {
        lines.push(format!(
            "{{X:mult,C:white}}X{}{{}} Mult",
            lua_amount(e.xmult)
        ));
    }
    if e.extra_slot {
        lines.push("+1 card slot".into());
    }
    if e.extra_cost != 0 {
        lines.push(format!("{{C:money}}+${}{{}}", e.extra_cost));
    }
    if lines.is_empty() {
        lines.push(match e.look {
            EditionLook::Foil => "Foil".into(),
            EditionLook::Holo => "Holographic".into(),
            EditionLook::Polychrome => "Polychrome".into(),
            EditionLook::Negative => "Negative".into(),
            EditionLook::None => e.name.clone(),
        });
    }
    lines
}

pub(super) fn emit_edition(buf: &mut Buf, e: &CustomEdition) {
    buf.line(0, "SMODS.Edition {");
    buf.line(1, &format!("key = {},", lua_quote(&e.key)));
    emit_loc_text(buf, &e.name, &e.description);
    buf.line(1, &format!("shader = {},", e.look.shader_lua()));
    buf.line(1, "prefix_config = { shader = false },");
    emit_config(buf, e);
    buf.line(1, &format!("weight = {},", e.weight));
    buf.line(1, &format!("in_shop = {},", lua_bool(e.in_shop)));
    buf.line(1, &format!("extra_cost = {},", e.extra_cost));
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");
    emit_calculate(buf, e);
    buf.line(0, "}");
}

fn emit_config(buf: &mut Buf, e: &CustomEdition) {
    let mut parts = Vec::new();
    if e.chips != 0.0 {
        parts.push(format!("chips = {}", lua_amount(e.chips)));
    }
    if e.mult != 0.0 {
        parts.push(format!("mult = {}", lua_amount(e.mult)));
    }
    if (e.xmult - 1.0).abs() > 1e-9 {
        parts.push(format!("x_mult = {}", lua_amount(e.xmult)));
    }
    if e.extra_slot {
        parts.push("card_limit = 1".into());
    }
    if parts.is_empty() {
        return;
    }
    buf.line(1, &format!("config = {{ {} }},", parts.join(", ")));
}

fn emit_calculate(buf: &mut Buf, e: &CustomEdition) {
    let chips = e.chips != 0.0;
    let mult = e.mult != 0.0;
    let xmult = (e.xmult - 1.0).abs() > 1e-9;
    if !chips && !mult && !xmult {
        return;
    }
    buf.line(1, "calculate = function(self, card, context)");
    if chips || mult {
        buf.line(2, "if context.pre_joker then");
        buf.line(3, "local ret = {}");
        if chips {
            buf.line(3, &format!("ret.chips = {}", lua_amount(e.chips)));
        }
        if mult {
            buf.line(3, &format!("ret.mult = {}", lua_amount(e.mult)));
        }
        buf.line(3, "return ret");
        buf.line(2, "end");
    }
    if xmult {
        buf.line(2, "if context.post_joker then");
        buf.line(3, &format!("return {{ xmult = {} }}", lua_amount(e.xmult)));
        buf.line(2, "end");
    }
    buf.line(
        2,
        "if context.main_scoring and context.cardarea == G.play then",
    );
    buf.line(3, "local ret = {}");
    if chips {
        buf.line(3, &format!("ret.chips = {}", lua_amount(e.chips)));
    }
    if mult {
        buf.line(3, &format!("ret.mult = {}", lua_amount(e.mult)));
    }
    if xmult {
        buf.line(3, &format!("ret.xmult = {}", lua_amount(e.xmult)));
    }
    buf.line(3, "if next(ret) then return ret end");
    buf.line(2, "end");
    buf.line(1, "end,");
}
