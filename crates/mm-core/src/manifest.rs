//! Steamodded mod manifests (the `.json` file in a mod's folder with `id`,
//! `main_file`, `dependencies`...) and turning their dependencies into things
//! we can install.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::index::{STEAMODDED_ID, TALISMAN_ID};
use crate::install::InstalledMod;
use crate::model::{
    ModEntry, ModIndex, ModLookup, eq_normalized_mod_name, normalize_mod_name,
    normalize_mod_name_into, source_rank,
};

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
        let mut out = Vec::with_capacity(1 + self.provides.len());
        out.push(self.id.clone());
        for p in &self.provides {
            out.push(dep_name_str(p).to_string());
        }
        out
    }
}

/// Parse a Steamodded manifest. Thunderstore's `manifest.json` (no `id`) and
/// random json files don't count.
pub fn parse_manifest(json: &str) -> Option<Manifest> {
    let m: Manifest = serde_json::from_str(json)
        .or_else(|_| serde_json::from_str(&crate::index::lenient_json(json)))
        .ok()?;
    (!m.id.trim().is_empty() && !m.main_file.trim().is_empty()).then_some(m)
}

/// Parse a Steamodded manifest directly from raw bytes (avoids UTF-8 copying on valid JSON).
pub fn parse_manifest_bytes(bytes: &[u8]) -> Option<Manifest> {
    let m: Manifest = serde_json::from_slice(bytes)
        .or_else(|_| {
            let s = std::str::from_utf8(bytes).map_err(|_| ())?;
            serde_json::from_str(&crate::index::lenient_json(s)).map_err(|_| ())
        })
        .ok()?;
    (!m.id.trim().is_empty() && !m.main_file.trim().is_empty()).then_some(m)
}

/// Json files that are never mod manifests.
pub fn skip_json(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.len() < 5 || !bytes[bytes.len() - 5..].eq_ignore_ascii_case(b".json") {
        return true;
    }
    name.eq_ignore_ascii_case("package.json")
        || name.eq_ignore_ascii_case("package-lock.json")
        || name.eq_ignore_ascii_case("tsconfig.json")
        || name.eq_ignore_ascii_case("jsconfig.json")
        || name.eq_ignore_ascii_case(".luarc.json")
}

fn scan_dir_for_manifest(d: &Path, subdirs: Option<&mut Vec<PathBuf>>) -> Option<Manifest> {
    let mut json_files: Vec<(std::ffi::OsString, PathBuf)> = Vec::new();
    let mut subdirs = subdirs;
    for entry in std::fs::read_dir(d).ok()?.flatten() {
        let fname = entry.file_name();
        let name = fname.to_string_lossy();
        let is_candidate_json = !skip_json(&name);

        if !is_candidate_json && subdirs.is_none() {
            continue;
        }

        let ft = entry.file_type().ok();
        if is_candidate_json {
            let is_file = match ft {
                Some(t) if t.is_file() => true,
                Some(t) if t.is_dir() => false,
                _ => entry.path().is_file(),
            };
            if is_file {
                json_files.push((fname, entry.path()));
                continue;
            }
        }
        if let Some(dirs) = subdirs.as_deref_mut() {
            let is_dir = match ft {
                Some(t) if t.is_dir() => true,
                Some(t) if t.is_file() => false,
                _ => entry.path().is_dir(),
            };
            if is_dir {
                dirs.push(entry.path());
            }
        }
    }
    if json_files.len() > 1 {
        json_files.sort_by(|a, b| a.0.cmp(&b.0));
    }
    for (_, path) in json_files {
        if let Ok(bytes) = std::fs::read(&path)
            && let Some(m) = parse_manifest_bytes(&bytes)
        {
            return Some(m);
        }
    }
    None
}

/// Find the manifest in an installed mod folder (top level or one folder down).
pub fn find_manifest(dir: &Path) -> Option<Manifest> {
    let mut subdirs = Vec::new();
    if let Some(m) = scan_dir_for_manifest(dir, Some(&mut subdirs)) {
        return Some(m);
    }
    for sub in subdirs {
        if let Some(m) = scan_dir_for_manifest(&sub, None) {
            return Some(m);
        }
    }
    None
}

/// Borrowed zero-allocation version of [`dep_name`].
/// `"Talisman (>=2.0.0)"` -> `"Talisman"`
#[inline]
pub fn dep_name_str(dep: &str) -> &str {
    dep.split(['(', '<', '>', '=']).next().unwrap_or("").trim()
}

/// `"Talisman (>=2.0.0)"` -> `"Talisman"`
pub fn dep_name(dep: &str) -> String {
    dep_name_str(dep).to_string()
}

/// Borrowed zero-allocation iterator over alternatives in a dependency string.
/// `"Cryptid | Talisman (>=2)"` -> yields `"Cryptid"`, `"Talisman"`.
pub fn dep_alternatives_iter(dep: &str) -> impl Iterator<Item = &str> {
    dep.split('|').map(dep_name_str).filter(|s| !s.is_empty())
}

/// `"Cryptid | Talisman (>=2)"` -> `["Cryptid", "Talisman"]`: any one of them is enough.
pub fn dep_alternatives(dep: &str) -> Vec<String> {
    dep_alternatives_iter(dep).map(String::from).collect()
}

/// Dependencies the manager doesn't install as mods.
#[inline]
fn is_ignored(id: &str) -> bool {
    id.eq_ignore_ascii_case("lovely")
        || id.eq_ignore_ascii_case("balatro")
        || id.eq_ignore_ascii_case("love")
        || id.eq_ignore_ascii_case("love2d")
}

#[inline]
fn starts_with_ascii_ci(s: &str, prefix: &[u8]) -> bool {
    s.as_bytes()
        .get(..prefix.len())
        .is_some_and(|b| b.eq_ignore_ascii_case(prefix))
}

fn find_by_normalized_key_linear<'a>(index: &'a ModIndex, key: &str) -> Option<&'a ModEntry> {
    match key {
        "steamodded" | "smods" => return index.get(STEAMODDED_ID),
        "talisman" | "amulet" | "cdataman" => return index.get(TALISMAN_ID),
        _ => {}
    }
    let mut best_by_id: Option<(u8, &'a ModEntry)> = None;
    let mut best_by_name: Option<(u8, &'a ModEntry)> = None;
    for m in &index.mods {
        let rank = source_rank(m.source);
        if best_by_id.is_none_or(|(best_r, _)| rank < best_r)
            && m.mod_ids
                .iter()
                .any(|i| eq_normalized_mod_name(i, key))
        {
            best_by_id = Some((rank, m));
            if rank == 0 {
                return Some(m);
            }
            continue;
        }
        if best_by_id.is_none()
            && best_by_name.is_none_or(|(best_r, _)| rank < best_r)
            && (eq_normalized_mod_name(&m.title, key)
                || m.folder_name
                    .as_deref()
                    .is_some_and(|f| eq_normalized_mod_name(f, key)))
        {
            best_by_name = Some((rank, m));
        }
    }
    best_by_id.or(best_by_name).map(|(_, m)| m)
}

/// The index entry that best matches a Steamodded mod id.
pub fn find_by_mod_id<'a>(index: &'a ModIndex, id: &str) -> Option<&'a ModEntry> {
    let key = normalize_mod_name(id);
    find_by_normalized_key_linear(index, &key)
}

/// Everything already in the Mods folder, as normalized names/ids that
/// dependencies can match against.
pub fn installed_names(installed: &[InstalledMod]) -> HashSet<String> {
    let mut out = HashSet::with_capacity(installed.len() * 3);
    for m in installed {
        out.insert(normalize_mod_name(&m.folder));
        if let Some(mk) = &m.marker {
            out.insert(normalize_mod_name(&mk.title));
        }
        if let Some(man) = find_manifest(&m.path) {
            out.insert(normalize_mod_name(&man.id));
            for p in &man.provides {
                out.insert(normalize_mod_name(dep_name_str(p)));
            }
        }
        // smods ships without a manifest of its own
        if starts_with_ascii_ci(&m.folder, b"smods")
            || starts_with_ascii_ci(&m.folder, b"steamodded")
        {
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

/// Fast O(D) version of [`check_deps`] using a prebuilt [`ModLookup`].
pub fn check_deps_with_lookup(
    deps: &[String],
    have: &HashSet<String>,
    lookup: &ModLookup<'_>,
) -> DepCheck {
    let mut out = DepCheck::default();
    let mut added: HashSet<&str> = HashSet::new();
    let mut norm_buf = String::new();
    let mut alts: Vec<&str> = Vec::new();

    for dep in deps {
        alts.clear();
        let mut satisfied = false;
        for a in dep_alternatives_iter(dep) {
            if is_ignored(a) {
                continue;
            }
            normalize_mod_name_into(a, &mut norm_buf);
            if have.contains(norm_buf.as_str()) {
                satisfied = true;
                break;
            }
            alts.push(a);
        }
        if satisfied || alts.is_empty() {
            continue;
        }
        let found = alts.iter().find_map(|a| {
            normalize_mod_name_into(a, &mut norm_buf);
            lookup.find_by_normalized_key(&norm_buf)
        });
        match found {
            Some(e) => {
                if added.insert(e.id.as_str()) {
                    out.install.push(e.id.clone());
                }
            }
            None => out.missing.push(alts.join(" or ")),
        }
    }
    out
}

/// Work out what a mod's manifest dependencies still need.
pub fn check_deps(deps: &[String], have: &HashSet<String>, index: &ModIndex) -> DepCheck {
    let mut out = DepCheck::default();
    let mut norm_buf = String::new();

    // First pass: filter ignored and already-installed deps without touching `index`.
    let mut unresolved: Vec<Vec<(&str, String)>> = Vec::new();
    for dep in deps {
        let mut group: Vec<(&str, String)> = Vec::new();
        let mut satisfied = false;
        for a in dep_alternatives_iter(dep) {
            if is_ignored(a) {
                continue;
            }
            normalize_mod_name_into(a, &mut norm_buf);
            if have.contains(norm_buf.as_str()) {
                satisfied = true;
                break;
            }
            group.push((a, norm_buf.clone()));
        }
        if !satisfied && !group.is_empty() {
            unresolved.push(group);
        }
    }

    if unresolved.is_empty() {
        return out;
    }

    let mut added: HashSet<&str> = HashSet::new();
    let total_alts: usize = unresolved.iter().map(Vec::len).sum();

    if total_alts == 1 {
        let group = &unresolved[0];
        let (raw, key) = &group[0];
        match find_by_normalized_key_linear(index, key) {
            Some(e) => out.install.push(e.id.clone()),
            None => out.missing.push((*raw).to_string()),
        }
        return out;
    }

    // Batch-resolve all unique non-alias keys in a single O(N) pass over `index.mods`.
    type BestMatch<'a> = (Option<(u8, &'a ModEntry)>, Option<(u8, &'a ModEntry)>);
    let mut smods_entry: Option<&ModEntry> = None;
    let mut talisman_entry: Option<&ModEntry> = None;
    let mut need_smods = false;
    let mut need_talisman = false;
    let mut targets: HashMap<&str, BestMatch<'_>> = HashMap::with_capacity(total_alts);

    for group in &unresolved {
        for (_, key) in group {
            match key.as_str() {
                "steamodded" | "smods" => need_smods = true,
                "talisman" | "amulet" | "cdataman" => need_talisman = true,
                k => {
                    targets.entry(k).or_insert((None, None));
                }
            }
        }
    }

    let mut remaining_non_rank0 = targets.len();
    for m in &index.mods {
        if need_smods && smods_entry.is_none() && m.id == STEAMODDED_ID {
            smods_entry = Some(m);
        }
        if need_talisman && talisman_entry.is_none() && m.id == TALISMAN_ID {
            talisman_entry = Some(m);
        }
        if remaining_non_rank0 > 0 {
            let rank = source_rank(m.source);
            for mid in &m.mod_ids {
                normalize_mod_name_into(mid, &mut norm_buf);
                if let Some((best_id, _)) = targets.get_mut(norm_buf.as_str())
                    && best_id.is_none_or(|(r, _)| rank < r)
                {
                    let was_rank0 = best_id.is_some_and(|(r, _)| r == 0);
                    *best_id = Some((rank, m));
                    if rank == 0 && !was_rank0 {
                        remaining_non_rank0 -= 1;
                    }
                }
            }
            normalize_mod_name_into(&m.title, &mut norm_buf);
            if let Some((best_id, best_name)) = targets.get_mut(norm_buf.as_str())
                && best_id.is_none()
                && best_name.is_none_or(|(r, _)| rank < r)
            {
                *best_name = Some((rank, m));
            }
            if let Some(folder) = &m.folder_name {
                normalize_mod_name_into(folder, &mut norm_buf);
                if let Some((best_id, best_name)) = targets.get_mut(norm_buf.as_str())
                    && best_id.is_none()
                    && best_name.is_none_or(|(r, _)| rank < r)
                {
                    *best_name = Some((rank, m));
                }
            }
        }
        if remaining_non_rank0 == 0
            && (!need_smods || smods_entry.is_some())
            && (!need_talisman || talisman_entry.is_some())
        {
            break;
        }
    }

    for group in &unresolved {
        let found = group.iter().find_map(|(_, key)| match key.as_str() {
            "steamodded" | "smods" => smods_entry,
            "talisman" | "amulet" | "cdataman" => talisman_entry,
            k => targets
                .get(k)
                .and_then(|(by_id, by_name)| by_id.or(*by_name))
                .map(|(_, m)| m),
        });
        match found {
            Some(e) => {
                if added.insert(e.id.as_str()) {
                    out.install.push(e.id.clone());
                }
            }
            None => {
                let joined = group
                    .iter()
                    .map(|(raw, _)| *raw)
                    .collect::<Vec<_>>()
                    .join(" or ");
                out.missing.push(joined);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::model::Source;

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
    fn finds_manifest_in_nested_folder_and_skip_json_is_case_insensitive() {
        assert!(skip_json("readme.txt"));
        assert!(skip_json("PACKAGE.JSON"));
        assert!(skip_json("Package-Lock.json"));
        assert!(skip_json("TSCONFIG.JSON"));
        assert!(skip_json(".LUARC.JSON"));
        assert!(!skip_json("MOD.JSON"));
        assert!(!skip_json("manifest.json"));

        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("main.lua"), "return {}").unwrap();
        let sub = tmp.path().join("submod");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(
            sub.join("MOD.JSON"),
            r#"{"id":"Nested","main_file":"main.lua",}"#,
        )
        .unwrap();
        let m = find_manifest(tmp.path()).unwrap();
        assert_eq!(m.id, "Nested");
    }

    #[test]
    fn check_deps_with_lookup_matches_batch_and_single_paths() {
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
        let lookup = index.lookup();
        let have: HashSet<String> = ["steamodded".to_string()].into();

        // Single unresolved dep path
        let single = vec!["Cryptid (>=0.5)".to_string()];
        assert_eq!(
            check_deps(&single, &have, &index),
            check_deps_with_lookup(&single, &have, &lookup)
        );

        // Multi-dep batch path with duplicates, alternatives, ignored, and missing
        let multi: Vec<String> = [
            "Steamodded (>=1.0)",
            "Lovely (>=0.9)",
            "Cryptid",
            "Cryptid (>=0.5)",
            "Lib_Thing",
            "Talisman | Amulet",
            "MissingA | MissingB",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let batch_res = check_deps(&multi, &have, &index);
        let lookup_res = check_deps_with_lookup(&multi, &have, &lookup);
        assert_eq!(batch_res, lookup_res);
        assert_eq!(batch_res.install, vec!["bmi:x@Cryptid", "gh:a/b", TALISMAN_ID]);
        assert_eq!(batch_res.missing, vec!["MissingA or MissingB"]);
    }
}
