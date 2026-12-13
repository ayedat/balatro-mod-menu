//! Steamodded mod manifests (the `.json` file in a mod's folder with `id`,
//! `main_file`, `dependencies`...) and turning their dependencies into things
//! we can install.

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::index::{STEAMODDED_ID, TALISMAN_ID};
use crate::install::InstalledMod;
use crate::model::{
    ModEntry, ModIndex, ModLookup, Source, eq_normalized_mod_name, normalize_mod_name,
    normalize_mod_name_into,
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
        let id = self.id.trim();
        if !id.is_empty() {
            out.push(id.to_string());
        }
        for p in &self.provides {
            let name = dep_name_str(p);
            if !name.is_empty() {
                out.push(name.to_string());
            }
        }
        out
    }
}

/// Parse a Steamodded manifest. Thunderstore's `manifest.json` (no `id`) and
/// random json files don't count.
///
/// Valid JSON is parsed directly. Trailing commas and other lenient forms fall
/// back to [`crate::index::lenient_json`].
pub fn parse_manifest(json: &str) -> Option<Manifest> {
    let json = json.strip_prefix('\u{feff}').unwrap_or(json);
    let m: Manifest = serde_json::from_str(json)
        .or_else(|_| serde_json::from_str(&crate::index::lenient_json(json)))
        .ok()?;
    (!m.id.trim().is_empty() && !m.main_file.trim().is_empty()).then_some(m)
}

/// Parse a Steamodded manifest directly from raw bytes (avoids UTF-8 copying on valid JSON).
pub fn parse_manifest_bytes(bytes: &[u8]) -> Option<Manifest> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let m: Manifest = if let Ok(m) = serde_json::from_slice(bytes) {
        m
    } else {
        let s = std::str::from_utf8(bytes).ok()?;
        serde_json::from_str(&crate::index::lenient_json(s)).ok()?
    };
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
        || name.eq_ignore_ascii_case(".mm.json")
        || name.eq_ignore_ascii_case(crate::share::PROJECT_FILE)
}

fn is_file_entry(entry: &std::fs::DirEntry, ft: Option<std::fs::FileType>) -> bool {
    match ft {
        Some(t) if t.is_file() => true,
        Some(t) if t.is_dir() => false,
        _ => entry.path().is_file(),
    }
}

fn is_dir_entry(entry: &std::fs::DirEntry, ft: Option<std::fs::FileType>) -> bool {
    match ft {
        Some(t) if t.is_dir() => true,
        Some(t) if t.is_file() => false,
        _ => entry.path().is_dir(),
    }
}

fn scan_dir_for_manifest(d: &Path, mut subdirs: Option<&mut Vec<PathBuf>>) -> Option<Manifest> {
    let mut json_files: Vec<(std::ffi::OsString, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(d).ok()?.flatten() {
        let fname = entry.file_name();
        let name = fname.to_string_lossy();
        let is_candidate_json = !skip_json(&name);
        let ft = entry.file_type().ok();
        if is_candidate_json && is_file_entry(&entry, ft) {
            json_files.push((fname, entry.path()));
            continue;
        }
        if let Some(dirs) = subdirs.as_deref_mut()
            && !name.starts_with('.')
            && is_dir_entry(&entry, ft)
        {
            dirs.push(entry.path());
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
    subdirs.sort();
    for sub in subdirs {
        if let Some(m) = scan_dir_for_manifest(&sub, None) {
            return Some(m);
        }
    }
    None
}

/// Characters that start a Steamodded/SemVer constraint (`>=`, `~=`, `!=`, `>>`, `^`, `*`, ...).
const CONSTRAINT_CHARS: &[char] = &['(', '<', '>', '=', '!', '~', '^', '*'];

/// Borrowed zero-allocation version of [`dep_name`].
/// `"Talisman (>=2.0.0)"` -> `"Talisman"`
#[inline]
pub fn dep_name_str(dep: &str) -> &str {
    dep.split(CONSTRAINT_CHARS).next().unwrap_or("").trim()
}

/// `"Talisman (>=2.0.0)"` -> `"Talisman"`
pub fn dep_name(dep: &str) -> String {
    dep_name_str(dep).to_string()
}

/// `"Cryptid | Talisman (>=2)"` -> `[("Cryptid", None), ("Talisman", Some(">=2"))]`.
pub fn dep_specs(dep: &str) -> Vec<(String, Option<String>)> {
    dep.split('|')
        .filter_map(|part| {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }
            let idx = part.find(CONSTRAINT_CHARS);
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

/// Borrowed zero-allocation iterator over alternatives in a dependency string.
/// `"Cryptid | Talisman (>=2)"` -> yields `"Cryptid"`, `"Talisman"`.
pub fn dep_alternatives_iter(dep: &str) -> impl Iterator<Item = &str> {
    dep.split('|').map(dep_name_str).filter(|s| !s.is_empty())
}

/// `"Cryptid | Talisman (>=2)"` -> `["Cryptid", "Talisman"]`: any one of them is enough.
pub fn dep_alternatives(dep: &str) -> Vec<String> {
    dep_alternatives_iter(dep).map(str::to_string).collect()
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
        let digit_end = seg.bytes().take_while(u8::is_ascii_digit).count();
        if digit_end == 0 {
            return None;
        }
        let num = seg[..digit_end].parse::<u128>().ok()?;
        core.push(num);
        if digit_end < seg.len() {
            // Trailing non-numeric suffix (`1.0.0a`, `1.0.0beta`) only on the last core segment.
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
    let a_num = a
        .bytes()
        .all(|c| c.is_ascii_digit())
        .then(|| a.parse::<u128>().ok())
        .flatten();
    let b_num = b
        .bytes()
        .all(|c| c.is_ascii_digit())
        .then(|| b.parse::<u128>().ok())
        .flatten();
    match (a_num, b_num) {
        (Some(x), Some(y)) => x.cmp(&y),
        // Per SemVer 2.0.0, numeric identifiers have lower precedence than non-numeric.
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

/// Lower is better. Builtin sits above Github so a shipped copy beats a
/// Thunderstore (or Github) listing of the same mod id. Equal ranks keep the
/// first match.
fn dep_source_rank(source: Source) -> u8 {
    match source {
        Source::Bmi => 0,
        Source::Builtin => 1,
        Source::Github => 2,
        Source::Thunderstore => 3,
        Source::Url => 4,
    }
}

fn find_by_normalized_key_linear<'a>(index: &'a ModIndex, key: &str) -> Option<&'a ModEntry> {
    if key.is_empty() {
        return None;
    }
    match key {
        "steamodded" | "smods" => return index.get(STEAMODDED_ID),
        "talisman" | "amulet" | "cdataman" => return index.get(TALISMAN_ID),
        _ => {}
    }
    let mut best_by_id: Option<(u8, &'a ModEntry)> = None;
    let mut best_by_name: Option<(u8, &'a ModEntry)> = None;
    for m in &index.mods {
        let rank = dep_source_rank(m.source);
        if best_by_id.is_none_or(|(best_r, _)| rank < best_r)
            && m.mod_ids.iter().any(|i| eq_normalized_mod_name(i, key))
        {
            if rank == 0 {
                return Some(m);
            }
            best_by_id = Some((rank, m));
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

fn remember_name(out: &mut HashSet<String>, buf: &mut String, s: &str) {
    normalize_mod_name_into(s, buf);
    if !buf.is_empty() {
        out.insert(std::mem::take(buf));
    }
}

/// Everything already enabled in the Mods folder, as normalized names/ids that
/// dependencies can match against. Disabled mods (`.lovelyignore`) don't count.
pub fn installed_names(installed: &[InstalledMod]) -> HashSet<String> {
    let mut out = HashSet::with_capacity(installed.len() * 3);
    let mut buf = String::new();
    for m in installed.iter().filter(|m| m.enabled) {
        remember_name(&mut out, &mut buf, &m.folder);
        if let Some(mk) = &m.marker {
            remember_name(&mut out, &mut buf, &mk.title);
        }
        if let Some(man) = find_manifest(&m.path) {
            for id in man.ids() {
                remember_name(&mut out, &mut buf, &id);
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

fn push_resolved<'a>(out: &mut DepCheck, added: &mut HashSet<&'a str>, entry: &'a ModEntry) {
    if added.insert(entry.id.as_str()) {
        out.install.push(entry.id.clone());
    }
}

/// Fast path of [`check_deps`] using a prebuilt [`ModLookup`] for the index
/// borrow. Ranking matches [`find_by_mod_id`] (builtin/bmi above thunderstore,
/// first match on a tie), including the single-pass batch inside [`check_deps`].
pub fn check_deps_with_lookup(
    deps: &[String],
    have: &HashSet<String>,
    lookup: &ModLookup<'_>,
) -> DepCheck {
    check_deps(deps, have, lookup.index())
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
            if !norm_buf.is_empty() && have.contains(norm_buf.as_str()) {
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
            Some(e) => push_resolved(&mut out, &mut added, e),
            None => out.missing.push((*raw).to_string()),
        }
        return out;
    }

    // Batch-resolve all unique non-alias keys in a single pass over `index.mods`.
    // (id match, name match). Lower rank wins; equal rank keeps the first.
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
                k if !k.is_empty() => {
                    targets.entry(k).or_insert((None, None));
                }
                _ => {}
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
            let rank = dep_source_rank(m.source);
            for mid in &m.mod_ids {
                normalize_mod_name_into(mid, &mut norm_buf);
                if norm_buf.is_empty() {
                    continue;
                }
                if let Some(slot) = targets.get_mut(norm_buf.as_str()) {
                    let current = slot.0.as_ref().map(|(r, _)| *r);
                    if current.is_none_or(|r| rank < r) {
                        slot.0 = Some((rank, m));
                        if rank == 0 && current != Some(0) {
                            remaining_non_rank0 -= 1;
                        }
                    }
                }
            }
            normalize_mod_name_into(&m.title, &mut norm_buf);
            if !norm_buf.is_empty()
                && let Some(slot) = targets.get_mut(norm_buf.as_str())
            {
                let name_rank = slot.1.as_ref().map(|(r, _)| *r);
                if slot.0.is_none() && name_rank.is_none_or(|r| rank < r) {
                    slot.1 = Some((rank, m));
                }
            }
            if let Some(folder) = &m.folder_name {
                normalize_mod_name_into(folder, &mut norm_buf);
                if !norm_buf.is_empty()
                    && let Some(slot) = targets.get_mut(norm_buf.as_str())
                {
                    let name_rank = slot.1.as_ref().map(|(r, _)| *r);
                    if slot.0.is_none() && name_rank.is_none_or(|r| rank < r) {
                        slot.1 = Some((rank, m));
                    }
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
        let found = group.iter().find_map(|(_, key)| {
            if key.is_empty() {
                return None;
            }
            match key.as_str() {
                "steamodded" | "smods" => smods_entry,
                "talisman" | "amulet" | "cdataman" => talisman_entry,
                k => targets.get(k).copied().and_then(|(by_id, by_name)| {
                    by_id
                        .map(|(_, entry)| entry)
                        .or_else(|| by_name.map(|(_, entry)| entry))
                }),
            }
        });
        match found {
            Some(e) => push_resolved(&mut out, &mut added, e),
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
        assert!(skip_json(".MM.JSON"));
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
        assert_eq!(
            batch_res.install,
            vec!["bmi:x@Cryptid", "gh:a/b", TALISMAN_ID]
        );
        assert_eq!(batch_res.missing, vec!["MissingA or MissingB"]);
    }

    #[test]
    fn dep_name_strips_all_constraint_operators_and_empty_ids_ignored() {
        assert_eq!(dep_name("Talisman!=2.0"), "Talisman");
        assert_eq!(dep_name("Talisman~2.0"), "Talisman");
        assert_eq!(dep_name("Talisman^2.0"), "Talisman");
        assert_eq!(dep_name("Talisman*"), "Talisman");
        assert_eq!(dep_name("Talisman (<<3.0.0)"), "Talisman");

        let m = parse_manifest(
            r#"{"id":"MyMod","main_file":"m.lua","provides":["", "(>=1.0)", "Alias"]}"#,
        )
        .unwrap();
        assert_eq!(m.ids(), vec!["MyMod", "Alias"]);
    }

    #[test]
    fn find_by_mod_id_ranks_builtin_above_thunderstore_and_rejects_empty_key() {
        let index = ModIndex {
            generated_at: 0,
            mods: vec![
                entry(
                    "ts:random-Cryptid",
                    "Cryptid",
                    Source::Thunderstore,
                    &["Cryptid"],
                ),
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
