//! Reading and writing the Lua tables Steamodded keeps mod settings in
//! (`config/<mod id>.jkr`, written as `return { ["key"] = value, ... }`).
//! Only plain data is supported: tables, strings, numbers, booleans.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Lua {
    Bool(bool),
    Number(f64),
    String(String),
    Table(Vec<Entry>),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    /// `None` for list items (`{ 1, 2, 3 }`).
    pub key: Option<Key>,
    pub value: Lua,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(untagged)]
pub enum Key {
    Index(i64),
    Name(String),
}

const MAX_DEPTH: usize = 128;

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
}

impl Parser<'_> {
    fn err<T>(&self, what: &str) -> Result<T> {
        Err(Error::msg(format!(
            "can't read these settings ({what} at byte {})",
            self.i
        )))
    }

    fn skip_ws(&mut self) {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"--") {
                self.i += 2;
                if let Some((level, body_start)) = self.match_long_bracket(self.i) {
                    let close = format!("]{}]", "=".repeat(level));
                    let end = find(&self.s[body_start..], close.as_bytes())
                        .map(|p| body_start + p + close.len())
                        .unwrap_or(self.s.len());
                    self.i = end;
                } else {
                    while self.i < self.s.len() && self.s[self.i] != b'\n' {
                        self.i += 1;
                    }
                }
                continue;
            }
            return;
        }
    }

    /// If `s[pos..]` starts with `[=*[`, returns `(level, pos_after_opening_bracket)`.
    fn match_long_bracket(&self, pos: usize) -> Option<(usize, usize)> {
        if self.s.get(pos) != Some(&b'[') {
            return None;
        }
        let mut j = pos + 1;
        while self.s.get(j) == Some(&b'=') {
            j += 1;
        }
        if self.s.get(j) == Some(&b'[') {
            Some((j - pos - 1, j + 1))
        } else {
            None
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.skip_ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn ident(&mut self) -> Option<String> {
        self.skip_ws();
        let start = self.i;
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'_')
        {
            self.i += 1;
        }
        if self.i > start && !self.s[start].is_ascii_digit() {
            Some(String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
        } else {
            self.i = start;
            None
        }
    }

    fn value(&mut self) -> Result<Lua> {
        self.skip_ws();
        match self.s.get(self.i) {
            Some(b'{') => self.table(),
            Some(b'"') | Some(b'\'') => Ok(Lua::String(self.string()?)),
            Some(b'[') if matches!(self.s.get(self.i + 1), Some(b'[') | Some(b'=')) => {
                Ok(Lua::String(self.long_string()?))
            }
            Some(c) if c.is_ascii_digit() || *c == b'-' || *c == b'.' => {
                Ok(Lua::Number(self.number()?))
            }
            _ => match self.ident().as_deref() {
                Some("true") => Ok(Lua::Bool(true)),
                Some("false") => Ok(Lua::Bool(false)),
                _ => self.err("only plain values are supported"),
            },
        }
    }

    fn number(&mut self) -> Result<f64> {
        let start = self.i;
        if self.s[self.i] == b'-' {
            self.i += 1;
            self.skip_ws();
        }
        let num_start = self.i;
        if self.s[self.i..].starts_with(b"0x") || self.s[self.i..].starts_with(b"0X") {
            self.i += 2;
            while self.i < self.s.len() && self.s[self.i].is_ascii_hexdigit() {
                self.i += 1;
            }
            let v = u64::from_str_radix(
                std::str::from_utf8(&self.s[num_start + 2..self.i]).unwrap_or(""),
                16,
            )
            .or_else(|_| self.err("bad number"))? as f64;
            return Ok(if self.s[start] == b'-' { -v } else { v });
        }
        while self.i < self.s.len() {
            let c = self.s[self.i];
            let exp_sign = self.i > num_start
                && (c == b'-' || c == b'+')
                && matches!(self.s[self.i - 1], b'e' | b'E');
            if c.is_ascii_digit() || c == b'.' || c == b'e' || c == b'E' || exp_sign {
                self.i += 1;
            } else {
                break;
            }
        }
        let txt = std::str::from_utf8(&self.s[num_start..self.i]).unwrap_or("");
        let v: f64 = txt.parse().or_else(|_| self.err("bad number"))?;
        if !v.is_finite() {
            return self.err("bad number");
        }
        Ok(if self.s[start] == b'-' { -v } else { v })
    }

    fn string(&mut self) -> Result<String> {
        let q = self.s[self.i];
        self.i += 1;
        let mut out = Vec::new();
        while self.i < self.s.len() {
            let c = self.s[self.i];
            self.i += 1;
            if c == q {
                return Ok(String::from_utf8_lossy(&out).into_owned());
            }
            if c != b'\\' {
                out.push(c);
                continue;
            }
            let Some(&e) = self.s.get(self.i) else { break };
            self.i += 1;
            match e {
                b'n' => out.push(b'\n'),
                b'\n' => {
                    if self.s.get(self.i) == Some(&b'\r') {
                        self.i += 1;
                    }
                    out.push(b'\n');
                }
                b'\r' => {
                    if self.s.get(self.i) == Some(&b'\n') {
                        self.i += 1;
                    }
                    out.push(b'\n');
                }
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'a' => out.push(7),
                b'b' => out.push(8),
                b'f' => out.push(12),
                b'v' => out.push(11),
                b'z' => {
                    while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                        self.i += 1;
                    }
                }
                b'x' => {
                    let Some(hex) = self.s.get(self.i..self.i + 2) else {
                        return self.err("bad escape");
                    };
                    let Ok(hex_str) = std::str::from_utf8(hex) else {
                        return self.err("bad escape");
                    };
                    let Ok(byte) = u8::from_str_radix(hex_str, 16) else {
                        return self.err("bad escape");
                    };
                    self.i += 2;
                    out.push(byte);
                }
                b'0'..=b'9' => {
                    let mut n: u32 = (e - b'0') as u32;
                    for _ in 0..2 {
                        match self.s.get(self.i) {
                            Some(d) if d.is_ascii_digit() => {
                                n = n * 10 + (d - b'0') as u32;
                                self.i += 1;
                            }
                            _ => break,
                        }
                    }
                    if n > 255 {
                        return self.err("bad escape");
                    }
                    out.push(n as u8);
                }
                other => out.push(other),
            }
        }
        self.err("unfinished text")
    }

    fn long_string(&mut self) -> Result<String> {
        let Some((level, body_start)) = self.match_long_bracket(self.i) else {
            return self.err("bad long string");
        };
        self.i = body_start;
        let close = format!("]{}]", "=".repeat(level));
        let Some(p) = find(&self.s[self.i..], close.as_bytes()) else {
            return self.err("unfinished text");
        };
        let mut body = &self.s[self.i..self.i + p];
        if body.starts_with(b"\r\n") || body.starts_with(b"\n\r") {
            body = &body[2..];
        } else if matches!(body.first(), Some(b'\n' | b'\r')) {
            body = &body[1..];
        }
        self.i += p + close.len();
        Ok(String::from_utf8_lossy(body).into_owned())
    }

    fn table(&mut self) -> Result<Lua> {
        if self.depth >= MAX_DEPTH {
            return self.err("table nested too deeply");
        }
        self.depth += 1;
        self.i += 1; // {
        let mut entries = Vec::new();
        let res = loop {
            if self.eat(b'}') {
                break Ok(Lua::Table(entries));
            }
            self.skip_ws();
            let save = self.i;
            let is_long_str = self.s.get(self.i) == Some(&b'[')
                && matches!(self.s.get(self.i + 1), Some(b'[') | Some(b'='));
            let key = if !is_long_str && self.eat(b'[') {
                let k = match self.value() {
                    Ok(Lua::String(s)) => Key::Name(s),
                    Ok(Lua::Number(n))
                        if n.is_finite()
                            && n.fract() == 0.0
                            && n >= (i64::MIN as f64)
                            && n < (i64::MAX as f64) =>
                    {
                        Key::Index(n as i64)
                    }
                    Ok(_) => break self.err("unsupported key"),
                    Err(e) => break Err(e),
                };
                if !self.eat(b']') || !self.eat(b'=') {
                    break self.err("expected ] =");
                }
                Some(k)
            } else if let Some(name) = self.ident() {
                if self.eat(b'=') {
                    Some(Key::Name(name))
                } else {
                    self.i = save;
                    None
                }
            } else {
                None
            };
            let value = match self.value() {
                Ok(v) => v,
                Err(e) => break Err(e),
            };
            entries.push(Entry { key, value });
            if !self.eat(b',') && !self.eat(b';') {
                if self.eat(b'}') {
                    break Ok(Lua::Table(entries));
                }
                break self.err("expected , or }");
            }
        };
        self.depth -= 1;
        res
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Parse `return { ... }` (or a bare table).
pub fn parse(src: &str) -> Result<Lua> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut p = Parser {
        s: src.as_bytes(),
        i: 0,
        depth: 0,
    };
    p.skip_ws();
    if p.s[p.i..].starts_with(b"return")
        && !p
            .s
            .get(p.i + 6)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        p.i += 6;
    }
    p.skip_ws();
    if p.s.get(p.i) != Some(&b'{') {
        return p.err("expected a table");
    }
    let v = p.table()?;
    p.skip_ws();
    if p.i < p.s.len() {
        return p.err("extra text after the settings");
    }
    Ok(v)
}

/// Check that a Lua value can be safely serialized as plain Steamodded config data.
pub(crate) fn validate_serializable(v: &Lua) -> Result<()> {
    match v {
        Lua::Bool(_) | Lua::String(_) => Ok(()),
        Lua::Number(n) if n.is_finite() => Ok(()),
        Lua::Number(_) => Err(Error::msg("settings contain a non-finite number")),
        Lua::Table(entries) => {
            for e in entries {
                validate_serializable(&e.value)?;
            }
            Ok(())
        }
    }
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\x7f' => {
                out.push_str(&format!("\\{:03}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn number(n: f64) -> String {
    if n.is_nan() {
        "0/0".into()
    } else if n.is_infinite() {
        if n.is_sign_negative() {
            "-1/0".into()
        } else {
            "1/0".into()
        }
    } else if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn write(v: &Lua, indent: &str, out: &mut String) {
    match v {
        Lua::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Lua::Number(n) => out.push_str(&number(*n)),
        Lua::String(s) => out.push_str(&quote(s)),
        Lua::Table(entries) => {
            out.push_str("{\n");
            let inner = format!("{indent}\t");
            for e in entries {
                out.push_str(&inner);
                match &e.key {
                    None => {}
                    Some(Key::Index(i)) => out.push_str(&format!("[{i}] = ")),
                    Some(Key::Name(n)) => out.push_str(&format!("[{}] = ", quote(n))),
                }
                write(&e.value, &inner, out);
                out.push_str(",\n");
            }
            out.push_str(indent);
            out.push('}');
        }
    }
}

/// Write it back the way Steamodded does.
pub fn to_source(v: &Lua) -> String {
    let mut out = String::from("return ");
    write(v, "", &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_steamodded_output() {
        let src = "return {\n\t[\"enabled\"] = true,\n\t[\"speed\"] = 2.5,\n\t[\"name\"] = \"a \\\"q\\\" \\\nb\",\n\t[\"list\"] = {\n\t\t1,\n\t\t2,\n\t},\n}";
        let v = parse(src).unwrap();
        let Lua::Table(ref e) = v else { panic!() };
        assert_eq!(
            e[0],
            Entry {
                key: Some(Key::Name("enabled".into())),
                value: Lua::Bool(true)
            }
        );
        assert_eq!(e[2].value, Lua::String("a \"q\" \nb".into()));
        assert_eq!(parse(&to_source(&v)).unwrap(), v);
    }

    #[test]
    fn reads_hand_written_defaults() {
        let src = "-- defaults\nreturn { jokers = true, rate = -0.5, ['x y'] = 'hi', nested = { deep = 1e3 }; }";
        let Lua::Table(e) = parse(src).unwrap() else {
            panic!()
        };
        assert_eq!(e.len(), 4);
        assert_eq!(e[1].value, Lua::Number(-0.5));
        assert_eq!(e[2].key, Some(Key::Name("x y".into())));
    }

    #[test]
    fn refuses_code() {
        assert!(parse("return { a = function() end }").is_err());
        assert!(parse("return { a = SMODS.x }").is_err());
    }

    #[test]
    fn round_trips_nul_before_digit_and_unicode() {
        let v = Lua::Table(vec![
            Entry {
                key: Some(Key::Name("nul_digit".into())),
                value: Lua::String("\x001\x009\t\x07".into()),
            },
            Entry {
                key: Some(Key::Name("unicode".into())),
                value: Lua::String("日本語 🃏".into()),
            },
        ]);
        let src = to_source(&v);
        assert_eq!(parse(&src).unwrap(), v);
    }

    #[test]
    fn parses_long_strings_as_list_elements_and_crlf() {
        let src = "return { [[hello]], [=[a ]] b]=], [[\r\nwin]], [ [[key]] ] = 1 }";
        let Lua::Table(e) = parse(src).unwrap() else {
            panic!()
        };
        assert_eq!(e.len(), 4);
        assert_eq!(e[0].key, None);
        assert_eq!(e[0].value, Lua::String("hello".into()));
        assert_eq!(e[1].value, Lua::String("a ]] b".into()));
        assert_eq!(e[2].value, Lua::String("win".into()));
        assert_eq!(e[3].key, Some(Key::Name("key".into())));
        assert_eq!(e[3].value, Lua::Number(1.0));
    }

    #[test]
    fn parses_leveled_long_comments_and_bom() {
        let src = "\u{feff}--[=[ comment ]] still comment ]=]\nreturn { a = 1 --[==[\n]=] still comment\n]==] , --[=not a long comment\nb = 2 }";
        let Lua::Table(e) = parse(src).unwrap() else {
            panic!()
        };
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].value, Lua::Number(1.0));
        assert_eq!(e[1].value, Lua::Number(2.0));
    }

    #[test]
    fn parses_crlf_continuation_hex_and_z_escapes() {
        let src = "return { a = \"x\\\r\ny\", b = \"\\x41\\x42\", c = \"hi\\z  \r\n  there\" }";
        let Lua::Table(e) = parse(src).unwrap() else {
            panic!()
        };
        assert_eq!(e[0].value, Lua::String("x\ny".into()));
        assert_eq!(e[1].value, Lua::String("AB".into()));
        assert_eq!(e[2].value, Lua::String("hithere".into()));
    }

    #[test]
    fn rejects_malformed_numbers_escapes_and_deep_nesting() {
        assert!(parse(r#"return { a = "\999" }"#).is_err());
        assert!(parse(r#"return { a = "\xZZ" }"#).is_err());
        assert!(parse("return { a = 1e500 }").is_err());
        assert!(parse("return { [1e30] = 1 }").is_err());
        assert!(parse("returnfoo {}").is_err());
        let deep = format!("{}{}", "{".repeat(200), "}".repeat(200));
        assert!(parse(&deep).is_err());
    }
}
