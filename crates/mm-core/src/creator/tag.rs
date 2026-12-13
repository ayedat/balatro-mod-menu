//! Tag validation and `SMODS.Tag` emission.
//!
//! `min_ante` is a field on the class (`game_object.lua` defaults it to nil)
//! and no pool filter for it showed up in `src/utils.lua`, so `in_pool` also
//! checks `G.GAME.round_resets.ante`. `apply` returns true on `immediate` so
//! `lovely/tag.toml` skips the vanilla body. The reward runs inside `tag:yep`.

use std::collections::HashSet;

use super::consumable::known_create_set;
use super::lua::{Buf, emit_loc_text, lua_quote};
use super::{
    CreatorMod, ItemSource, JokerRarity, RefClass, Result, Tag, TagReward, check_display_name,
    check_i64, check_item_ref, check_key, check_lines, check_placeholder, field_err, full_item_key,
    is_id, trim_ref,
};

pub(super) fn normalise_tag(i: usize, t: &mut Tag, seen: &mut HashSet<String>) -> Result<()> {
    let p = format!("tags[{i}]");
    t.key = t.key.trim().to_string();
    t.name = t.name.trim().to_string();
    check_key(&format!("{p}.key"), &t.key, seen)?;
    check_display_name(&format!("{p}.name"), &t.name)?;
    check_placeholder(&format!("{p}.placeholder"), &mut t.placeholder)?;
    if !(1..=8).contains(&t.min_ante) {
        return Err(field_err(&format!("{p}.min_ante"), "must be 1..8"));
    }
    match &mut t.reward {
        TagReward::Dollars { amount } => {
            check_i64(&format!("{p}.reward.amount"), *amount, 1, 50)?;
        }
        TagReward::Booster { pack } => trim_ref(pack),
        TagReward::Create { item, set, rarity } => {
            *set = set.trim().to_string();
            if let Some(r) = item.as_mut() {
                trim_ref(r);
            }
            if let Some(JokerRarity::Custom(key)) = rarity {
                *key = key.trim().to_string();
            }
        }
        TagReward::FreeReroll { count } => {
            if !(1..=5).contains(count) {
                return Err(field_err(&format!("{p}.reward.count"), "must be 1..5"));
            }
        }
    }
    if t.description_auto {
        t.description = auto_description(t);
    }
    check_lines(&format!("{p}.description"), &t.description)?;
    Ok(())
}

pub(super) fn check_tag_refs(
    m: &CreatorMod,
    type_keys: &HashSet<String>,
    rarity_keys: &HashSet<String>,
) -> Result<()> {
    for (i, t) in m.tags.iter().enumerate() {
        let p = format!("tags[{i}].reward");
        match &t.reward {
            TagReward::Dollars { .. } | TagReward::FreeReroll { .. } => {}
            TagReward::Booster { pack } => {
                check_item_ref(&format!("{p}.pack"), RefClass::Booster, pack, m)?;
            }
            TagReward::Create { item, set, rarity } => {
                if !known_create_set(set, type_keys) {
                    return Err(field_err(
                        &format!("{p}.set"),
                        "must be Joker, Tarot, Planet, Spectral, or a consumable type key",
                    ));
                }
                if set != "Joker" && rarity.is_some() {
                    return Err(field_err(
                        &format!("{p}.rarity"),
                        "is only used when set is Joker",
                    ));
                }
                if let Some(r) = rarity {
                    check_rarity(&format!("{p}.rarity"), r, rarity_keys)?;
                }
                if let Some(item) = item {
                    let class = if set == "Joker" {
                        RefClass::Joker
                    } else {
                        RefClass::Consumable
                    };
                    check_item_ref(&format!("{p}.item"), class, item, m)?;
                    if item.source == ItemSource::Mod && set != "Joker" {
                        let same = m
                            .consumables
                            .iter()
                            .any(|c| c.key == item.key && c.set == *set);
                        if !same {
                            return Err(field_err(
                                &format!("{p}.item.key"),
                                "must be a consumable of that set",
                            ));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn check_rarity(path: &str, rarity: &JokerRarity, rarity_keys: &HashSet<String>) -> Result<()> {
    match rarity {
        JokerRarity::Vanilla(n) => {
            if !(1..=4).contains(n) {
                return Err(field_err(path, "must be 1..4"));
            }
        }
        JokerRarity::Custom(key) => {
            if !is_id(key) || !rarity_keys.contains(key) {
                return Err(field_err(path, "must be 1..4 or a rarity key"));
            }
        }
    }
    Ok(())
}

fn auto_description(t: &Tag) -> Vec<String> {
    let mut lines = Vec::new();
    match &t.reward {
        TagReward::Dollars { amount } => {
            lines.push(format!("{{C:money}}+${amount}{{}}"));
        }
        TagReward::Booster { .. } => {
            lines.push("Opens a {{C:attention}}Booster Pack{{}}".into());
        }
        TagReward::Create { set, .. } => {
            lines.push(format!("Creates a {{C:attention}}{set}{{}}"));
        }
        TagReward::FreeReroll { count } => {
            let word = if *count == 1 { "reroll" } else { "rerolls" };
            lines.push(format!("{{C:green}}{count}{{}} free {word}"));
        }
    }
    if t.min_ante > 1 {
        lines.push(format!("Appears at Ante {{C:attention}}{}{{}}", t.min_ante));
    }
    lines
}

pub(super) fn emit_tag(buf: &mut Buf, m: &CreatorMod, t: &Tag) {
    let atlas = format!("tag_{}", t.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 34, py = 34 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Tag {");
    buf.line(1, &format!("key = {},", lua_quote(&t.key)));
    emit_loc_text(buf, &t.name, &t.description);
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(1, "discovered = true,");
    buf.line(1, &format!("min_ante = {},", t.min_ante));
    buf.line(1, "in_pool = function(self)");
    buf.line(
        2,
        &format!("return (G.GAME.round_resets.ante or 1) >= {}", t.min_ante),
    );
    buf.line(1, "end,");
    buf.line(1, "apply = function(self, tag, context)");
    buf.line(2, "if context.type == \"immediate\" then");
    buf.line(
        3,
        &format!("tag:yep({}, G.C.GREEN, function()", lua_quote(&t.name)),
    );
    emit_reward(buf, m, &t.reward);
    buf.line(4, "return true");
    buf.line(3, "end)");
    buf.line(3, "tag.triggered = true");
    buf.line(3, "return true");
    buf.line(2, "end");
    buf.line(1, "end,");
    buf.line(0, "}");
}

fn emit_reward(buf: &mut Buf, m: &CreatorMod, reward: &TagReward) {
    match reward {
        TagReward::Dollars { amount } => {
            buf.line(4, &format!("ease_dollars({amount})"));
        }
        TagReward::Booster { pack } => {
            let key = lua_quote(&full_item_key(&m.prefix, RefClass::Booster, pack));
            buf.line(4, &format!("local key = {key}"));
            buf.line(
                4,
                "local card = Card(0, 0, G.CARD_W or 0, G.CARD_H or 0, G.P_CARDS and G.P_CARDS.empty, G.P_CENTERS[key])",
            );
            buf.line(4, "card.cost = 0");
            buf.line(4, "card.from_tag = true");
            buf.line(4, "G.FUNCS.use_card({ config = { ref_table = card } })");
        }
        TagReward::Create { item, set, rarity } => {
            let area = if set == "Joker" {
                "G.jokers"
            } else {
                "G.consumeables"
            };
            let mut parts = vec![
                format!("set = {}", lua_quote(set)),
                format!("area = {area}"),
                "key_append = \"tag\"".into(),
            ];
            if let Some(item) = item {
                let class = if set == "Joker" {
                    RefClass::Joker
                } else {
                    RefClass::Consumable
                };
                parts.insert(
                    2,
                    format!(
                        "key = {}",
                        lua_quote(&full_item_key(&m.prefix, class, item))
                    ),
                );
            } else if set == "Joker"
                && let Some(r) = rarity
            {
                parts.insert(2, format!("rarity = {}", rarity_lua(&m.prefix, r)));
            }
            buf.line(4, &format!("SMODS.add_card({{ {} }})", parts.join(", ")));
        }
        TagReward::FreeReroll { count } => {
            buf.line(4, &format!("SMODS.change_free_rerolls({count})"));
        }
    }
}

fn rarity_lua(prefix: &str, rarity: &JokerRarity) -> String {
    match rarity {
        JokerRarity::Vanilla(n) => n.to_string(),
        JokerRarity::Custom(key) => lua_quote(&format!("{prefix}_{key}")),
    }
}
