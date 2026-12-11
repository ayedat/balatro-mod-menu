//! Reading and writing the Lua tables Steamodded keeps mod settings in
//! (`config/<mod id>.jkr`, written as `return { ["key"] = value, ... }`).
//! Only plain data is supported: tables, strings, numbers, booleans.

use std::fmt::Write as _;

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

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Parser<'a> {
    fn err<T>(&self, what: &str) -> Result<T> {
        Err(Error::msg(format!(
            "can't read these settings ({what} at byte {})",
            self.i
        )))
    }

    #[inline]
    fn skip_ws(&mut self) {
        let s = self.s;
        let len = s.len();
        loop {
            while self.i < len && s[self.i].is_ascii_whitespace() {
                self.i += 1;
            }
            if self.i + 1 < len && s[self.i] == b'-' && s[self.i + 1] == b'-' {
                if self.i + 3 < len && s[self.i + 2] == b'[' && s[self.i + 3] == b'[' {
                    let end = find(&s[self.i..], b"]]")
                        .map(|p| self.i + p + 2)
                        .unwrap_or(len);
                    self.i = end;
                } else {
                    self.i += 2;
                    while self.i < len && s[self.i] != b'\n' {
                        self.i += 1;
                    }
                }
                continue;
            }
            return;
        }
    }

    #[inline]
    fn eat(&mut self, c: u8) -> bool {
        self.skip_ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    #[inline]
    fn ident(&mut self) -> Option<&'a str> {
        self.skip_ws();
        let s = self.s;
        let start = self.i;
        let &first = s.get(start)?;
        if !(first.is_ascii_alphabetic() || first == b'_') {
            return None;
        }
        let mut i = start + 1;
        while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == b'_') {
            i += 1;
        }
        self.i = i;
        // Every byte in start..i is ASCII alphanumeric or '_', so always valid UTF-8.
        std::str::from_utf8(&s[start..i]).ok()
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
            _ => match self.ident() {
                Some("true") => Ok(Lua::Bool(true)),
                Some("false") => Ok(Lua::Bool(false)),
                _ => self.err("only plain values are supported"),
            },
        }
    }

    fn number(&mut self) -> Result<f64> {
        let s = self.s;
        let neg = s[self.i] == b'-';
        if neg {
            self.i += 1;
            self.skip_ws();
        }
        let num_start = self.i;
        if self.i + 1 < s.len() && s[self.i] == b'0' && matches!(s[self.i + 1], b'x' | b'X') {
            self.i += 2;
            while self.i < s.len() && s[self.i].is_ascii_hexdigit() {
                self.i += 1;
            }
            let v = i64::from_str_radix(
                std::str::from_utf8(&s[num_start + 2..self.i]).unwrap_or(""),
                16,
            )
            .or_else(|_| self.err("bad number"))? as f64;
            return Ok(if neg { -v } else { v });
        }

        // Fast path for plain non-fractional integers up to 15 digits (exact in f64).
        let mut int_val: u64 = 0;
        let mut is_simple_int = true;
        while self.i < s.len() {
            let c = s[self.i];
            if c.is_ascii_digit() {
                if is_simple_int && self.i - num_start < 15 {
                    int_val = int_val * 10 + (c - b'0') as u64;
                } else {
                    is_simple_int = false;
                }
                self.i += 1;
            } else if c == b'.'
                || c == b'e'
                || c == b'E'
                || ((c == b'-' || c == b'+')
                    && self.i > num_start
                    && matches!(s[self.i - 1], b'e' | b'E'))
            {
                is_simple_int = false;
                self.i += 1;
            } else {
                break;
            }
        }
        if is_simple_int && self.i > num_start {
            let v = int_val as f64;
            return Ok(if neg { -v } else { v });
        }
        let txt = std::str::from_utf8(&s[num_start..self.i]).unwrap_or("");
        let v: f64 = txt.parse().or_else(|_| self.err("bad number"))?;
        Ok(if neg { -v } else { v })
    }

    fn string(&mut self) -> Result<String> {
        let s = self.s;
        let q = s[self.i];
        self.i += 1;
        let start = self.i;

        // Fast path: scan for closing quote or backslash; unescaped strings copy once as valid UTF-8.
        let mut pos = start;
        while pos < s.len() {
            let c = s[pos];
            if c == q {
                self.i = pos + 1;
                return Ok(match std::str::from_utf8(&s[start..pos]) {
                    Ok(valid) => valid.to_owned(),
                    Err(_) => String::from_utf8_lossy(&s[start..pos]).into_owned(),
                });
            }
            if c == b'\\' {
                break;
            }
            pos += 1;
        }
        if pos >= s.len() {
            self.i = s.len();
            return self.err("unfinished text");
        }

        // Slow path: string contains at least one escape sequence.
        let mut out = Vec::with_capacity((pos - start) + 16);
        out.extend_from_slice(&s[start..pos]);
        self.i = pos;
        while self.i < s.len() {
            let c = s[self.i];
            self.i += 1;
            if c == q {
                return Ok(String::from_utf8(out)
                    .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()));
            }
            if c != b'\\' {
                out.push(c);
                continue;
            }
            let Some(&e) = s.get(self.i) else { break };
            self.i += 1;
            match e {
                b'n' | b'\n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'a' => out.push(7),
                b'b' => out.push(8),
                b'f' => out.push(12),
                b'v' => out.push(11),
                b'0'..=b'9' => {
                    let mut n: u32 = (e - b'0') as u32;
                    for _ in 0..2 {
                        match s.get(self.i) {
                            Some(d) if d.is_ascii_digit() => {
                                n = n * 10 + (d - b'0') as u32;
                                self.i += 1;
                            }
                            _ => break,
                        }
                    }
                    out.push(n.min(255) as u8);
                }
                other => out.push(other),
            }
        }
        self.err("unfinished text")
    }

    fn long_string(&mut self) -> Result<String> {
        self.i += 1;
        let mut level = 0;
        while self.s.get(self.i) == Some(&b'=') {
            level += 1;
            self.i += 1;
        }
        if self.s.get(self.i) != Some(&b'[') {
            return self.err("bad long string");
        }
        self.i += 1;
        let (p, close_len) = if level == 0 {
            let Some(p) = find(&self.s[self.i..], b"]]") else {
                return self.err("unfinished text");
            };
            (p, 2)
        } else {
            let mut close = Vec::with_capacity(level + 2);
            close.push(b']');
            close.resize(level + 1, b'=');
            close.push(b']');
            let Some(p) = find(&self.s[self.i..], &close) else {
                return self.err("unfinished text");
            };
            (p, close.len())
        };
        let mut body = &self.s[self.i..self.i + p];
        if body.first() == Some(&b'\n') {
            body = &body[1..];
        }
        self.i += p + close_len;
        Ok(match std::str::from_utf8(body) {
            Ok(valid) => valid.to_owned(),
            Err(_) => String::from_utf8_lossy(body).into_owned(),
        })
    }

    fn table(&mut self) -> Result<Lua> {
        self.i += 1; // {
        let mut entries = Vec::new();
        loop {
            if self.eat(b'}') {
                return Ok(Lua::Table(entries));
            }
            self.skip_ws();
            let save = self.i;
            let key = if self.eat(b'[') {
                let k = match self.value()? {
                    Lua::String(s) => Key::Name(s),
                    Lua::Number(n) if n.fract() == 0.0 => Key::Index(n as i64),
                    _ => return self.err("unsupported key"),
                };
                if !self.eat(b']') || !self.eat(b'=') {
                    return self.err("expected ] =");
                }
                Some(k)
            } else if let Some(name) = self.ident() {
                if self.eat(b'=') {
                    Some(Key::Name(name.to_owned()))
                } else {
                    self.i = save;
                    None
                }
            } else {
                None
            };
            let value = self.value()?;
            entries.push(Entry { key, value });
            if !self.eat(b',') && !self.eat(b';') {
                if self.eat(b'}') {
                    return Ok(Lua::Table(entries));
                }
                return self.err("expected , or }");
            }
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.len() == 2 {
        let (b0, b1) = (needle[0], needle[1]);
        let mut i = 0;
        while i + 1 < hay.len() {
            if hay[i] == b0 && hay[i + 1] == b1 {
                return Some(i);
            }
            i += 1;
        }
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Parse `return { ... }` (or a bare table).
pub fn parse(src: &str) -> Result<Lua> {
    let mut p = Parser {
        s: src.as_bytes(),
        i: 0,
    };
    p.skip_ws();
    if p.s[p.i..].starts_with(b"return") {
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

const TABS: &str = "\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t\t";

#[inline]
fn write_indent(depth: usize, out: &mut String) {
    let mut rem = depth;
    while rem >= TABS.len() {
        out.push_str(TABS);
        rem -= TABS.len();
    }
    if rem > 0 {
        out.push_str(&TABS[..rem]);
    }
}

fn write_quoted(s: &str, out: &mut String) {
    out.push('"');
    let bytes = s.as_bytes();
    let mut chunk_start = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            0 => "\\0",
            _ => continue,
        };
        if i > chunk_start {
            out.push_str(&s[chunk_start..i]);
        }
        out.push_str(esc);
        chunk_start = i + 1;
    }
    if chunk_start < s.len() {
        out.push_str(&s[chunk_start..]);
    }
    out.push('"');
}

#[inline]
fn write_number(n: f64, out: &mut String) {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        let _ = write!(out, "{}", n as i64);
    } else {
        let _ = write!(out, "{n}");
    }
}

fn estimate_size(v: &Lua) -> usize {
    match v {
        Lua::Bool(_) => 5,
        Lua::Number(_) => 8,
        Lua::String(s) => s.len() + 2,
        Lua::Table(entries) => {
            4 + entries
                .iter()
                .map(|e| {
                    let k = match &e.key {
                        None => 0,
                        Some(Key::Index(_)) => 8,
                        Some(Key::Name(n)) => n.len() + 7,
                    };
                    k + estimate_size(&e.value) + 4
                })
                .sum::<usize>()
        }
    }
}

fn write_value(v: &Lua, depth: usize, out: &mut String) {
    match v {
        Lua::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Lua::Number(n) => write_number(*n, out),
        Lua::String(s) => write_quoted(s, out),
        Lua::Table(entries) => {
            out.push_str("{\n");
            let inner = depth + 1;
            for e in entries {
                write_indent(inner, out);
                match &e.key {
                    None => {}
                    Some(Key::Index(i)) => {
                        let _ = write!(out, "[{i}] = ");
                    }
                    Some(Key::Name(n)) => {
                        out.push('[');
                        write_quoted(n, out);
                        out.push_str("] = ");
                    }
                }
                write_value(&e.value, inner, out);
                out.push_str(",\n");
            }
            write_indent(depth, out);
            out.push('}');
        }
    }
}

/// Write it back the way Steamodded does.
pub fn to_source(v: &Lua) -> String {
    let mut out = String::with_capacity(7 + estimate_size(v));
    out.push_str("return ");
    write_value(v, 0, &mut out);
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
    fn parses_edge_cases_and_round_trips() {
        let src = r#"
            --[[ block comment
                 spanning lines ]]
            return {
                [1] = true,
                [2] = false,
                bools = { true, false, true },
                int_pos = 123456789012345,
                int_neg = -42,
                big_num = 12345678901234567890,
                sci = -1.5e-2,
                hex = -0x1A,
                utf8 = "héllo 🃏 world",
                escaped = "line1\nline2\r\t\\\"\065\0",
                long0 = [[
hello [world], no escapes]],
                long2 = [==[has ]] inside]==],
            }
        "#;
        let parsed = parse(src).unwrap();
        let Lua::Table(ref e) = parsed else { panic!() };
        assert_eq!(e[0].key, Some(Key::Index(1)));
        assert_eq!(e[0].value, Lua::Bool(true));
        assert_eq!(e[3].value, Lua::Number(123456789012345.0));
        assert_eq!(e[4].value, Lua::Number(-42.0));
        assert_eq!(e[6].value, Lua::Number(-0.015));
        assert_eq!(e[7].value, Lua::Number(-26.0));
        assert_eq!(e[8].value, Lua::String("héllo 🃏 world".into()));
        assert_eq!(e[9].value, Lua::String("line1\nline2\r\t\\\"A\0".into()));
        assert_eq!(e[10].value, Lua::String("hello [world], no escapes".into()));
        assert_eq!(e[11].value, Lua::String("has ]] inside".into()));

        // Deep nesting (> 16 levels to exercise multi-chunk indent)
        let mut deep = Lua::Number(7.0);
        for _ in 0..20 {
            deep = Lua::Table(vec![Entry {
                key: Some(Key::Name("k".into())),
                value: deep,
            }]);
        }
        let formatted = to_source(&deep);
        assert_eq!(parse(&formatted).unwrap(), deep);

        // Full round-trip
        assert_eq!(parse(&to_source(&parsed)).unwrap(), parsed);
    }

    #[test]
    #[ignore = "perf benchmark"]
    fn bench_luatable_hot_paths() {
        use std::time::Instant;

        let mut src = String::from("-- generated mod config\nreturn {\n");
        for i in 0..250 {
            src.push_str(&format!(
                "\t[\"mod_setting_{i}\"] = {{\n\t\t[\"enabled\"] = {},\n\t\t[\"count\"] = {},\n\t\t[\"rate\"] = {}.25,\n\t\t[\"label\"] = \"Joker Card #{i} with \\\"quotes\\\"\",\n\t\t[\"tags\"] = {{ true, false, 1, 2, 3, \"tag_{i}\" }},\n\t}},\n",
                if i % 2 == 0 { "true" } else { "false" },
                i * 10,
                i
            ));
        }
        src.push('}');

        let parsed = parse(&src).unwrap();
        let iters = 200;

        let t0 = Instant::now();
        for _ in 0..iters {
            let v = parse(&src).unwrap();
            std::hint::black_box(v);
        }
        let parse_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        for _ in 0..iters {
            let s = to_source(&parsed);
            std::hint::black_box(s);
        }
        let fmt_ms = t1.elapsed().as_secs_f64() * 1000.0;

        println!(
            "[bench:luatable] size={}B iters={iters} parse_total={parse_ms:.2}ms ({:.3}ms/op) to_source_total={fmt_ms:.2}ms ({:.3}ms/op)",
            src.len(),
            parse_ms / iters as f64,
            fmt_ms / iters as f64
        );
    }
}
