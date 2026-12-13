//! Joker validation, auto descriptions, and `SMODS.Joker` emission.

use std::collections::HashSet;

use super::lua::{Buf, format_number, lua_amount, lua_bool, lua_quote};
use super::{
    Condition, CreatorMod, CustomJoker, Effect, HandMode, JokerRarity, Result, Rule, SizeOp, Stat,
    Trigger, check_display_name, check_key, field_err, has_control, is_id, normalise_hex,
};

pub(super) fn normalise_joker(
    i: usize,
    j: &mut CustomJoker,
    seen: &mut HashSet<String>,
    rarity_keys: &HashSet<String>,
) -> Result<()> {
    let p = format!("jokers[{i}]");
    j.key = j.key.trim().to_string();
    j.name = j.name.trim().to_string();
    j.placeholder.glyph = j.placeholder.glyph.trim().to_string();

    check_key(&format!("{p}.key"), &j.key, seen)?;
    check_display_name(&format!("{p}.name"), &j.name)?;
    match &mut j.rarity {
        JokerRarity::Vanilla(n) => {
            if !(1..=4).contains(n) {
                return Err(field_err(&format!("{p}.rarity"), "must be 1..4"));
            }
        }
        JokerRarity::Custom(key) => {
            *key = key.trim().to_string();
            if !is_id(key) {
                return Err(field_err(
                    &format!("{p}.rarity"),
                    "must be 1..4 or a rarity key",
                ));
            }
            // A joker pointing at a rarity that isn't in the list is the
            // "can't delete a rarity that's in use" case. The field path is
            // the missing rarity slot, not the joker.
            if !rarity_keys.contains(key) {
                let slot = rarity_keys.len();
                return Err(field_err(
                    &format!("rarities[{slot}]"),
                    &format!("cannot remove rarity \"{key}\" while {p}.rarity uses it"),
                ));
            }
        }
    }
    for stat in Stat::each() {
        if let Some(v) = j.stored.get(stat)
            && !v.is_finite()
        {
            return Err(field_err(
                &format!("{p}.stored.{}", stat.as_str()),
                "must be a finite number",
            ));
        }
    }
    if !(1..=50).contains(&j.cost) {
        return Err(field_err(&format!("{p}.cost"), "must be 1..50"));
    }
    j.placeholder.bg = normalise_hex(&j.placeholder.bg)
        .ok_or_else(|| field_err(&format!("{p}.placeholder.bg"), "must be RRGGBB"))?;
    j.placeholder.fg = normalise_hex(&j.placeholder.fg)
        .ok_or_else(|| field_err(&format!("{p}.placeholder.fg"), "must be RRGGBB"))?;
    if j.placeholder.glyph.chars().count() > 32 || has_control(&j.placeholder.glyph) {
        return Err(field_err(
            &format!("{p}.placeholder.glyph"),
            "must be at most 32 characters",
        ));
    }

    for (ri, rule) in j.rules.iter_mut().enumerate() {
        normalise_rule(&p, ri, rule)?;
    }
    let mut needed = [false; 4];
    for rule in &j.rules {
        for effect in &rule.effects {
            if let Some(stat) = effect.scale_stat() {
                needed[stat.index()] = true;
            }
        }
    }
    for stat in Stat::each() {
        if needed[stat.index()] && j.stored.get(stat).is_none() {
            return Err(field_err(
                &format!("{p}.stored.{}", stat.as_str()),
                "must be set",
            ));
        }
    }
    if j.description_auto {
        j.description = auto_description(j);
    }
    if j.description.len() > 200 {
        return Err(field_err(&format!("{p}.description"), "too many lines"));
    }
    for (li, line) in j.description.iter().enumerate() {
        if line.chars().count() > 400 || has_control(line) {
            return Err(field_err(
                &format!("{p}.description[{li}]"),
                "must be at most 400 characters",
            ));
        }
    }
    Ok(())
}

fn normalise_rule(p: &str, ri: usize, rule: &mut Rule) -> Result<()> {
    let rp = format!("{p}.rules[{ri}]");
    if rule.effects.is_empty() {
        return Err(field_err(
            &format!("{rp}.effects"),
            "add at least one effect",
        ));
    }
    for (ci, cond) in rule.conditions.iter_mut().enumerate() {
        let cp = format!("{rp}.conditions[{ci}]");
        if !rule.trigger.allows_condition(cond.kind()) {
            return Err(field_err(
                &cp,
                &format!(
                    "{} is not valid for {}",
                    cond.kind_name(),
                    rule.trigger.as_str()
                ),
            ));
        }
        match cond {
            Condition::CardRank { ranks } => {
                if ranks.is_empty() {
                    return Err(field_err(&format!("{cp}.ranks"), "must not be empty"));
                }
                for r in ranks.iter() {
                    if !(2..=14).contains(r) {
                        return Err(field_err(&format!("{cp}.ranks"), "must be 2..14"));
                    }
                }
                ranks.sort_unstable();
                ranks.dedup();
            }
            Condition::HandSize { n, .. } if !(1..=5).contains(n) => {
                return Err(field_err(&format!("{cp}.n"), "must be 1..5"));
            }
            Condition::Chance { one_in } if !(2..=1000).contains(one_in) => {
                return Err(field_err(&format!("{cp}.one_in"), "must be 2..1000"));
            }
            _ => {}
        }
    }
    for (ei, effect) in rule.effects.iter().enumerate() {
        let ep = format!("{rp}.effects[{ei}]");
        if !rule.trigger.allows_effect(effect) {
            return Err(field_err(
                &ep,
                &format!(
                    "{} is not valid for {}",
                    effect.error_label(),
                    rule.trigger.as_str()
                ),
            ));
        }
        match effect {
            Effect::Chips { amount }
            | Effect::Mult { amount }
            | Effect::Dollars { amount }
            | Effect::Grow { amount, .. } => {
                if !amount.is_finite() {
                    return Err(field_err(
                        &format!("{ep}.amount"),
                        "must be a finite number",
                    ));
                }
            }
            Effect::Xmult { amount } => {
                if !amount.is_finite() {
                    return Err(field_err(
                        &format!("{ep}.amount"),
                        "must be a finite number",
                    ));
                }
                if *amount <= 0.0 {
                    return Err(field_err(&format!("{ep}.amount"), "must be > 0"));
                }
            }
            Effect::Repetitions { amount } => {
                if !(1..=10).contains(amount) {
                    return Err(field_err(&format!("{ep}.amount"), "must be 1..10"));
                }
            }
            Effect::Reset { .. } | Effect::GiveStored { .. } => {}
        }
    }
    Ok(())
}

fn auto_description(j: &CustomJoker) -> Vec<String> {
    let mut lines = Vec::new();
    // `#1#` is always `G.GAME.probabilities.normal`. Each chance is `#2#`, `#3#`, ...
    let mut slot = 2u32;
    for rule in &j.rules {
        let effects = rule
            .effects
            .iter()
            .map(describe_effect)
            .collect::<Vec<_>>()
            .join(", ");
        let mut conds = Vec::new();
        for c in &rule.conditions {
            conds.push(describe_condition(c, &mut slot));
        }
        lines.push(effects);
        let phrase = trigger_phrase(rule.trigger);
        if conds.is_empty() {
            lines.push(phrase.to_string());
        } else {
            lines.push(format!("{phrase} if {}", conds.join(" and ")));
        }
    }
    // `#1#` is the probability. Chance odds take the next slots. Counters
    // follow, in chips, mult, xmult, dollars order.
    let mut slot = 2 + chance_count(j);
    for stat in Stat::each() {
        if joker_uses_stat(j, stat) {
            lines.push(currently_line(stat, slot));
            slot += 1;
        }
    }
    lines
}

fn chance_count(j: &CustomJoker) -> u32 {
    j.rules
        .iter()
        .flat_map(|r| &r.conditions)
        .filter(|c| matches!(c, Condition::Chance { .. }))
        .count() as u32
}

fn joker_uses_stat(j: &CustomJoker, stat: Stat) -> bool {
    j.rules
        .iter()
        .flat_map(|r| &r.effects)
        .any(|e| e.scale_stat() == Some(stat))
}

fn trigger_phrase(t: Trigger) -> &'static str {
    match t {
        Trigger::HandScored => "when a hand is scored",
        Trigger::CardScored => "when a card is scored",
        Trigger::CardHeld => "when a held card is scored",
        Trigger::RetriggerScored => "retrigger a scored card",
        Trigger::CardDiscarded => "when a card is discarded",
        Trigger::BlindSelected => "when a blind is selected",
        Trigger::EndOfRound => "at end of round",
        Trigger::BeforeScoring => "before the hand scores",
    }
}

fn describe_effect(e: &Effect) -> String {
    match e {
        Effect::Chips { amount } => {
            format!("{{C:chips}}{}{{}} Chips", signed_amount(*amount))
        }
        Effect::Mult { amount } => format!("{{C:mult}}{}{{}} Mult", signed_amount(*amount)),
        Effect::Xmult { amount } => {
            format!("{{X:mult,C:white}}X{}{{}} Mult", format_number(*amount))
        }
        Effect::Dollars { amount } => {
            format!("{{C:money}}{}{{}}", signed_dollars(*amount))
        }
        Effect::Repetitions { amount } => {
            let word = if *amount == 1 { "time" } else { "times" };
            format!("Retrigger {{C:attention}}{amount}{{}} {word}")
        }
        Effect::Grow { stat, amount } => match stat {
            Stat::Chips => format!(
                "This Joker gains {{C:chips}}{}{{}} Chips",
                signed_amount(*amount)
            ),
            Stat::Mult => format!(
                "This Joker gains {{C:mult}}{}{{}} Mult",
                signed_amount(*amount)
            ),
            Stat::Xmult => {
                let word = if *amount < 0.0 { "loses" } else { "gains" };
                format!(
                    "This Joker {word} {{X:mult,C:white}}X{}{{}} Mult",
                    format_number(amount.abs())
                )
            }
            Stat::Dollars => format!(
                "This Joker gains {{C:money}}{}{{}}",
                signed_dollars(*amount)
            ),
        },
        Effect::Reset { stat } => match stat {
            Stat::Chips => "Resets its {C:chips}Chips{}".into(),
            Stat::Mult => "Resets its {C:mult}Mult{}".into(),
            Stat::Xmult => "Resets its {X:mult,C:white}XMult{}".into(),
            Stat::Dollars => "Resets its {C:money}money{}".into(),
        },
        Effect::GiveStored { stat } => match stat {
            Stat::Chips => "Gives its {C:chips}Chips{}".into(),
            Stat::Mult => "Gives its {C:mult}Mult{}".into(),
            Stat::Xmult => "Gives its {X:mult,C:white}XMult{}".into(),
            Stat::Dollars => "Gives its {C:money}money{}".into(),
        },
    }
}

fn currently_line(stat: Stat, slot: u32) -> String {
    match stat {
        Stat::Chips => {
            format!("{{C:inactive}}(Currently {{C:chips}}+#{slot}#{{C:inactive}} Chips){{}}")
        }
        Stat::Mult => {
            format!("{{C:inactive}}(Currently {{C:mult}}+#{slot}#{{C:inactive}} Mult){{}}")
        }
        Stat::Xmult => {
            format!("{{C:inactive}}(Currently {{X:mult,C:white}}X#{slot}#{{C:inactive}} Mult){{}}")
        }
        Stat::Dollars => {
            format!("{{C:inactive}}(Currently {{C:money}}$#{slot}#{{C:inactive}}){{}}")
        }
    }
}

fn signed_amount(n: f64) -> String {
    if n < 0.0 {
        format!("-{}", format_number(-n))
    } else {
        format!("+{}", format_number(n))
    }
}

fn signed_dollars(n: f64) -> String {
    if n < 0.0 {
        format!("-${}", format_number(-n))
    } else {
        format!("+${}", format_number(n))
    }
}

fn describe_condition(c: &Condition, slot: &mut u32) -> String {
    match c {
        Condition::HandType { hand, mode } => {
            let how = match mode {
                HandMode::Is => "is",
                HandMode::Contains => "contains",
            };
            format!("played hand {how} a {{C:attention}}{}{{}}", hand.as_str())
        }
        Condition::CardSuit { suit } => {
            format!("card is {{C:attention}}{}{{}}", suit.as_str())
        }
        Condition::CardRank { ranks } => {
            let names = ranks
                .iter()
                .map(|r| rank_name(*r))
                .collect::<Vec<_>>()
                .join(", ");
            format!("rank is {{C:attention}}{names}{{}}")
        }
        Condition::CardFace => "card is a {C:attention}face{} card".into(),
        Condition::HandSize { op, n } => match op {
            SizeOp::Lte => format!("{n} or fewer cards played"),
            SizeOp::Gte => format!("{n} or more cards played"),
        },
        Condition::NoDiscardsLeft => "no discards left".into(),
        Condition::Chance { .. } => {
            let n = *slot;
            *slot += 1;
            format!("{{C:green}}#1# in #{n}#{{}} chance")
        }
    }
}

fn rank_name(r: u8) -> String {
    match r {
        11 => "J".into(),
        12 => "Q".into(),
        13 => "K".into(),
        14 => "A".into(),
        n => n.to_string(),
    }
}

struct Bucket {
    conditions: Vec<Condition>,
    /// 1-based `odds_N` index parallel to `conditions` (`None` when not a chance).
    odds: Vec<Option<usize>>,
    chips: f64,
    has_chips: bool,
    mult: f64,
    has_mult: bool,
    xmult: f64,
    has_xmult: bool,
    dollars: f64,
    has_dollars: bool,
    reps: u32,
    has_reps: bool,
    /// Grow / reset / give_stored in rule order. Not collapsed, so a grow
    /// that sits before a give is applied first.
    ops: Vec<ScaleOp>,
}

#[derive(Clone, Debug)]
enum ScaleOp {
    Grow(Stat, f64),
    Reset(Stat),
    Give(Stat),
}

impl Bucket {
    fn new(rule: &Rule, odds: &[Option<usize>]) -> Self {
        let mut b = Self {
            conditions: rule.conditions.clone(),
            odds: odds.to_vec(),
            chips: 0.0,
            has_chips: false,
            mult: 0.0,
            has_mult: false,
            xmult: 1.0,
            has_xmult: false,
            dollars: 0.0,
            has_dollars: false,
            reps: 0,
            has_reps: false,
            ops: Vec::new(),
        };
        b.absorb(rule);
        b
    }

    fn has_mutate(&self) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op, ScaleOp::Grow(_, _) | ScaleOp::Reset(_)))
    }

    fn has_give(&self) -> bool {
        self.ops.iter().any(|op| matches!(op, ScaleOp::Give(_)))
    }

    fn absorb(&mut self, rule: &Rule) {
        for e in &rule.effects {
            match e {
                Effect::Chips { amount } => {
                    self.chips += amount;
                    self.has_chips = true;
                }
                Effect::Mult { amount } => {
                    self.mult += amount;
                    self.has_mult = true;
                }
                Effect::Xmult { amount } => {
                    if !self.has_xmult {
                        self.xmult = 1.0;
                        self.has_xmult = true;
                    }
                    self.xmult *= amount;
                }
                Effect::Dollars { amount } => {
                    self.dollars += amount;
                    self.has_dollars = true;
                }
                Effect::Repetitions { amount } => {
                    self.reps = self.reps.saturating_add(*amount);
                    self.has_reps = true;
                }
                Effect::Grow { stat, amount } => self.ops.push(ScaleOp::Grow(*stat, *amount)),
                Effect::Reset { stat } => self.ops.push(ScaleOp::Reset(*stat)),
                Effect::GiveStored { stat } => self.ops.push(ScaleOp::Give(*stat)),
            }
        }
    }
}

fn chance_table(j: &CustomJoker) -> (Vec<u32>, Vec<Vec<Option<usize>>>) {
    let mut values = Vec::new();
    let mut rows = Vec::new();
    for rule in &j.rules {
        let mut row = Vec::new();
        for c in &rule.conditions {
            if let Condition::Chance { one_in } = c {
                values.push(*one_in);
                row.push(Some(values.len()));
            } else {
                row.push(None);
            }
        }
        rows.push(row);
    }
    (values, rows)
}

fn merge_rules(j: &CustomJoker) -> Vec<(Trigger, Vec<Bucket>)> {
    let (_, rows) = chance_table(j);
    let mut groups: Vec<(Trigger, Vec<Bucket>)> = Vec::new();
    for (ri, rule) in j.rules.iter().enumerate() {
        if let Some((_, buckets)) = groups.iter_mut().find(|(t, _)| *t == rule.trigger) {
            if let Some(b) = buckets.iter_mut().find(|b| b.conditions == rule.conditions) {
                b.absorb(rule);
            } else {
                buckets.push(Bucket::new(rule, &rows[ri]));
            }
        } else {
            groups.push((rule.trigger, vec![Bucket::new(rule, &rows[ri])]));
        }
    }
    groups
}

fn cond_src(c: &Condition, odds: Option<usize>, seed_prefix: &str) -> String {
    match c {
        Condition::HandType { hand, mode } => match mode {
            HandMode::Is => format!("context.scoring_name == {}", lua_quote(hand.as_str())),
            HandMode::Contains => format!(
                "context.poker_hands and context.poker_hands[{}] and next(context.poker_hands[{}])",
                lua_quote(hand.as_str()),
                lua_quote(hand.as_str())
            ),
        },
        Condition::CardSuit { suit } => format!("c:is_suit({})", lua_quote(suit.as_str())),
        Condition::CardRank { ranks } => {
            let parts: Vec<String> = ranks.iter().map(|r| format!("c:get_id() == {r}")).collect();
            if parts.len() == 1 {
                parts[0].clone()
            } else {
                parts.join(" or ")
            }
        }
        Condition::CardFace => "c:is_face()".into(),
        Condition::HandSize { op, n } => {
            let op = match op {
                SizeOp::Lte => "<=",
                SizeOp::Gte => ">=",
            };
            format!("#context.full_hand {op} {n}")
        }
        Condition::NoDiscardsLeft => "G.GAME.current_round.discards_left == 0".into(),
        Condition::Chance { .. } => {
            let i = odds.unwrap_or(1);
            let seed = lua_quote(&format!("{seed_prefix}_{i}"));
            format!(
                "SMODS.pseudorandom_probability(card, {seed}, 1, card.ability.extra.odds_{i})"
            )
        }
    }
}

fn conds_src(b: &Bucket, seed_prefix: &str) -> String {
    b.conditions
        .iter()
        .zip(b.odds.iter())
        .map(|(c, odds)| format!("({})", cond_src(c, *odds, seed_prefix)))
        .collect::<Vec<_>>()
        .join(" and ")
}

fn context_test(t: Trigger) -> &'static str {
    match t {
        Trigger::HandScored => "context.joker_main",
        Trigger::CardScored => "context.individual and context.cardarea == G.play",
        Trigger::CardHeld => {
            "context.individual and context.cardarea == G.hand and not context.end_of_round"
        }
        Trigger::RetriggerScored => "context.repetition and context.cardarea == G.play",
        Trigger::CardDiscarded => "context.discard",
        Trigger::BlindSelected => "context.setting_blind",
        Trigger::BeforeScoring => "context.before",
        Trigger::EndOfRound => {
            "context.end_of_round and context.main_eval and not context.blueprint"
        }
    }
}

fn stat_colour(stat: Stat) -> &'static str {
    match stat {
        Stat::Chips => "G.C.CHIPS",
        Stat::Mult | Stat::Xmult => "G.C.MULT",
        Stat::Dollars => "G.C.MONEY",
    }
}

fn emit_under_conds(
    buf: &mut Buf,
    indent: usize,
    b: &Bucket,
    seed_prefix: &str,
    emit: impl FnOnce(&mut Buf, usize),
) {
    if b.conditions.is_empty() {
        emit(buf, indent);
    } else {
        buf.line(indent, &format!("if {} then", conds_src(b, seed_prefix)));
        emit(buf, indent + 1);
        buf.line(indent, "end");
    }
}

fn emit_mutate(buf: &mut Buf, indent: usize, b: &Bucket, j: &CustomJoker) {
    for op in &b.ops {
        match op {
            ScaleOp::Grow(stat, amount) => {
                let field = stat.extra_field();
                buf.line(
                    indent,
                    &format!(
                        "card.ability.extra.{field} = card.ability.extra.{field} + {}",
                        lua_amount(*amount)
                    ),
                );
                buf.line(indent, "ret.message = localize('k_upgrade_ex')");
                buf.line(indent, &format!("ret.colour = {}", stat_colour(*stat)));
            }
            ScaleOp::Reset(stat) => {
                let field = stat.extra_field();
                let start = j.stored.get(*stat).unwrap_or(0.0);
                buf.line(
                    indent,
                    &format!("card.ability.extra.{field} = {}", lua_amount(start)),
                );
                buf.line(indent, "ret.message = localize('k_reset')");
                buf.line(indent, &format!("ret.colour = {}", stat_colour(*stat)));
            }
            ScaleOp::Give(_) => {}
        }
    }
}

fn emit_give(buf: &mut Buf, indent: usize, b: &Bucket) {
    for op in &b.ops {
        let ScaleOp::Give(stat) = op else {
            continue;
        };
        let field = stat.extra_field();
        buf.line(indent, "do");
        buf.line(indent + 1, &format!("local v = card.ability.extra.{field}"));
        let (guard, apply) = match stat {
            Stat::Xmult => ("if v > 1 then", "ret.xmult = (ret.xmult or 1) * v"),
            Stat::Chips => ("if v ~= 0 then", "ret.chips = (ret.chips or 0) + v"),
            Stat::Mult => ("if v ~= 0 then", "ret.mult = (ret.mult or 0) + v"),
            Stat::Dollars => ("if v ~= 0 then", "ret.dollars = (ret.dollars or 0) + v"),
        };
        buf.line(indent + 1, guard);
        buf.line(indent + 2, apply);
        buf.line(indent + 1, "end");
        buf.line(indent, "end");
    }
}

fn emit_score_effects(buf: &mut Buf, indent: usize, b: &Bucket) {
    if b.has_chips {
        buf.line(
            indent,
            &format!("ret.chips = (ret.chips or 0) + {}", lua_amount(b.chips)),
        );
    }
    if b.has_mult {
        buf.line(
            indent,
            &format!("ret.mult = (ret.mult or 0) + {}", lua_amount(b.mult)),
        );
    }
    if b.has_xmult {
        buf.line(
            indent,
            &format!("ret.xmult = (ret.xmult or 1) * {}", lua_amount(b.xmult)),
        );
    }
    if b.has_dollars {
        buf.line(
            indent,
            &format!(
                "ret.dollars = (ret.dollars or 0) + {}",
                lua_amount(b.dollars)
            ),
        );
    }
}

fn emit_calculate(
    buf: &mut Buf,
    groups: &[(Trigger, Vec<Bucket>)],
    seed_prefix: &str,
    j: &CustomJoker,
) {
    buf.line(1, "calculate = function(self, card, context)");
    for (trigger, buckets) in groups {
        let mutate = buckets.iter().any(Bucket::has_mutate);
        if *trigger == Trigger::EndOfRound && !mutate {
            continue;
        }
        if *trigger != Trigger::EndOfRound && *trigger != Trigger::RetriggerScored && !mutate {
            let any_score = buckets
                .iter()
                .any(|b| b.has_chips || b.has_mult || b.has_xmult || b.has_dollars || b.has_give());
            if !any_score && buckets.iter().all(|b| !b.has_reps) {
                continue;
            }
        }
        buf.line(2, &format!("if {} then", context_test(*trigger)));
        let inner = if trigger.needs_card() { 4 } else { 3 };
        if trigger.needs_card() {
            buf.line(3, "local c = context.other_card");
            buf.line(3, "if c then");
        }
        if *trigger == Trigger::RetriggerScored {
            buf.line(inner, "local reps = 0");
            for b in buckets {
                emit_under_conds(buf, inner, b, seed_prefix, |buf, at| {
                    buf.line(at, &format!("reps = reps + {}", b.reps));
                });
            }
            buf.line(inner, "if reps > 0 then return { repetitions = reps } end");
        } else {
            buf.line(inner, "local ret = {}");
            if mutate {
                // end_of_round already requires `not context.blueprint`.
                let guard = *trigger != Trigger::EndOfRound;
                if guard {
                    buf.line(inner, "if not context.blueprint then");
                }
                let at = if guard { inner + 1 } else { inner };
                for b in buckets {
                    emit_under_conds(buf, at, b, seed_prefix, |buf, line| {
                        emit_mutate(buf, line, b, j);
                    });
                }
                if guard {
                    buf.line(inner, "end");
                }
            }
            if *trigger != Trigger::EndOfRound {
                for b in buckets {
                    emit_under_conds(buf, inner, b, seed_prefix, |buf, at| {
                        emit_score_effects(buf, at, b);
                        emit_give(buf, at, b);
                    });
                }
            }
            buf.line(inner, "if next(ret) then return ret end");
        }
        if trigger.needs_card() {
            buf.line(3, "end");
        }
        buf.line(2, "end");
    }
    buf.line(1, "end,");
}

fn bucket_pays(b: &Bucket) -> bool {
    b.has_dollars
        || b.ops
            .iter()
            .any(|op| matches!(op, ScaleOp::Give(Stat::Dollars)))
}

fn emit_dollar_bonus(buf: &mut Buf, buckets: &[Bucket], seed_prefix: &str) {
    buf.line(1, "calc_dollar_bonus = function(self, card)");
    buf.line(2, "local d = 0");
    for b in buckets {
        if !bucket_pays(b) {
            continue;
        }
        emit_under_conds(buf, 2, b, seed_prefix, |buf, at| {
            if b.has_dollars {
                buf.line(at, &format!("d = d + {}", lua_amount(b.dollars)));
            }
            for op in &b.ops {
                if matches!(op, ScaleOp::Give(Stat::Dollars)) {
                    buf.line(at, "do");
                    buf.line(at + 1, "local v = card.ability.extra.s_dollars");
                    buf.line(at + 1, "if v ~= 0 then");
                    buf.line(at + 2, "d = d + v");
                    buf.line(at + 1, "end");
                    buf.line(at, "end");
                }
            }
        });
    }
    // Positive payout matches the spec snippet. A zero total returns nothing.
    buf.line(2, "if d > 0 then return d end");
    buf.line(1, "end,");
}

pub(super) fn emit_joker(buf: &mut Buf, m: &CreatorMod, j: &CustomJoker) {
    let atlas = format!("j_{}", j.key);
    buf.line(
        0,
        &format!(
            "SMODS.Atlas {{ key = {}, path = {}, px = 71, py = 95 }}",
            lua_quote(&atlas),
            lua_quote(&format!("{atlas}.png"))
        ),
    );
    buf.line(0, "");
    buf.line(0, "SMODS.Joker {");
    buf.line(1, &format!("key = {},", lua_quote(&j.key)));
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(&j.name)));
    buf.line(2, "text = {");
    if j.description.is_empty() {
        buf.line(3, "\"\",");
    } else {
        for line in &j.description {
            buf.line(3, &format!("{},", lua_quote(line)));
        }
    }
    buf.line(2, "},");
    buf.line(1, "},");
    buf.line(
        1,
        &format!("rarity = {},", rarity_lua(&m.prefix, &j.rarity)),
    );
    buf.line(1, &format!("cost = {},", j.cost));
    buf.line(1, &format!("atlas = {},", lua_quote(&atlas)));
    buf.line(1, "pos = { x = 0, y = 0 },");
    buf.line(
        1,
        &format!("blueprint_compat = {},", lua_bool(j.blueprint_compat)),
    );
    buf.line(
        1,
        &format!("eternal_compat = {},", lua_bool(j.eternal_compat)),
    );
    buf.line(
        1,
        &format!("perishable_compat = {},", lua_bool(j.perishable_compat)),
    );
    buf.line(1, "unlocked = true,");
    buf.line(1, "discovered = true,");

    let extra = extra_fields(j);
    if !extra.is_empty() {
        buf.line(
            1,
            &format!("config = {{ extra = {{ {} }} }},", extra.join(", ")),
        );
    }
    let vars = loc_var_exprs(j);
    if !vars.is_empty() {
        buf.line(1, "loc_vars = function(self, info_queue, card)");
        buf.line(2, &format!("return {{ vars = {{ {} }} }}", vars.join(", ")));
        buf.line(1, "end,");
    }

    let groups = merge_rules(j);
    let seed_prefix = format!("{}_{}", m.prefix, j.key);
    let has_calc = groups.iter().any(|(t, buckets)| {
        if *t == Trigger::EndOfRound {
            buckets.iter().any(Bucket::has_mutate)
        } else {
            true
        }
    });
    if has_calc {
        emit_calculate(buf, &groups, &seed_prefix, j);
    }
    if let Some((_, buckets)) = groups.iter().find(|(t, _)| *t == Trigger::EndOfRound)
        && buckets.iter().any(bucket_pays)
    {
        emit_dollar_bonus(buf, buckets, &seed_prefix);
    }
    buf.line(0, "}");
}

fn rarity_lua(prefix: &str, rarity: &JokerRarity) -> String {
    match rarity {
        JokerRarity::Vanilla(n) => n.to_string(),
        JokerRarity::Custom(key) => lua_quote(&format!("{prefix}_{key}")),
    }
}

fn extra_fields(j: &CustomJoker) -> Vec<String> {
    let (chances, _) = chance_table(j);
    let mut parts = Vec::new();
    for (i, n) in chances.iter().enumerate() {
        parts.push(format!("odds_{} = {n}", i + 1));
    }
    for stat in Stat::each() {
        if let Some(v) = j.stored.get(stat) {
            parts.push(format!("{} = {}", stat.extra_field(), lua_amount(v)));
        }
    }
    parts
}

fn loc_var_exprs(j: &CustomJoker) -> Vec<String> {
    let (chances, _) = chance_table(j);
    let mut rest = Vec::new();
    for i in 1..=chances.len() {
        rest.push(format!("card.ability.extra.odds_{i}"));
    }
    for stat in Stat::each() {
        if joker_uses_stat(j, stat) {
            rest.push(format!("card.ability.extra.{}", stat.extra_field()));
        }
    }
    if rest.is_empty() {
        return Vec::new();
    }
    let mut out = vec!["(G.GAME and G.GAME.probabilities.normal or 1)".to_string()];
    out.append(&mut rest);
    out
}
