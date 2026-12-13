//! Shared Lua string and buffer helpers used by every item kind.
//!
//! `lua_quote` is the only escaper. Numbers go through `format_number`, which
//! never emits `nan` or `inf`.

/// Quote `s` as a Lua `"..."` string. Every user string in generated Lua goes
/// through this, so quotes, backslashes, newlines and control characters cannot
/// break out of the literal. `]]` needs no special case inside quotes.
pub fn lua_quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let n = c as u32;
                out.push_str(&format!("\\{n:03}"));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Plain decimal. Whole numbers have no `.0`. Never emits `nan` or `inf`.
pub(super) fn format_number(n: f64) -> String {
    if !n.is_finite() || n == 0.0 {
        return "0".into();
    }
    let rounded = n.round();
    if (n - rounded).abs() < 1e-9 && rounded.abs() < 1e15 {
        return format!("{}", rounded as i64);
    }
    let mut s = format!("{n:.8}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s.is_empty() || s == "-" {
        "0".into()
    } else {
        s
    }
}

pub(super) fn lua_amount(n: f64) -> String {
    let s = format_number(n);
    if s.starts_with('-') {
        format!("({s})")
    } else {
        s
    }
}

pub(super) struct Buf {
    pub(super) s: String,
}

impl Buf {
    pub(super) fn line(&mut self, indent: usize, text: &str) {
        for _ in 0..indent {
            self.s.push_str("  ");
        }
        self.s.push_str(text);
        self.s.push('\n');
    }
}

pub(super) fn lua_bool(v: bool) -> &'static str {
    if v { "true" } else { "false" }
}

pub(super) fn emit_loc_text(buf: &mut Buf, name: &str, lines: &[String]) {
    buf.line(1, "loc_txt = {");
    buf.line(2, &format!("name = {},", lua_quote(name)));
    buf.line(2, "text = {");
    if lines.is_empty() {
        buf.line(3, "\"\",");
    } else {
        for line in lines {
            buf.line(3, &format!("{},", lua_quote(line)));
        }
    }
    buf.line(2, "},");
    buf.line(1, "},");
}
