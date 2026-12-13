//! Hand-written Lua in creator projects (the code view).
//!
//! Every item kind with a key can carry an [`ItemCode`]:
//!
//! - `fields`: extra entries put inside the item's `SMODS.X { ... }` table.
//!   A field with the same name as one the blocks make replaces it, so
//!   writing your own `calculate = function(...)` takes over from the blocks.
//! - `after`: Lua run once, right after the item is registered. `obj` is the
//!   object `SMODS.X` returned (Steamodded's `GameObject:__call` returns it,
//!   or nil when the key was a duplicate).
//! - `lua`: the whole item, hand-written ("ejected"). The blocks are ignored
//!   and this text ships as-is.
//!
//! Plus one mod-wide chunk, [`CreatorMod::custom_lua`], that runs before every
//! item (helpers, hooks).
//!
//! When an item has no hand-written code its Lua is byte-for-byte what the
//! generator made before this module existed, so installed mods don't go
//! "outdated".
//!
//! Syntax checking uses full_moon (Lua 5.1 + LuaJIT + `goto`), which is close
//! to what LÖVE's LuaJIT accepts.

use std::collections::HashSet;

use full_moon::LuaVersion;
use full_moon::ast::{Expression, Field, LastStmt};
use serde::{Deserialize, Serialize};

use super::lua::Buf;
use super::{CreatorMod, Error, Result, field_err, normalise};

/// Longest hand-written chunk we keep (per slot).
const MAX_CODE_BYTES: usize = 256 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct ItemCode {
    /// Extra fields inside the item's `SMODS.X { ... }` table.
    pub fields: String,
    /// Lua run right after the item is made. `obj` is the item.
    pub after: String,
    /// The whole item, hand-written. `Some` means the blocks are ignored.
    pub lua: Option<String>,
}

impl ItemCode {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.after.is_empty() && self.lua.is_none()
    }

    fn has_addons(&self) -> bool {
        !self.fields.trim().is_empty() || !self.after.trim().is_empty()
    }
}

/// Which kind of chunk a piece of code is, so errors point at the right line.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CodeSlot {
    /// A whole chunk: mod-wide code, or an ejected item.
    Chunk,
    /// Table fields (`name = value,` lines).
    Fields,
    /// Statements run with `obj` in scope.
    After,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct LuaProblem {
    /// 1-based, in the text the person typed.
    pub line: usize,
    /// 1-based.
    pub col: usize,
    pub message: String,
}

impl LuaProblem {
    fn describe(&self) -> String {
        format!("line {}: {}", self.line, self.message)
    }
}

/// The Lua for one item: what the blocks make, and what ships.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ItemLua {
    /// Blocks only, no hand-written code.
    pub generated: String,
    /// What goes in main.lua for this item.
    pub current: String,
}

// ---------------------------------------------------------------------------
// Checking
// ---------------------------------------------------------------------------

fn version() -> LuaVersion {
    LuaVersion::lua51().with_luajit().with_lua52()
}

/// Syntax-check `code` as `slot`. Empty means fine.
pub fn check_lua(code: &str, slot: CodeSlot) -> Vec<LuaProblem> {
    if code.trim().is_empty() {
        return Vec::new();
    }
    let (wrapped, offset) = match slot {
        CodeSlot::Chunk => (code.to_string(), 0),
        CodeSlot::Fields => (format!("return {{\n{code}\n}}"), 1),
        CodeSlot::After => (format!("return function(obj)\n{code}\nend"), 1),
    };
    let lines = code.lines().count().max(1);
    let result = full_moon::parse_fallible(&wrapped, version());
    let mut out: Vec<LuaProblem> = Vec::new();
    for e in result.errors() {
        let (start, _) = e.range();
        let raw_line = start.line();
        let (line, col) = if raw_line <= offset {
            (1, 1)
        } else if raw_line - offset > lines {
            // the wrapper's closing line: something was left open
            (
                lines,
                code.lines().last().map_or(1, |l| l.chars().count() + 1),
            )
        } else {
            (raw_line - offset, start.character().max(1))
        };
        let message = tidy_message(&e.error_message(), slot);
        if out.iter().any(|p| p.line == line && p.message == message) {
            continue;
        }
        out.push(LuaProblem { line, col, message });
        if out.len() >= 20 {
            break;
        }
    }
    out
}

fn tidy_message(raw: &str, slot: CodeSlot) -> String {
    let mut msg = raw.trim().to_string();
    if let Some(rest) = msg.strip_prefix("error occurred while creating ast: ") {
        msg = rest.to_string();
    }
    if slot == CodeSlot::Fields && msg.contains("expected `}`") {
        msg.push_str(" (fields need a comma between them)");
    }
    msg
}

/// Top-level `name = ...` keys in a fields chunk. Unparseable input gives none.
fn field_names(fields: &str) -> Vec<String> {
    let wrapped = format!("return {{\n{fields}\n}}");
    let Ok(ast) = full_moon::parse_fallible(&wrapped, version()).into_result() else {
        return Vec::new();
    };
    let Some(LastStmt::Return(ret)) = ast.nodes().last_stmt() else {
        return Vec::new();
    };
    let Some(Expression::TableConstructor(table)) = ret.returns().iter().next() else {
        return Vec::new();
    };
    table
        .fields()
        .iter()
        .filter_map(|f| match f {
            Field::NameKey { key, .. } => Some(key.token().to_string()),
            Field::ExpressionKey { key, .. } => match key.as_ref() {
                Expression::String(s) => {
                    let t = s.token().to_string();
                    Some(t.trim_matches(|c| c == '"' || c == '\'').to_string())
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Emitting
// ---------------------------------------------------------------------------

/// Run `emit` for one item and add its hand-written code.
pub(super) fn emit_with_code(buf: &mut Buf, code: &ItemCode, emit: impl FnOnce(&mut Buf)) {
    if let Some(lua) = &code.lua {
        buf.s.push_str(lua.trim_end());
        buf.s.push('\n');
        return;
    }
    if !code.has_addons() {
        emit(buf);
        return;
    }
    let mut tmp = Buf { s: String::new() };
    emit(&mut tmp);
    buf.s.push_str(&apply_addons(&tmp.s, code));
}

/// Where the item's main `SMODS.X {` table opens and closes, by line.
fn main_table(lines: &[String]) -> Option<(usize, usize)> {
    let close = lines.iter().rposition(|l| l == "}")?;
    let open = lines[..close]
        .iter()
        .rposition(|l| l.starts_with("SMODS.") && l.ends_with('{'))?;
    Some((open, close))
}

fn indent_of(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

/// `name` when `line` starts a top-level field (`  name = ...`).
fn field_start(line: &str) -> Option<&str> {
    if indent_of(line) != 2 {
        return None;
    }
    let rest = &line[2..];
    let name_len = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    if name_len == 0 || rest.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    let after = rest[name_len..].trim_start();
    (after.starts_with('=') && !after.starts_with("==")).then(|| &rest[..name_len])
}

/// Indent hand-written code to sit inside generated code, unless it has a
/// long string or comment, whose contents indenting would change.
fn indented(code: &str, by: usize) -> Vec<String> {
    let keep = code.contains("[[") || code.contains("[=");
    let pad = " ".repeat(by);
    code.trim_end()
        .lines()
        .map(|l| {
            if keep || l.trim().is_empty() {
                l.to_string()
            } else {
                format!("{pad}{l}")
            }
        })
        .collect()
}

fn apply_addons(generated: &str, code: &ItemCode) -> String {
    let mut lines: Vec<String> = generated.lines().map(str::to_string).collect();
    let Some((open, mut close)) = main_table(&lines) else {
        // Every emitter ends with a `SMODS.X { ... }` table; if one ever
        // doesn't, ship the blocks untouched rather than guess.
        return generated.to_string();
    };

    if !code.fields.trim().is_empty() {
        // drop generated top-level fields the person replaces (never `key`)
        let replaced: HashSet<String> = field_names(&code.fields)
            .into_iter()
            .filter(|k| k != "key")
            .collect();
        if !replaced.is_empty() {
            let mut i = open + 1;
            while i < close {
                let line = &lines[i];
                let starts_field = field_start(line).is_some_and(|name| replaced.contains(name));
                if starts_field {
                    let mut end = i + 1;
                    while end < close
                        && (lines[end].trim().is_empty()
                            || indent_of(&lines[end]) > 2
                            || field_start(&lines[end]).is_none()
                                && !lines[end].trim_start().starts_with("--"))
                    {
                        end += 1;
                    }
                    lines.drain(i..end);
                    close -= end - i;
                } else {
                    i += 1;
                }
            }
        }
        // the field before ours needs a separator
        if let Some(prev) = (open + 1..close)
            .rev()
            .find(|&i| !lines[i].trim().is_empty() && !lines[i].trim_start().starts_with("--"))
        {
            let t = lines[prev].trim_end();
            if !t.ends_with(',') && !t.ends_with(';') && !t.ends_with('{') {
                lines[prev] = format!("{t},");
            }
        }
        let mut add = vec!["  -- your fields".to_string()];
        add.extend(indented(&code.fields, 2));
        let n = add.len();
        lines.splice(close..close, add);
        close += n;
    }

    if code.after.trim().is_empty() {
        let mut s = lines.join("\n");
        s.push('\n');
        return s;
    }

    let mut out = String::from("do\n");
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            out.push('\n');
            continue;
        }
        out.push_str("  ");
        if i == open {
            out.push_str("local obj = ");
        }
        out.push_str(line);
        out.push('\n');
        if i == close {
            break;
        }
    }
    out.push_str("  if obj then\n    -- your code\n");
    for line in indented(&code.after, 4) {
        out.push_str(&line);
        out.push('\n');
    }
    out.push_str("  end\nend\n");
    out
}

// ---------------------------------------------------------------------------
// Items
// ---------------------------------------------------------------------------

/// `(list name, index, key, code)` for every item that can carry code.
pub(super) fn code_items(m: &CreatorMod) -> Vec<(&'static str, usize, &str, &ItemCode)> {
    let mut out = Vec::new();
    macro_rules! add {
        ($list:literal, $field:ident) => {
            for (i, x) in m.$field.iter().enumerate() {
                out.push(($list, i, x.key.as_str(), &x.code));
            }
        };
    }
    add!("rarities", rarities);
    add!("consumable_types", consumable_types);
    add!("jokers", jokers);
    add!("consumables", consumables);
    add!("decks", decks);
    add!("vouchers", vouchers);
    add!("challenges", challenges);
    add!("tags", tags);
    add!("blinds", blinds);
    add!("boosters", boosters);
    add!("enhancements", enhancements);
    add!("seals", seals);
    add!("editions", editions);
    add!("suits", suits);
    out
}

fn code_items_mut(m: &mut CreatorMod) -> Vec<(&'static str, &mut ItemCode)> {
    let mut out: Vec<(&'static str, &mut ItemCode)> = Vec::new();
    macro_rules! add {
        ($list:literal, $field:ident) => {
            for x in m.$field.iter_mut() {
                out.push(($list, &mut x.code));
            }
        };
    }
    add!("rarities", rarities);
    add!("consumable_types", consumable_types);
    add!("jokers", jokers);
    add!("consumables", consumables);
    add!("decks", decks);
    add!("vouchers", vouchers);
    add!("challenges", challenges);
    add!("tags", tags);
    add!("blinds", blinds);
    add!("boosters", boosters);
    add!("enhancements", enhancements);
    add!("seals", seals);
    add!("editions", editions);
    add!("suits", suits);
    out
}

fn tidy_code(path: &str, s: &mut String) -> Result<()> {
    if s.contains('\r') {
        *s = s.replace("\r\n", "\n").replace('\r', "\n");
    }
    if s.contains('\0') {
        return Err(field_err(path, "code can't contain NUL characters"));
    }
    if s.len() > MAX_CODE_BYTES {
        return Err(field_err(path, "code is too long (256 KB max)"));
    }
    if s.trim().is_empty() {
        s.clear();
    }
    Ok(())
}

/// Called from `normalise`: line endings, size limits.
pub(super) fn normalise_code(m: &mut CreatorMod) -> Result<()> {
    tidy_code("custom_lua", &mut m.custom_lua)?;
    let mut counts: std::collections::HashMap<&str, usize> = Default::default();
    for (list, code) in code_items_mut(m) {
        let i = counts.entry(list).or_default();
        let path = format!("{list}[{i}].code");
        *i += 1;
        tidy_code(&format!("{path}.fields"), &mut code.fields)?;
        tidy_code(&format!("{path}.after"), &mut code.after)?;
        if let Some(lua) = &mut code.lua {
            // an ejected item keeps an empty body if that's what was typed
            if lua.contains('\r') {
                *lua = lua.replace("\r\n", "\n").replace('\r', "\n");
            }
            if lua.len() > MAX_CODE_BYTES {
                return Err(field_err(
                    &format!("{path}.lua"),
                    "code is too long (256 KB max)",
                ));
            }
        }
    }
    Ok(())
}

/// Every syntax problem in hand-written code must be fixed before the mod is
/// installed, exported or shared. The first one becomes a field error.
pub(super) fn check_mod_code(m: &CreatorMod) -> Result<()> {
    if let Some(p) = check_lua(&m.custom_lua, CodeSlot::Chunk).first() {
        return Err(field_err("custom_lua", &p.describe()));
    }
    for (list, i, _, code) in code_items(m) {
        let path = format!("{list}[{i}].code");
        let slots = [
            ("fields", code.fields.as_str(), CodeSlot::Fields),
            ("after", code.after.as_str(), CodeSlot::After),
            ("lua", code.lua.as_deref().unwrap_or(""), CodeSlot::Chunk),
        ];
        for (name, text, slot) in slots {
            if let Some(p) = check_lua(text, slot).first() {
                return Err(field_err(&format!("{path}.{name}"), &p.describe()));
            }
        }
    }
    Ok(())
}

/// Last line of defence: the whole main.lua must parse.
pub(super) fn check_main_lua(main_lua: &str) -> Result<()> {
    if let Some(p) = check_lua(main_lua, CodeSlot::Chunk).first() {
        return Err(Error::msg(format!(
            "main.lua doesn't load (line {}): {}. Check your hand-written code.",
            p.line, p.message
        )));
    }
    Ok(())
}

/// Warnings for the build preview.
pub(super) fn code_warnings(m: &CreatorMod) -> Vec<String> {
    let mut out = Vec::new();
    for (_, _, key, code) in code_items(m) {
        if code.lua.is_some() {
            out.push(format!(
                "{key} uses hand-written code, so its blocks are ignored."
            ));
        }
        if field_names(&code.fields).iter().any(|k| k == "key") {
            out.push(format!("{key}: extra fields can't change `key`."));
        }
    }
    out
}

/// The Lua for one item, by list name (`jokers`, `decks`, ...) and key.
pub fn item_lua(m: &CreatorMod, list: &str, key: &str) -> Result<ItemLua> {
    let mut m = m.clone();
    normalise(&mut m)?;
    let (generated, current) = super::emit_item_by_key(&m, list, key)
        .ok_or_else(|| Error::msg(format!("no {list} item with key {key}")))?;
    Ok(ItemLua { generated, current })
}

/// Remix gives a project a new prefix. Rewrite `oldprefix_` in hand-written
/// code where it starts a word, so keys like `"oldprefix_rare"` keep working.
pub(crate) fn rename_prefix(m: &mut CreatorMod, old: &str, new: &str) {
    if old.is_empty() || old == new {
        return;
    }
    let from = format!("{old}_");
    let to = format!("{new}_");
    let fix = |s: &mut String| {
        if !s.contains(&from) {
            return;
        }
        let mut out = String::with_capacity(s.len());
        let mut rest = s.as_str();
        let mut prev: Option<char> = None;
        while let Some(at) = rest.find(&from) {
            let before = &rest[..at];
            let last = before.chars().last().or(prev);
            out.push_str(before);
            let boundary = !last.is_some_and(|c| c.is_alphanumeric());
            out.push_str(if boundary { &to } else { &from });
            prev = from.chars().last();
            rest = &rest[at + from.len()..];
        }
        out.push_str(rest);
        *s = out;
    };
    fix(&mut m.custom_lua);
    for (_, code) in code_items_mut(m) {
        fix(&mut code.fields);
        fix(&mut code.after);
        if let Some(lua) = &mut code.lua {
            fix(lua);
        }
    }
}
