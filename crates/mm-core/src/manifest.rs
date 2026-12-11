//! Steamodded mod manifests (the `.json` file in a mod's folder with `id`,
//! `main_file`, `dependencies`...) and turning their dependencies into things
//! we can install.

use std::cmp::Ordering;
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
        std::iter::once(self.id.trim().to_string())
            .chain(self.provides.iter().map(|p| dep_name(p)))
            .filter(|s| !s.is_empty())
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
                | ".mm.json"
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
        let mut subdirs: Vec<_> = std::fs::read_dir(dir)
            .ok()?
            .filter_map(|e| e.ok())
            .filter(|e| {
                !e.file_name().to_string_lossy().starts_with('.') && e.path().is_dir()
            })
            .collect();
        subdirs.sort_by_key(|e| e.file_name());
        subdirs.iter().find_map(|e| scan(&e.path()))
    })
}

/// `"Talisman (>=2.0.0)"` -> `"Talisman"`
pub fn dep_name(dep: &str) -> String {
    dep.split(['(', '<', '>', '=', '!', '~', '^', '*'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

/// `"Cryptid | Talisman (>=2)"` -> `[("Cryptid", None), ("Talisman", Some(">=2"))]`.
pub fn dep_specs(dep: &str) -> Vec<(String, Option<String>)> {
    dep.split('|')
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            let idx = part.find(['(', '<', '>', '=', '!', '~', '^', '*']);
            let (name, constraint) = match idx {
                Some(i) => {
                    let n = part[..i].trim();
                    let raw_c = part[i..].trim();
                    let c = raw_c
                        .strip_prefix('(')
                        .and_then(|s| s.strip_suffix(')'))
                        .unwrap_or(raw_c)
                        .trim();
                    let c = (!c.is_empty()).then(|| c.to_string());
                    (n, c)
                }
                None => (part, None),
            };
            (!name.is_empty()).then(|| (name.to_string(), constraint))
        })
        .collect()
}

/// `"Cryptid | Talisman (>=2)"` -> `["Cryptid", "Talisman"]`: any one of them is enough.
pub fn dep_alternatives(dep: &str) -> Vec<String> {
    dep.split('|')
        .map(dep_name)
        .filter(|s| !s.is_empty())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    core: Vec<u128>,
    prerelease: Vec<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    // Strip optional leading 'v'/'V' only when followed by a digit.
    let s = s
        .strip_prefix(['v', 'V'])
        .filter(|rest| rest.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .unwrap_or(s);
    // Build metadata (+...) is ignored for precedence per SemVer 2.0.0.
    let s = s.split('+').next().unwrap_or(s).trim();
    if s.is_empty() {
        return None;
    }
    // Split core from pre-release at first '-' or '~' (Steamodded uses `~BETA-...`).
    let (core_str, pre_str) = match s.find(['-', '~']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s, None),
    };
    let mut core = Vec::new();
    let mut inline_suffix: Option<String> = None;
    let parts: Vec<&str> = core_str.split('.').collect();
    if parts.is_empty() {
        return None;
    }
    for (idx, seg) in parts.iter().enumerate() {
        if seg.is_empty() {
            return None;
        }
        let digit_end = seg
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        if digit_end == 0 {
            return None;
        }
        let num = seg[..digit_end].parse::<u128>().ok()?;
        core.push(num);
        if digit_end < seg.len() {
            // Allow a trailing non-numeric suffix (e.g. `1.0.0a` or `1.0.0beta`) only on the last core segment.
            if idx + 1 != parts.len() {
                return None;
            }
            inline_suffix = Some(seg[digit_end..].to_string());
        }
    }
    let mut prerelease = Vec::new();
    if let Some(suf) = inline_suffix {
        prerelease.push(suf);
    }
    if let Some(pre) = pre_str {
        for p in pre.split(['.', '-', '~']).filter(|p| !p.is_empty()) {
            prerelease.push(p.to_string());
        }
    }
    Some(ParsedVersion { core, prerelease })
}

fn cmp_pre_ident(a: &str, b: &str) -> Ordering {
    let a_num = a.bytes().all(|c| c.is_ascii_digit()).then(|| a.parse::<u128>().ok()).flatten();
    let b_num = b.bytes().all(|c| c.is_ascii_digit()).then(|| b.parse::<u128>().ok()).flatten();
    match (a_num, b_num) {
        (Some(x), Some(y)) => x.cmp(&y),
        // Per SemVer 2.0.0, numeric identifiers always have lower precedence than non-numeric.
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()),
    }
}

fn cmp_parsed(a: &ParsedVersion, b: &ParsedVersion) -> Ordering {
    let len = a.core.len().max(b.core.len());
    for i in 0..len {
        let x = a.core.get(i).copied().unwrap_or(0);
        let y = b.core.get(i).copied().unwrap_or(0);
        match x.cmp(&y) {
            Ordering::Equal => {}
            ord => return ord,
        }
    }
    match (a.prerelease.is_empty(), b.prerelease.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (x, y) in a.prerelease.iter().zip(b.prerelease.iter()) {
                match cmp_pre_ident(x, y) {
                    Ordering::Equal => {}
                    ord => return ord,
                }
            }
            a.prerelease.len().cmp(&b.prerelease.len())
        }
    }
}

/// Compare two version strings (SemVer + leading `v` + Steamodded `~BETA` + build metadata).
/// Returns `None` if either string isn't a recognizable version (e.g. a branch name or commit SHA).
pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    Some(cmp_parsed(&parse_version(a)?, &parse_version(b)?))
}

/// Check if `version` satisfies a Steamodded/SemVer constraint string like
/// `">=1.0.0~BETA-0827c"`, `"<=2.0"`, `"~1.2.3"`, `"^1.2"`, `"*"`, `">=1.0, <<2.0"`.
/// Returns `None` if `version` or a clause cannot be parsed as a version.
pub fn version_matches(version: &str, constraint: &str) -> Option<bool> {
    let v = parse_version(version)?;
    let constraint = constraint.trim();
    if constraint.is_empty() || matches!(constraint, "*" | "x" | "X") {
        return Some(true);
    }
    for raw_clause in constraint.split(',') {
        let clause = raw_clause.trim();
        if clause.is_empty() || matches!(clause, "*" | "x" | "X") {
            continue;
        }
        let ok = if let Some(rest) = clause.strip_prefix(">=") {
            cmp_parsed(&v, &parse_version(rest)?) != Ordering::Less
        } else if let Some(rest) = clause.strip_prefix("<=") {
            cmp_parsed(&v, &parse_version(rest)?) != Ordering::Greater
        } else if let Some(rest) = clause.strip_prefix(">>") {
            cmp_parsed(&v, &parse_version(rest)?) == Ordering::Greater
        } else if let Some(rest) = clause.strip_prefix("<<") {
            cmp_parsed(&v, &parse_version(rest)?) == Ordering::Less
        } else if let Some(rest) = clause.strip_prefix("!=") {
            cmp_parsed(&v, &parse_version(rest)?) != Ordering::Equal
        } else if let Some(rest) = clause.strip_prefix("==") {
            cmp_parsed(&v, &parse_version(rest)?) == Ordering::Equal
        } else if let Some(rest) = clause.strip_prefix('>') {
            cmp_parsed(&v, &parse_version(rest)?) == Ordering::Greater
        } else if let Some(rest) = clause.strip_prefix('<') {
            cmp_parsed(&v, &parse_version(rest)?) == Ordering::Less
        } else if let Some(rest) = clause.strip_prefix('=') {
            cmp_parsed(&v, &parse_version(rest)?) == Ordering::Equal
        } else if let Some(rest) = clause.strip_prefix('~') {
            let base = parse_version(rest)?;
            if cmp_parsed(&v, &base) == Ordering::Less {
                false
            } else if base.core.len() == 1 {
                match base.core[0].checked_add(1) {
                    Some(next) => {
                        let upper = ParsedVersion {
                            core: vec![next, 0, 0],
                            prerelease: vec![],
                        };
                        cmp_parsed(&v, &upper) == Ordering::Less
                    }
                    None => true,
                }
            } else {
                let maj = base.core[0];
                let min = base.core.get(1).copied().unwrap_or(0);
                match min.checked_add(1) {
                    Some(next_min) => {
                        let upper = ParsedVersion {
                            core: vec![maj, next_min, 0],
                            prerelease: vec![],
                        };
                        cmp_parsed(&v, &upper) == Ordering::Less
                    }
                    None => true,
                }
            }
        } else if let Some(rest) = clause.strip_prefix('^') {
            let base = parse_version(rest)?;
            if cmp_parsed(&v, &base) == Ordering::Less {
                false
            } else {
                let maj = base.core.first().copied().unwrap_or(0);
                let min = base.core.get(1).copied().unwrap_or(0);
                let pat = base.core.get(2).copied().unwrap_or(0);
                let upper = if maj > 0 {
                    maj.checked_add(1).map(|n| vec![n, 0, 0])
                } else if min > 0 || base.core.len() <= 2 {
                    min.checked_add(1).map(|n| vec![0, n, 0])
                } else {
                    pat.checked_add(1).map(|n| vec![0, 0, n])
                };
                match upper {
                    Some(core) => {
                        let upper = ParsedVersion {
                            core,
                            prerelease: vec![],
                        };
                        cmp_parsed(&v, &upper) == Ordering::Less
                    }
                    None => true,
                }
            }
        } else if clause.ends_with(".*") || clause.ends_with(".x") || clause.ends_with(".X") {
            let prefix = &clause[..clause.len() - 2];
            let base = parse_version(prefix)?;
            base.core
                .iter()
                .enumerate()
                .all(|(i, &seg)| v.core.get(i).copied().unwrap_or(0) == seg)
        } else {
            cmp_parsed(&v, &parse_version(clause)?) == Ordering::Equal
        };
        if !ok {
            return Some(false);
        }
    }
    Some(true)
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
    if key.is_empty() {
        return None;
    }
    match key.as_str() {
        "steamodded" | "smods" => return index.get(STEAMODDED_ID),
        "talisman" | "amulet" | "cdataman" => return index.get(TALISMAN_ID),
        _ => {}
    }
    let rank = |m: &ModEntry| match m.source {
        Source::Bmi => 0,
        Source::Builtin => 1,
        Source::Github => 2,
        Source::Thunderstore => 3,
        Source::Url => 4,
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

/// Everything already enabled in the Mods folder, as normalized names/ids that
/// dependencies can match against. Disabled mods (`.lovelyignore`) don't count.
pub fn installed_names(installed: &[InstalledMod]) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut insert = |s: &str| {
        let k = norm(s);
        if !k.is_empty() {
            out.insert(k);
        }
    };
    for m in installed.iter().filter(|m| m.enabled) {
        insert(&m.folder);
        if let Some(mk) = &m.marker {
            insert(&mk.title);
        }
        if let Some(man) = find_manifest(&m.path) {
            for id in man.ids() {
                insert(&id);
            }
        }
        // smods ships without a manifest of its own
        let f = m.folder.to_lowercase();
        if f.starts_with("smods") || f.starts_with("steamodded") {
            insert("steamodded");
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

    #[test]
    fn dep_name_strips_all_constraint_operators_and_empty_ids_ignored() {
        assert_eq!(dep_name("Talisman!=2.0"), "Talisman");
        assert_eq!(dep_name("Talisman~2.0"), "Talisman");
        assert_eq!(dep_name("Talisman^2.0"), "Talisman");
        assert_eq!(dep_name("Talisman*"), "Talisman");
        assert_eq!(dep_name("Talisman (<<3.0.0)"), "Talisman");

        let m = parse_manifest(r#"{"id":"MyMod","main_file":"m.lua","provides":["", "(>=1.0)", "Alias"]}"#).unwrap();
        assert_eq!(m.ids(), vec!["MyMod", "Alias"]);
    }

    #[test]
    fn find_by_mod_id_ranks_builtin_above_thunderstore_and_rejects_empty_key() {
        let index = ModIndex {
            generated_at: 0,
            mods: vec![
                entry("ts:random-Cryptid", "Cryptid", Source::Thunderstore, &["Cryptid"]),
                entry("builtin:cryptid", "Cryptid", Source::Builtin, &["Cryptid"]),
                entry("gh:x/sym", "---", Source::Github, &["---"]),
            ],
        };
        assert_eq!(
            find_by_mod_id(&index, "Cryptid").map(|m| m.id.as_str()),
            Some("builtin:cryptid")
        );
        assert!(find_by_mod_id(&index, "---").is_none());
        assert!(find_by_mod_id(&index, "").is_none());
    }

    #[test]
    fn installed_names_ignores_disabled_mods() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("OffMod")).unwrap();
        std::fs::write(
            tmp.path().join("OffMod/m.json"),
            r#"{"id":"OffDep","main_file":"m.lua"}"#,
        )
        .unwrap();
        let installed = vec![InstalledMod {
            folder: "OffMod".into(),
            path: tmp.path().join("OffMod"),
            enabled: false,
            marker: None,
        }];
        let have = installed_names(&installed);
        assert!(!have.contains("offdep"));
        assert!(!have.contains("offmod"));
    }

    #[test]
    fn compares_versions_with_semver_v_prefix_prerelease_build_and_non_numeric() {
        assert_eq!(compare_versions("v1.2.3", "1.2.3"), Some(Ordering::Equal));
        assert_eq!(compare_versions("V1.2", "1.2.0"), Some(Ordering::Equal));
        assert_eq!(
            compare_versions("1.2.3+build.1", "1.2.3+build.99"),
            Some(Ordering::Equal)
        );
        assert_eq!(
            compare_versions("1.0.0-alpha.1", "1.0.0"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("1.0.0-alpha.2", "1.0.0-alpha.10"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("1.0.0-1", "1.0.0-alpha"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("1.0.0~BETA-0827c", "1.0.0~BETA-0827d"),
            Some(Ordering::Less)
        );
        assert_eq!(
            compare_versions("1.0.0~BETA-0827c", "1.0.0"),
            Some(Ordering::Less)
        );
        assert_eq!(compare_versions("1.0.0a", "1.0.0b"), Some(Ordering::Less));
        assert_eq!(compare_versions("1.0.0a", "1.0.0"), Some(Ordering::Less));
        assert_eq!(compare_versions("main", "1.0.0"), None);
        assert_eq!(compare_versions("vortex", "1.0.0"), None);
    }

    #[test]
    fn evaluates_version_constraints() {
        assert_eq!(version_matches("1.5.0", ">=1.0.0, <<2.0.0"), Some(true));
        assert_eq!(version_matches("2.0.0", ">=1.0.0, <<2.0.0"), Some(false));
        assert_eq!(version_matches("1.2.5", "~1.2.3"), Some(true));
        assert_eq!(version_matches("1.3.0", "~1.2.3"), Some(false));
        assert_eq!(version_matches("1.9.9", "^1.2.3"), Some(true));
        assert_eq!(version_matches("2.0.0", "^1.2.3"), Some(false));
        assert_eq!(version_matches("0.2.9", "^0.2.3"), Some(true));
        assert_eq!(version_matches("0.3.0", "^0.2.3"), Some(false));
        assert_eq!(version_matches("0.0.3", "^0.0.3"), Some(true));
        assert_eq!(version_matches("0.0.4", "^0.0.3"), Some(false));
        assert_eq!(version_matches("1.2.3", "*"), Some(true));
        assert_eq!(version_matches("1.2.9", "1.2.*"), Some(true));
        assert_eq!(version_matches("1.3.0", "1.2.*"), Some(false));
        assert_eq!(version_matches("1.0.0", "!=1.0.0"), Some(false));
        assert_eq!(version_matches("1.0.1", "!=1.0.0"), Some(true));
        assert_eq!(
            version_matches("1.0.0~BETA-0900a", ">=1.0.0~BETA-0827c"),
            Some(true)
        );
        assert_eq!(version_matches("main", ">=1.0.0"), None);
    }
}
