//! Voucher validation and `SMODS.Voucher` emission.
//!
//! `redeem(self, card)` is the hook `lovely/center.toml` calls from
//! `Card:apply_to_run`. `requires` is a list of full keys (docs.smods.dev).
//! `game_object.lua` does not mention `requires`; the field is still emitted.

use std::collections::HashSet;

use super::lua::{Buf, emit_loc_text, lua_quote};
use super::{
    CreatorMod, ItemSource, RefClass, Result, Voucher, VoucherEffect, check_display_name,
    check_i64, check_item_ref, check_key, check_lines, check_placeholder, field_err, full_item_key,
    signed_delta, trim_ref,
};

pub(super) fn normalise_voucher(
    i: usize,
    v: &mut Voucher,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("vouchers[{i}]");
    v.key = v.key.trim().to_string();
    v.name = v.name.trim().to_string();
    check_key(&format!("{p}.key"), &v.key, seen)?;
    check_display_name(&format!("{p}.name"), &v.name)?;
    check_placeholder(&format!("{p}.placeholder"), &mut v.placeholder)?;
    check_i64(&format!("{p}.cost"), v.cost, 1, 50)?;
    if v.effects.is_empty() {
        return Err(field_err(&format!("{p}.effects"), "must not be empty"));
    }
    for (j, e) in v.effects.iter().enumerate() {
        check_effect(&format!("{p}.effects[{j}]"), e)?;
    }
    if let Some(req) = v.requires.as_mut() {
        trim_ref(req);
    }
    if v.description_auto {
        v.description = auto_description(v);
    }
    check_lines(&format!("{p}.description"), &v.description)?;
    Ok(())
}

fn check_effect(path: &str, e: &VoucherEffect) -> Result<()> {
    match e {
        VoucherEffect::HandSize { amount }
        | VoucherEffect::Hands { amount }
        | VoucherEffect::Discards { amount }
        | VoucherEffect::JokerSlots { amount }
        | VoucherEffect::ConsumableSlots { amount }
        | VoucherEffect::ShopSlots { amount } => {
            check_i64(&format!("{path}.amount"), *amount, -2, 5)
        }
        // The spec gives a one-off dollar grant no range.
        VoucherEffect::Dollars { .. } => Ok(()),
        VoucherEffect::InterestCap { amount } => {
            check_i64(&format!("{path}.amount"), *amount, 0, 50)
        }
        VoucherEffect::RerollDiscount { amount } => {
            check_i64(&format!("{path}.amount"), *amount, 1, 5)
        }
        VoucherEffect::ShopDiscount { percent } => {
            check_i64(&format!("{path}.percent"), *percent, 1, 90)
        }
    }
}

pub(super) fn check_voucher_refs(m: &CreatorMod) -> Result<()> {
    for (i, v) in m.vouchers.iter().enumerate() {
        let Some(req) = &v.requires else { continue };
        if req.source == ItemSource::Mod && req.key == v.key {
            return Err(field_err(
                &format!("vouchers[{i}].requires"),
                "must not require itself",
            ));
        }
        check_item_ref(
            &format!("vouchers[{i}].requires"),
            RefClass::Voucher,
            req,
            m,
        )?;
    }
    Ok(())
}

fn auto_description(v: &Voucher) -> Vec<String> {
    let mut lines = Vec::new();
    for e in &v.effects {
        lines.push(match e {
            VoucherEffect::HandSize { amount } => {
                format!("{{C:attention}}{}{{}} hand size", signed_delta(*amount))
            }
            VoucherEffect::Hands { amount } => {
                let word = if amount.abs() == 1 { "hand" } else { "hands" };
                format!("{{C:blue}}{}{{}} {word}", signed_delta(*amount))
            }
            VoucherEffect::Discards { amount } => {
                let word = if amount.abs() == 1 {
                    "discard"
                } else {
                    "discards"
                };
                format!("{{C:red}}{}{{}} {word}", signed_delta(*amount))
            }
            VoucherEffect::JokerSlots { amount } => {
                let word = if amount.abs() == 1 {
                    "Joker slot"
                } else {
                    "Joker slots"
                };
                format!("{{C:attention}}{}{{}} {word}", signed_delta(*amount))
            }
            VoucherEffect::ConsumableSlots { amount } => {
                let word = if amount.abs() == 1 {
                    "consumable slot"
                } else {
                    "consumable slots"
                };
                format!("{{C:attention}}{}{{}} {word}", signed_delta(*amount))
            }
            VoucherEffect::ShopSlots { amount } => {
                let word = if amount.abs() == 1 {
                    "shop slot"
                } else {
                    "shop slots"
                };
                format!("{{C:attention}}{}{{}} {word}", signed_delta(*amount))
            }
            VoucherEffect::Dollars { amount } => {
                if *amount < 0 {
                    format!("{{C:money}}-${}{{}}", -amount)
                } else {
                    format!("{{C:money}}+${amount}{{}}")
                }
            }
            VoucherEffect::InterestCap { amount } => {
                format!("{{C:money}}interest cap ${amount}{{}}")
            }
            VoucherEffect::RerollDiscount { amount } => {
                format!("{{C:green}}-${amount}{{}} rerolls")
            }
            VoucherEffect::ShopDiscount { percent } => {
                format!("{{C:green}}{percent}%{{}} off the shop")
            }
        });
    }
    if let Some(req) = &v.requires {
        lines.push(format!("Requires {{C:attention}}{}{{}}", req.key));
    }
    lines
}

pub(super) fn emit_voucher(buf: &mut Buf, m: &CreatorMod, v: &Voucher) {
    let atlas = format!("v_{}", v.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Voucher {");
    buf.line(1, &format!("key = {},", lua_quote(&v.key)));
    emit_loc_text(buf, &v.name, &v.description);
    buf.line(1, &format!("cost = {},", v.cost));
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");
    if let Some(req) = &v.requires {
        let key = lua_quote(&full_item_key(m.prefix.as_str(), RefClass::Voucher, req));
        buf.line(1, &format!("requires = {{ {key} }},"));
    }
    buf.line(1, "redeem = function(self, card)");
    for e in &v.effects {
        emit_effect(buf, e);
    }
    buf.line(1, "end,");
    buf.line(0, "}");
}

fn emit_effect(buf: &mut Buf, e: &VoucherEffect) {
    match e {
        VoucherEffect::HandSize { amount } => {
            buf.line(2, &format!("G.hand:change_size({amount})"));
        }
        VoucherEffect::Hands { amount } => {
            buf.line(
                2,
                &format!("G.GAME.round_resets.hands = G.GAME.round_resets.hands + {amount}"),
            );
            buf.line(
                2,
                &format!(
                    "G.GAME.current_round.hands_left = G.GAME.current_round.hands_left + {amount}"
                ),
            );
        }
        VoucherEffect::Discards { amount } => {
            buf.line(
                2,
                &format!("G.GAME.round_resets.discards = G.GAME.round_resets.discards + {amount}"),
            );
            buf.line(
                2,
                &format!(
                    "G.GAME.current_round.discards_left = G.GAME.current_round.discards_left + {amount}"
                ),
            );
        }
        VoucherEffect::JokerSlots { amount } => {
            buf.line(
                2,
                &format!("G.jokers.config.card_limit = G.jokers.config.card_limit + {amount}"),
            );
        }
        VoucherEffect::ConsumableSlots { amount } => {
            buf.line(
                2,
                &format!(
                    "G.consumeables.config.card_limit = G.consumeables.config.card_limit + {amount}"
                ),
            );
        }
        VoucherEffect::ShopSlots { amount } => {
            buf.line(2, &format!("change_shop_size({amount})"));
        }
        VoucherEffect::Dollars { amount } => {
            buf.line(2, &format!("ease_dollars({amount})"));
        }
        VoucherEffect::InterestCap { amount } => {
            buf.line(2, &format!("G.GAME.interest_cap = {amount}"));
        }
        VoucherEffect::RerollDiscount { amount } => {
            buf.line(
                2,
                &format!(
                    "G.GAME.round_resets.reroll_cost = math.max(0, G.GAME.round_resets.reroll_cost - {amount})"
                ),
            );
        }
        VoucherEffect::ShopDiscount { percent } => {
            buf.line(2, &format!("G.GAME.discount_percent = {percent}"));
        }
    }
}
