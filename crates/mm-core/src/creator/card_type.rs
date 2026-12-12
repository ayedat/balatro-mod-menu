//! Custom consumable-type validation and `SMODS.ConsumableType` emission.

use std::collections::HashSet;

use super::lua::{Buf, format_number, lua_quote};
use super::{
    CustomConsumableType, Result, check_display_name, check_key, field_err, normalise_hex,
};

pub(super) fn normalise_consumable_type(
    i: usize,
    t: &mut CustomConsumableType,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("consumable_types[{i}]");
    t.key = t.key.trim().to_string();
    t.name = t.name.trim().to_string();
    t.primary_colour = t.primary_colour.trim().to_string();
    t.secondary_colour = t.secondary_colour.trim().to_string();
    check_key(&format!("{p}.key"), &t.key, seen)?;
    check_display_name(&format!("{p}.name"), &t.name)?;
    t.primary_colour = normalise_hex(&t.primary_colour)
        .ok_or_else(|| field_err(&format!("{p}.primary_colour"), "must be RRGGBB"))?;
    t.secondary_colour = normalise_hex(&t.secondary_colour)
        .ok_or_else(|| field_err(&format!("{p}.secondary_colour"), "must be RRGGBB"))?;
    if !t.shop_rate.is_finite() || !(0.0..=10.0).contains(&t.shop_rate) {
        return Err(field_err(&format!("{p}.shop_rate"), "must be 0..10"));
    }
    Ok(())
}

pub(super) fn emit_consumable_type(buf: &mut Buf, t: &CustomConsumableType) {
    buf.line(0, "SMODS.ConsumableType {");
    buf.line(1, &format!("key = {},", lua_quote(&t.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&t.name)));
    buf.line(
        2,
        &format!("collection = {},", lua_quote(&format!("{} Cards", t.name))),
    );
    buf.line(1, "},");
    buf.line(
        1,
        &format!("primary_colour = HEX({}),", lua_quote(&t.primary_colour)),
    );
    buf.line(
        1,
        &format!(
            "secondary_colour = HEX({}),",
            lua_quote(&t.secondary_colour)
        ),
    );
    buf.line(1, &format!("shop_rate = {},", format_number(t.shop_rate)));
    buf.line(0, "}");
}
