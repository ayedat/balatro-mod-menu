//! Steamodded mod manifests (the `.json` file in a mod's folder with `id`,
//! `main_file`, `dependencies`...) and turning their dependencies into things
//! we can install.

use std::collections::HashSet;
use std::path::Path;

use serde::Deserialize;

use crate::index::{STEAMODDED_ID, TALISMAN_ID};
use crate::install::InstalledMod;
use crate::model::{ModEntry, ModIndex, Source};

#[derive(Deserialize, Debug, Clone, Default)]
pub struct Manifest {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub main_file: String,
    #[serde(default)]
    pub dependencies: Vec<String>,
    #[serde(default)]
    pub provides: Vec<String>,
    #[serde(default)]
    pub conflicts: Vec<String>,
}

impl Manifest {
    /// Every id other mods can depend on to mean this mod.
    pub fn ids(&self) -> Vec<String> {
        std::iter::once(self.id.clone())
            .chain(self.provides.iter().map(|p| dep_name(p)))
            .collect()
    }
}

/// Parse a Steamodded manifest. Thunderstore's `manifest.json` (no `id`) and
/// random json files don't count.
pub fn parse_manifest(json: &str) -> Option<Manifest> {
    let m: Manifest = serde_json::from_str(&crate::index::lenient_json(json)).ok()?;
    (!m.id.trim().is_empty() && !m.main_file.trim().is_empty()).then_some(m)
}

/// Json files that are never mod manifests.
pub fn skip_json(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    !n.ends_with(".json")
        || matches!(
            n.as_str(),
            "package.json"
                | "package-lock.json"
                | "tsconfig.json"
                | "jsconfig.json"
                | ".luarc.json"
        )
}

/// Find the manifest in an installed mod folder (top level or one folder down).
pub fn find_manifest(dir: &Path) -> Option<Manifest> {
    let scan = |d: &Path| -> Option<Manifest> {
        let mut files: Vec<_> = std::fs::read_dir(d).ok()?.filter_map(|e| e.ok()).collect();
        files.sort_by_key(|e| e.file_name());
        files.iter().find_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if skip_json(&name) || !e.path().is_file() {
                return None;
            }
            parse_manifest(&std::fs::read_to_string(e.path()).ok()?)
        })
    };
    scan(dir).or_else(|| {
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(|e| e.ok())
            .filter(|e| e.path().is_dir())
            .find_map(|e| scan(&e.path()))
    })
}

/// `"Talisman (>=2.0.0)"` -> `"Talisman"`
pub fn dep_name(dep: &str) -> String {
    dep.split(['(', '<', '>', '='])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// `"Cryptid | Talisman (>=2)"` -> `["Cryptid", "Talisman"]`: any one of them is enough.
pub fn dep_alternatives(dep: &str) -> Vec<String> {
    dep.split('|')
        .map(dep_name)
        .filter(|s| !s.is_empty())
        .collect()
}

/// Dependencies the manager doesn't install as mods.
fn is_ignored(id: &str) -> bool {
    matches!(
        id.to_ascii_lowercase().as_str(),
        "lovely" | "balatro" | "love" | "love2d"
    )
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

/// The index entry that best matches a Steamodded mod id.
pub fn find_by_mod_id<'a>(index: &'a ModIndex, id: &str) -> Option<&'a ModEntry> {
    let key = norm(id);
    match key.as_str() {
        "steamodded" | "smods" => return index.get(STEAMODDED_ID),
        "talisman" | "amulet" | "cdataman" => return index.get(TALISMAN_ID),
        _ => {}
    }
    let rank = |m: &ModEntry| match m.source {
        Source::Bmi => 0,
        Source::Github => 1,
        Source::Thunderstore => 2,
        _ => 3,
    };
    let by_id = index
        .mods
        .iter()
        .filter(|m| m.mod_ids.iter().any(|i| norm(i) == key))
        .min_by_key(|m| rank(m));
    by_id.or_else(|| {
        index
            .mods
            .iter()
            .filter(|m| {
                norm(&m.title) == key || m.folder_name.as_deref().is_some_and(|f| norm(f) == key)
            })
            .min_by_key(|m| rank(m))
    })
}

/// Everything already in the Mods folder, as normalized names/ids that
/// dependencies can match against.
pub fn installed_names(installed: &[InstalledMod]) -> HashSet<String> {
    let mut out = HashSet::new();
    for m in installed {
        out.insert(norm(&m.folder));
        if let Some(mk) = &m.marker {
            out.insert(norm(&mk.title));
        }
        if let Some(man) = find_manifest(&m.path) {
            for id in man.ids() {
                out.insert(norm(&id));
            }
        }
        // smods ships without a manifest of its own
        let f = m.folder.to_lowercase();
        if f.starts_with("smods") || f.starts_with("steamodded") {
            out.insert("steamodded".into());
        }
    }
    out
}

#[derive(Debug, Default, PartialEq)]
pub struct DepCheck {
    /// Entry ids to install.
    pub install: Vec<String>,
    /// Dependencies we couldn't find anywhere (shown to the user).
    pub missing: Vec<String>,
}

/// Work out what a mod's manifest dependencies still need.
pub fn check_deps(deps: &[String], have: &HashSet<String>, index: &ModIndex) -> DepCheck {
    let mut out = DepCheck::default();
    for dep in deps {
        let alts: Vec<String> = dep_alternatives(dep)
            .into_iter()
            .filter(|a| !is_ignored(a))
            .collect();
        if alts.is_empty() || alts.iter().any(|a| have.contains(&norm(a))) {
            continue;
        }
        match alts.iter().find_map(|a| find_by_mod_id(index, a)) {
            Some(e) if !out.install.contains(&e.id) => out.install.push(e.id.clone()),
            Some(_) => {}
            None => out.missing.push(alts.join(" or ")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_manifests() {
        let silly = r#"{"id":"SillyJokers","name":"Silly Jokers","prefix":"silly","main_file":"main.lua",
          "version":"0.1.0","dependencies":["Steamodded (>=1.0.0~BETA-0827c)","Talisman"],}"#;
        let m = parse_manifest(silly).unwrap();
        assert_eq!(m.id, "SillyJokers");
        assert_eq!(m.dependencies.len(), 2);
        // thunderstore manifest has no id/main_file
        assert!(
            parse_manifest(r#"{"name":"Handy","version_number":"2.0.8","dependencies":[]}"#)
                .is_none()
        );
    }

    #[test]
    fn dep_strings() {
        assert_eq!(dep_name("Steamodded (>=1.0.0~BETA-0827c)"), "Steamodded");
        assert_eq!(dep_name("Talisman>=2"), "Talisman");
        assert_eq!(
            dep_alternatives("Cryptid | Talisman (>=2)"),
            vec!["Cryptid", "Talisman"]
        );
    }

    fn entry(id: &str, title: &str, source: Source, mod_ids: &[&str]) -> ModEntry {
        ModEntry {
            id: id.into(),
            title: title.into(),
            source,
            mod_ids: mod_ids.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn resolves_deps_against_index_and_installed() {
        let index = ModIndex {
            generated_at: 0,
            mods: vec![
                entry(STEAMODDED_ID, "Steamodded", Source::Bmi, &["Steamodded"]),
                entry(TALISMAN_ID, "Talisman", Source::Builtin, &["Talisman"]),
                entry("ts:x-Cryptid", "Cryptid", Source::Thunderstore, &[]),
                entry("bmi:x@Cryptid", "Cryptid", Source::Bmi, &["Cryptid"]),
                entry("gh:a/b", "Lib Thing", Source::Github, &["libthing"]),
            ],
        };
        let deps: Vec<String> = [
            "Steamodded (>=1.0)",
            "Lovely (>=0.9)",
            "Cryptid",
            "Lib_Thing",
            "Talisman | Amulet",
            "Nope",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let have: HashSet<String> = ["steamodded".to_string()].into();
        let r = check_deps(&deps, &have, &index);
        assert_eq!(r.install, vec!["bmi:x@Cryptid", "gh:a/b", TALISMAN_ID]);
        assert_eq!(r.missing, vec!["Nope"]);
    }

    #[test]
    fn finds_manifest_in_folder() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("package.json"),
            r#"{"id":"x","main_file":"y"}"#,
        )
        .unwrap();
        std::fs::write(tmp.path().join("manifest.json"), r#"{"name":"ts style"}"#).unwrap();
        std::fs::write(
            tmp.path().join("mod.json"),
            r#"{"id":"Real","main_file":"main.lua","provides":["Alias (1.0)"]}"#,
        )
        .unwrap();
        let m = find_manifest(tmp.path()).unwrap();
        assert_eq!(m.ids(), vec!["Real", "Alias"]);
    }
}
