//! Custom rarity validation and `SMODS.Rarity` emission.

use std::collections::HashSet;

use super::lua::{Buf, format_number, lua_quote};
use super::{CustomRarity, Result, check_display_name, check_key, field_err, normalise_hex};

pub(super) fn normalise_rarity(
    i: usize,
    r: &mut CustomRarity,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("rarities[{i}]");
    r.key = r.key.trim().to_string();
    r.name = r.name.trim().to_string();
    r.badge_colour = r.badge_colour.trim().to_string();
    check_key(&format!("{p}.key"), &r.key, seen)?;
    check_display_name(&format!("{p}.name"), &r.name)?;
    r.badge_colour = normalise_hex(&r.badge_colour)
        .ok_or_else(|| field_err(&format!("{p}.badge_colour"), "must be RRGGBB"))?;
    if !r.weight.is_finite() || r.weight <= 0.0 || r.weight > 1.0 {
        return Err(field_err(&format!("{p}.weight"), "must be > 0 and <= 1"));
    }
    Ok(())
}

pub(super) fn emit_rarity(buf: &mut Buf, r: &CustomRarity) {
    buf.line(0, "SMODS.Rarity {");
    buf.line(1, &format!("key = {},", lua_quote(&r.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&r.name)));
    buf.line(1, "},");
    buf.line(
        1,
        &format!("badge_colour = HEX({}),", lua_quote(&r.badge_colour)),
    );
    buf.line(1, &format!("default_weight = {},", format_number(r.weight)));
    buf.line(1, "pools = { [\"Joker\"] = true },");
    buf.line(0, "}");
}
