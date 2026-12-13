//! Conflicts nobody declared: spotted by looking at what two mods actually do.
//!
//! - **Patch clashes.** Lovely applies mods one after another. When two mods
//!   both replace (`position = "at"`) the same line of the same game file, the
//!   first one wins and the second's pattern no longer matches, so part of
//!   that mod silently stops working (lovely logs "resulted in no matches").
//! - **Art clashes.** Two mods that both swap out the same vanilla sprite sheet
//!   (`SMODS.Atlas { key = "Joker", raw_key = true }`): only one of them shows.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::install::InstalledMod;

const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
const MAX_LUA_FILES: usize = 400;

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClashKind {
    /// Both replace the same code in `file`.
    Patch { file: String },
    /// Both replace the same vanilla sprite sheet.
    Art { atlas: String },
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub a: String,
    pub b: String,
    pub kind: ClashKind,
}

/// What a mod changes that another mod could step on.
#[derive(Default, Debug, Clone)]
pub struct Footprint {
    /// (target file, normalised pattern) for every replacing pattern/regex patch.
    replaces: HashSet<(String, String)>,
    /// Vanilla atlases it swaps out.
    atlases: HashSet<String>,
}

impl Footprint {
    pub fn is_empty(&self) -> bool {
        self.replaces.is_empty() && self.atlases.is_empty()
    }
}

/// Pattern text as lovely compares it: line by line, trimmed.
fn norm_pattern(p: &str) -> String {
    p.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn patch_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let root = dir.join("lovely.toml");
    if root.is_file() {
        out.push(root);
    }
    let mut stack = vec![(dir.join("lovely"), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 4 {
                    stack.push((p, depth + 1));
                }
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("toml")) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn small_read(p: &Path) -> Option<String> {
    let meta = std::fs::metadata(p).ok()?;
    if meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(p).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn targets(v: Option<&toml::Value>) -> Vec<String> {
    match v {
        Some(toml::Value::String(s)) => vec![s.clone()],
        Some(toml::Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        _ => vec![],
    }
}

/// Replacing patches in one lovely patch file.
pub fn replaces_in_toml(text: &str) -> Vec<(String, String)> {
    let Ok(table) = toml::from_str::<toml::Table>(text) else {
        return vec![];
    };
    let Some(patches) = table.get("patches").and_then(|p| p.as_array()) else {
        return vec![];
    };
    let mut out = Vec::new();
    for p in patches {
        let Some(t) = p.as_table() else { continue };
        for kind in ["pattern", "regex"] {
            let Some(body) = t.get(kind).and_then(|b| b.as_table()) else {
                continue;
            };
            let at = body
                .get("position")
                .and_then(|x| x.as_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("at"));
            if !at {
                continue;
            }
            let Some(pattern) = body.get("pattern").and_then(|x| x.as_str()) else {
                continue;
            };
            let pattern = norm_pattern(pattern);
            if pattern.is_empty() {
                continue;
            }
            for target in targets(body.get("target")) {
                out.push((target.to_ascii_lowercase(), format!("{kind}:{pattern}")));
            }
        }
    }
    out
}

/// `SMODS.Atlas { key = "Joker", path = "x.png", raw_key = true, ... }` -> `["Joker"]`.
pub fn raw_atlases_in_lua(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("SMODS.Atlas") {
        rest = &rest[at + "SMODS.Atlas".len()..];
        let Some(open) = rest.find('{') else { break };
        if rest[..open].trim().trim_start_matches('(').trim() != "" {
            continue;
        }
        // the table body, up to its matching brace (atlas tables are flat)
        let body_start = open + 1;
        let mut depth = 1;
        let mut end = None;
        for (i, ch) in rest[body_start..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(body_start + i);
                        break;
                    }
                }
                _ => {}
            }
            if i > 2000 {
                break;
            }
        }
        let Some(end) = end else { continue };
        let body = &rest[body_start..end];
        let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
        if !compact.contains("raw_key=true") {
            continue;
        }
        if let Some(k) = compact.find("key=") {
            let after = &compact[k + 4..];
            let q = after.chars().next();
            if let Some(q @ ('"' | '\'')) = q
                && let Some(close) = after[1..].find(q)
            {
                let key = &after[1..1 + close];
                if !key.is_empty() && !out.iter().any(|x: &String| x == key) {
                    out.push(key.to_string());
                }
            }
        }
    }
    out
}

fn lua_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0usize)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                if depth < 4 && !matches!(name.as_ref(), "assets" | "localization" | "lovely") {
                    stack.push((p, depth + 1));
                }
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lua")) {
                out.push(p);
                if out.len() >= MAX_LUA_FILES {
                    return out;
                }
            }
        }
    }
    out
}

/// Look at one mod folder.
pub fn footprint(dir: &Path) -> Footprint {
    let mut fp = Footprint::default();
    for f in patch_files(dir) {
        if let Some(text) = small_read(&f) {
            fp.replaces.extend(replaces_in_toml(&text));
        }
    }
    for f in lua_files(dir) {
        if let Some(text) = small_read(&f)
            && text.contains("raw_key")
        {
            fp.atlases.extend(raw_atlases_in_lua(&text));
        }
    }
    fp
}

fn title_of(m: &InstalledMod) -> String {
    m.marker
        .as_ref()
        .map(|mk| mk.title.clone())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| m.folder.clone())
}

fn clash_between(a: &Footprint, b: &Footprint) -> Option<ClashKind> {
    let mut files: Vec<&String> = a
        .replaces
        .intersection(&b.replaces)
        .map(|(file, _)| file)
        .collect();
    if !files.is_empty() {
        files.sort();
        return Some(ClashKind::Patch {
            file: files[0].clone(),
        });
    }
    let mut atl: Vec<&String> = a.atlases.intersection(&b.atlases).collect();
    if !atl.is_empty() {
        atl.sort();
        return Some(ClashKind::Art {
            atlas: atl[0].clone(),
        });
    }
    None
}

/// Every clash between turned-on mods. `a`/`b` are folder names.
pub fn find_clashes(installed: &[InstalledMod]) -> Vec<Clash> {
    let on: Vec<(&InstalledMod, Footprint)> = installed
        .iter()
        .filter(|m| m.enabled)
        .map(|m| (m, footprint(&m.path)))
        .filter(|(_, fp)| !fp.is_empty())
        .collect();
    let mut out = Vec::new();
    for i in 0..on.len() {
        for j in (i + 1)..on.len() {
            if let Some(kind) = clash_between(&on[i].1, &on[j].1) {
                out.push(Clash {
                    a: on[i].0.folder.clone(),
                    b: on[j].0.folder.clone(),
                    kind,
                });
            }
        }
    }
    out
}

/// Plain-words clashes between the mod at `path` and the other turned-on mods,
/// for the post-install heads-up toast.
pub fn clashes_for(installed: &[InstalledMod], title: &str, path: &Path) -> Vec<String> {
    let Some(me) = installed.iter().find(|m| m.path == path && m.enabled) else {
        return vec![];
    };
    let mine = footprint(&me.path);
    if mine.is_empty() {
        return vec![];
    }
    let mut cache: HashMap<&Path, Footprint> = HashMap::new();
    let mut out = Vec::new();
    for other in installed.iter().filter(|m| m.enabled && m.path != path) {
        let fp = cache
            .entry(other.path.as_path())
            .or_insert_with(|| footprint(&other.path));
        match clash_between(&mine, fp) {
            Some(ClashKind::Patch { file }) => out.push(format!(
                "{title} and {} both replace the same code in {file}, so part of one of them won't work",
                title_of(other)
            )),
            Some(ClashKind::Art { atlas }) => out.push(format!(
                "{title} and {} both replace the {atlas} art, so only one of them will show",
                title_of(other)
            )),
            None => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install;

    const PATCH_A: &str = r#"
[manifest]
version = "1.0.0"
priority = 0

[[patches]]
[patches.pattern]
target = "card.lua"
pattern = '''
if self.ability.name == 'Joker' then
'''
position = "at"
payload = "if false then"
match_indent = true

[[patches]]
[patches.pattern]
target = "game.lua"
pattern = "self.SPEEDFACTOR = 1"
position = "after"
payload = "-- fine"
"#;

    const PATCH_B: &str = r#"
[[patches]]
[patches.pattern]
target = ["card.lua", "blind.lua"]
pattern = "   if self.ability.name == 'Joker' then   "
position = "at"
payload = "if true then"

[[patches]]
[patches.pattern]
target = "game.lua"
pattern = "self.SPEEDFACTOR = 1"
position = "after"
payload = "-- also fine, adding after is ok"
"#;

    #[test]
    fn parses_replacing_patches_only() {
        let a = replaces_in_toml(PATCH_A);
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].0, "card.lua");
        let b = replaces_in_toml(PATCH_B);
        assert_eq!(b.len(), 2);
        assert!(replaces_in_toml("not = [toml").is_empty());
    }

    #[test]
    fn finds_raw_atlases() {
        let lua = r#"
SMODS.Atlas { key = "Joker", path = "Jokers.png", px = 71, py = 95, raw_key = true }
SMODS.Atlas({
    key = 'Tarot',
    path = "t.png",
    raw_key = true,
})
SMODS.Atlas { key = "my_own", path = "x.png", px = 71, py = 95 }
"#;
        assert_eq!(raw_atlases_in_lua(lua), vec!["Joker", "Tarot"]);
    }

    #[test]
    fn spots_patch_and_art_clashes_between_enabled_mods() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        for (name, toml, lua) in [
            ("A", PATCH_A, ""),
            ("B", PATCH_B, ""),
            ("Skin1", "", r#"SMODS.Atlas{key="Joker",path="j.png",raw_key=true}"#),
            ("Skin2", "", r#"SMODS.Atlas{key="Joker",path="j.png",raw_key=true}"#),
            ("Off", PATCH_A, ""),
        ] {
            std::fs::create_dir_all(mods.join(name)).unwrap();
            if !toml.is_empty() {
                std::fs::write(mods.join(name).join("lovely.toml"), toml).unwrap();
            }
            if !lua.is_empty() {
                std::fs::write(mods.join(name).join("main.lua"), lua).unwrap();
            }
        }
        install::set_enabled(mods, "Off", false).unwrap();
        let installed = install::list_installed(mods).unwrap();
        let mut clashes = find_clashes(&installed);
        clashes.sort_by(|x, y| x.a.cmp(&y.a));
        assert_eq!(clashes.len(), 2, "{clashes:?}");
        assert_eq!(clashes[0].a, "A");
        assert_eq!(clashes[0].b, "B");
        assert_eq!(clashes[0].kind, ClashKind::Patch { file: "card.lua".into() });
        assert_eq!(clashes[1].kind, ClashKind::Art { atlas: "Joker".into() });

        let msgs = clashes_for(&installed, "A", &mods.join("A"));
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("card.lua"));
    }
}
