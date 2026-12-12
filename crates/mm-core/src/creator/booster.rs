//! Booster pack validation and `SMODS.Booster` emission.
//!
//! `config.extra` is the pack size and `config.choose` is how many you take.
//! `create_card` returns the table `lovely/booster.toml` gives to
//! `SMODS.create_card`. `draw_hand` and `weight` are fields on the class.

use std::collections::HashSet;

use super::consumable::known_create_set;
use super::lua::{Buf, lua_bool, lua_quote};
use super::{
    Booster, CreatorMod, ItemSource, RefClass, Result, check_display_name, check_i64, check_key,
    check_lines, check_placeholder, field_err, full_item_key, normalise_hex,
};

const PACK_SETS: [&str; 5] = ["Joker", "Tarot", "Planet", "Spectral", "Playing"];

pub(super) fn normalise_booster(
    i: usize,
    b: &mut Booster,
    seen: &mut HashSet<String>,
    type_keys: &HashSet<String>,
) -> Result<()> {
    let p = format!("boosters[{i}]");
    b.key = b.key.trim().to_string();
    b.name = b.name.trim().to_string();
    b.contents.set = b.contents.set.trim().to_string();
    if b.contents.set.is_empty() {
        b.contents.set = "Joker".into();
    }
    check_key(&format!("{p}.key"), &b.key, seen)?;
    check_display_name(&format!("{p}.name"), &b.name)?;
    check_placeholder(&format!("{p}.placeholder"), &mut b.placeholder)?;
    check_i64(&format!("{p}.cost"), b.cost, 1, 50)?;
    check_i64(&format!("{p}.weight"), b.weight, 0, 5)?;
    check_i64(&format!("{p}.size"), b.size, 2, 6)?;
    if b.choose < 1 || b.choose > b.size {
        return Err(field_err(
            &format!("{p}.choose"),
            &format!("must be 1..{}", b.size),
        ));
    }
    if !known_pack_set(&b.contents.set, type_keys) {
        return Err(field_err(
            &format!("{p}.contents.set"),
            "must be Joker, Tarot, Planet, Spectral, Playing, or a consumable type key",
        ));
    }
    if b.colour.trim().is_empty() {
        b.colour = "4C6EF5".into();
    }
    b.colour = normalise_hex(&b.colour)
        .ok_or_else(|| field_err(&format!("{p}.colour"), "must be RRGGBB"))?;
    if b.description_auto {
        b.description = auto_description(b);
    }
    check_lines(&format!("{p}.description"), &b.description)?;
    Ok(())
}

fn known_pack_set(set: &str, type_keys: &HashSet<String>) -> bool {
    PACK_SETS.contains(&set) || known_create_set(set, type_keys)
}

pub(super) fn check_booster_pools(m: &CreatorMod) -> Result<()> {
    for (i, b) in m.boosters.iter().enumerate() {
        if !b.contents.only_mod {
            continue;
        }
        let p = format!("boosters[{i}].contents.set");
        let ok = match b.contents.set.as_str() {
            "Playing" => false,
            "Joker" => !m.jokers.is_empty(),
            other => m.consumables.iter().any(|c| c.set == other),
        };
        if !ok {
            return Err(field_err(&p, "this mod has no items of that set"));
        }
    }
    Ok(())
}

fn auto_description(b: &Booster) -> Vec<String> {
    let word = if b.choose == 1 { "card" } else { "cards" };
    vec![format!(
        "Choose {{C:attention}}{}{{}} {word} of {{C:attention}}{}{{}}",
        b.choose, b.size
    )]
}

pub(super) fn emit_booster(buf: &mut Buf, m: &CreatorMod, b: &Booster) {
    let atlas = format!("p_{}", b.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Booster {");
    buf.line(1, &format!("key = {},", lua_quote(&b.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&b.name)));
    buf.line(2, &format!("group_name = {},", lua_quote(&b.name)));
    buf.line(2, "text = {");
    if b.description.is_empty() {
        buf.line(3, "\"\",");
    } else {
        for line in &b.description {
            buf.line(3, &format!("{},", lua_quote(line)));
        }
    }
    buf.line(2, "},");
    buf.line(1, "},");
    buf.line(1, &format!("cost = {},", b.cost));
    buf.line(1, &format!("weight = {},", b.weight));
    buf.line(
        1,
        &format!("config = {{ extra = {}, choose = {} }},", b.size, b.choose),
    );
    buf.line(1, &format!("draw_hand = {},", lua_bool(b.draw_hand)));
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");
    emit_colour(buf, &b.colour);
    emit_create_card(buf, m, b);
    buf.line(0, "}");
}

fn emit_colour(buf: &mut Buf, colour: &str) {
    buf.line(1, "ease_background_colour = function(self)");
    buf.line(2, &format!("local c = HEX({})", lua_quote(colour)));
    buf.line(2, "ease_colour(G.C.DYN_UI.MAIN, c)");
    buf.line(
        2,
        "ease_background_colour({ new_colour = c, special_colour = G.C.BLACK, contrast = 2 })",
    );
    buf.line(1, "end,");
}

fn emit_create_card(buf: &mut Buf, m: &CreatorMod, b: &Booster) {
    let seed = format!("{}_{}", m.prefix, b.key);
    buf.line(1, "create_card = function(self, card, i)");
    if b.contents.only_mod {
        let keys = pack_keys(m, &b.contents.set);
        buf.line(2, "local keys = {");
        for key in &keys {
            buf.line(3, &format!("{},", lua_quote(key)));
        }
        buf.line(2, "}");
        buf.line(
            2,
            &format!(
                "local key = pseudorandom_element(keys, pseudoseed({}))",
                lua_quote(&seed)
            ),
        );
        buf.line(
            2,
            &format!(
                "return {{ key = key, set = {}, area = G.pack_cards, skip_materialize = true, soulable = true, key_append = {} }}",
                lua_quote(&b.contents.set),
                lua_quote(&seed)
            ),
        );
    } else if b.contents.set == "Playing" {
        buf.line(
            2,
            &format!(
                "return {{ set = \"Base\", area = G.pack_cards, skip_materialize = true, soulable = true, key_append = {} }}",
                lua_quote(&seed)
            ),
        );
    } else {
        buf.line(
            2,
            &format!(
                "return {{ set = {}, area = G.pack_cards, skip_materialize = true, soulable = true, key_append = {} }}",
                lua_quote(&b.contents.set),
                lua_quote(&seed)
            ),
        );
    }
    buf.line(1, "end,");
}

fn pack_keys(m: &CreatorMod, set: &str) -> Vec<String> {
    if set == "Joker" {
        return m
            .jokers
            .iter()
            .map(|j| {
                full_item_key(
                    &m.prefix,
                    RefClass::Joker,
                    &super::ItemRef {
                        source: ItemSource::Mod,
                        key: j.key.clone(),
                    },
                )
            })
            .collect();
    }
    m.consumables
        .iter()
        .filter(|c| c.set == set)
        .map(|c| {
            full_item_key(
                &m.prefix,
                RefClass::Consumable,
                &super::ItemRef {
                    source: ItemSource::Mod,
                    key: c.key.clone(),
                },
            )
        })
        .collect()
}
