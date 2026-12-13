//! Reads a lovely crash log and works out, in plain words, what went wrong,
//! which mod is most likely to blame and what the player can do about it.
//!
//! Everything here is grounded in the text Steamodded and lovely actually
//! write: Steamodded's crash handler logs `Oops! The game crashed` followed by
//! the Lua error and a stack dump whose frames end in `(from mod with id X)`,
//! then an `Additional Context:` block with the game, Steamodded and lovely
//! versions. Lovely logs `Pattern '...' on target 'card.lua' for pattern patch
//! from <path> resulted in no matches` when a mod's patch didn't apply.

use std::collections::HashSet;

use serde::Serialize;

use crate::install::InstalledMod;
use crate::manifest::{self, Manifest};
use crate::saves::{
    crash_start, extract_suspect_tokens, folder_is_framework, norm_name, resolve_suspects,
};

/// Talisman's global helpers. Calling one without Talisman loaded crashes with
/// `attempt to call global 'to_big' (a nil value)`.
const TALISMAN_GLOBALS: &[&str] = &["to_big", "lenient_bignum", "to_number", "is_number", "Talisman"];

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CrashCause {
    /// Two copies of Steamodded are loaded.
    DuplicateSteamodded,
    /// A mod used Talisman's big numbers but Talisman isn't turned on.
    NeedsTalisman,
    /// Talisman is on and a mod tripped over its big-number scores.
    BigNumbers,
    /// The mod asks for a newer Steamodded than the one installed.
    OldSteamodded { needed: String, have: Option<String> },
    /// The mod needs other mods that aren't installed or turned on.
    MissingDependency { names: Vec<String> },
    /// `require` couldn't find a Lua module.
    MissingModule { module: String },
    /// A lovely patch left a game file that no longer parses.
    BrokenPatch { file: String },
    /// An image, sound or script the mod needs is missing or unreadable.
    MissingFile { file: String },
    OutOfMemory,
    /// A plain Lua error inside a mod (nil value and friends).
    ModBug,
    Unknown,
}

/// Why a mod is on the suspect list.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// Named on the error line itself.
    Error,
    /// Shows up in the stack trace.
    Stack,
    /// One of its lovely patches didn't apply.
    Patch,
    /// Its manifest asks for something that's missing.
    Requirement,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Culprit {
    pub folder: String,
    pub title: String,
    pub version: Option<String>,
    pub enabled: bool,
    pub evidence: Vec<Evidence>,
    /// Set when the mod was made in the Create tab: the project id.
    pub creation: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CrashFix {
    /// Update the mod if a newer version is out (the UI hides it otherwise).
    Update { folder: String },
    Disable { folder: String },
    /// Download the same version again (files went missing or got mangled).
    Reinstall { folder: String },
    /// Rebuild a Create-tab mod from its project.
    ReinstallCreation { id: String, folder: String },
    /// Open a Create-tab project to look at the custom code.
    EditCreation { id: String },
    /// Install a missing mod by its Steamodded id or name.
    Install { name: String },
    UpdateSteamodded,
    /// Open the health check (it can remove duplicate Steamodded copies).
    HealthCheck,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct FailedPatch {
    /// Mod folder the patch came from, when it could be matched.
    pub folder: Option<String>,
    pub target: String,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct CrashInfo {
    /// The Lua error, without the file/line prefix.
    pub message: String,
    /// File (and line) the error happened in, as the log names it.
    pub location: Option<String>,
    pub cause: CrashCause,
    pub culprits: Vec<Culprit>,
    pub fixes: Vec<CrashFix>,
    pub game_version: Option<String>,
    pub smods_version: Option<String>,
    pub lovely_version: Option<String>,
    pub failed_patches: Vec<FailedPatch>,
}

impl Default for CrashInfo {
    fn default() -> Self {
        Self {
            message: String::new(),
            location: None,
            cause: CrashCause::Unknown,
            culprits: Vec::new(),
            fixes: Vec::new(),
            game_version: None,
            smods_version: None,
            lovely_version: None,
            failed_patches: Vec::new(),
        }
    }
}

struct ModFacts<'a> {
    m: &'a InstalledMod,
    manifest: Option<Manifest>,
    names: HashSet<String>,
    framework: bool,
}

impl ModFacts<'_> {
    fn title(&self) -> String {
        if let Some(t) = self.m.marker.as_ref().map(|m| m.title.trim()).filter(|t| !t.is_empty()) {
            return t.to_string();
        }
        if let Some(n) = self.manifest.as_ref().map(|m| m.name.trim()).filter(|n| !n.is_empty()) {
            return n.to_string();
        }
        self.m.folder.clone()
    }

    fn version(&self) -> Option<String> {
        self.manifest
            .as_ref()
            .map(|m| m.version.trim().to_string())
            .filter(|v| !v.is_empty())
            .or_else(|| self.m.marker.as_ref().map(|m| m.version.clone()))
            .filter(|v| !v.is_empty())
    }
}

fn facts(installed: &[InstalledMod]) -> Vec<ModFacts<'_>> {
    installed
        .iter()
        .map(|m| {
            let manifest = manifest::find_manifest(&m.path);
            let mut names = HashSet::new();
            names.insert(norm_name(&m.folder));
            if let Some(man) = &manifest {
                for id in man.ids() {
                    names.insert(norm_name(&id));
                }
                if !man.name.is_empty() {
                    names.insert(norm_name(&man.name));
                }
            }
            if let Some(mk) = &m.marker {
                names.insert(norm_name(&mk.title));
            }
            names.remove("");
            let framework = folder_is_framework(&m.folder)
                || names.contains("steamodded")
                || names.contains("smods");
            if framework {
                names.insert("steamodded".into());
            }
            ModFacts {
                m,
                manifest,
                names,
                framework,
            }
        })
        .collect()
}

/// Explain the latest crash in `text` (a whole lovely log).
pub fn explain(text: &str, installed: &[InstalledMod]) -> CrashInfo {
    let Some(start) = crash_start(text) else {
        return CrashInfo::default();
    };
    let tail = &text[start..];
    let (message, location, error_line) = error_message(tail);
    let mods = facts(installed);

    let mut info = CrashInfo {
        message,
        location,
        game_version: context_value(tail, "Balatro Version:"),
        smods_version: context_value(tail, "Modded Version:")
            .map(|v| v.trim_end_matches("-STEAMODDED").to_string()),
        lovely_version: context_value(tail, "Lovely Version:")
            .or_else(|| lovely_banner(text)),
        ..CrashInfo::default()
    };
    if info.smods_version.is_none() {
        info.smods_version = mods
            .iter()
            .filter(|f| f.framework && f.m.enabled)
            .find_map(|f| f.version());
    }

    // --- who to blame -----------------------------------------------------
    let err_tokens = extract_suspect_tokens(&error_line);
    let err_folders = resolve_suspects(&err_tokens, installed);
    let stack_end = tail
        .find("Additional Context:")
        .unwrap_or(tail.len())
        .min(64 * 1024);
    let stack = &tail[..floor_char_boundary(tail, stack_end)];
    let stack_folders = resolve_suspects(&extract_suspect_tokens(stack), installed);

    info.failed_patches = failed_patches(&text[..start], installed);
    let crash_file = info
        .location
        .as_deref()
        .map(base_file)
        .unwrap_or_default();

    let mut culprits: Vec<Culprit> = Vec::new();
    let add = |folder: &str, ev: Evidence, culprits: &mut Vec<Culprit>| {
        let Some(f) = mods.iter().find(|f| f.m.folder == folder) else {
            return;
        };
        if f.framework {
            return;
        }
        if let Some(c) = culprits.iter_mut().find(|c| c.folder == folder) {
            if !c.evidence.contains(&ev) {
                c.evidence.push(ev);
            }
            return;
        }
        culprits.push(Culprit {
            folder: folder.to_string(),
            title: f.title(),
            version: f.version(),
            enabled: f.m.enabled,
            evidence: vec![ev],
            creation: crate::creator::creation_id(&f.m.path),
        });
    };
    for f in &err_folders {
        add(f, Evidence::Error, &mut culprits);
    }
    for f in &stack_folders {
        add(f, Evidence::Stack, &mut culprits);
    }
    // A patch that missed the very file that crashed is a strong lead.
    if !crash_file.is_empty() {
        for p in &info.failed_patches {
            if let Some(folder) = &p.folder
                && base_file(&p.target) == crash_file
            {
                add(folder, Evidence::Patch, &mut culprits);
            }
        }
    }

    // --- what kind of crash ------------------------------------------------
    let msg = info.message.clone();
    let lower = msg.to_ascii_lowercase();
    let talisman_on = mods
        .iter()
        .any(|f| f.m.enabled && f.names.contains("talisman"));
    let in_vanilla_file = info
        .location
        .as_deref()
        .is_some_and(|l| !l.starts_with("[SMODS") && !l.contains("Mods/") && !l.contains("Mods\\"));

    let mut cause = if msg.contains("Duplicate installation of Steamodded")
        || msg.contains("duplicate label 'continue'")
        || msg.contains("'=' expected near 'Game'")
    {
        CrashCause::DuplicateSteamodded
    } else if lower.contains("not enough memory") || lower.contains("out of memory") {
        CrashCause::OutOfMemory
    } else if !talisman_on && calls_talisman(&msg) {
        CrashCause::NeedsTalisman
    } else if talisman_on && is_big_number_error(&lower) {
        CrashCause::BigNumbers
    } else if let Some(module) = quoted_after(&msg, "module '") {
        CrashCause::MissingModule { module }
    } else if (lower.starts_with("syntax error") || lower.contains("unexpected symbol") || lower.contains("expected near"))
        && in_vanilla_file
    {
        CrashCause::BrokenPatch {
            file: if crash_file.is_empty() { "?".into() } else { crash_file.clone() },
        }
    } else if let Some(file) = missing_file(&msg) {
        CrashCause::MissingFile { file }
    } else if !culprits.is_empty() {
        CrashCause::ModBug
    } else {
        CrashCause::Unknown
    };

    // A mod that needs something the setup lacks beats a generic Lua error.
    if matches!(cause, CrashCause::ModBug | CrashCause::Unknown | CrashCause::MissingModule { .. }) {
        let have_names: HashSet<&str> = mods
            .iter()
            .filter(|f| f.m.enabled)
            .flat_map(|f| f.names.iter().map(String::as_str))
            .collect();
        let suspects: Vec<&ModFacts<'_>> = culprits
            .iter()
            .filter_map(|c| mods.iter().find(|f| f.m.folder == c.folder))
            .take(3)
            .collect();
        let mut missing: Vec<String> = Vec::new();
        let mut needs_smods: Option<String> = None;
        let mut blamed: Vec<String> = Vec::new();
        for f in &suspects {
            let Some(man) = &f.manifest else { continue };
            for dep in &man.dependencies {
                let specs = manifest::dep_specs(dep);
                if specs.is_empty() {
                    continue;
                }
                if specs.iter().any(|(n, _)| {
                    let n = norm_name(n);
                    n == "steamodded" || n == "smods"
                }) {
                    if let (Some(have), Some((_, Some(c)))) = (info.smods_version.as_deref(), specs.first())
                        && manifest::version_matches(have, c) == Some(false)
                    {
                        needs_smods.get_or_insert_with(|| c.clone());
                        blamed.push(f.m.folder.clone());
                    }
                    continue;
                }
                if specs.iter().any(|(n, _)| {
                    let n = norm_name(n);
                    n == "lovely" || have_names.contains(n.as_str())
                }) {
                    continue;
                }
                let name = specs[0].0.clone();
                if !missing.contains(&name) {
                    missing.push(name);
                    blamed.push(f.m.folder.clone());
                }
            }
        }
        // Steamodded lists mods it couldn't load under "Missing Dependencies:".
        for name in listed_missing_deps(tail) {
            let n = norm_name(&name);
            if !n.is_empty() && !have_names.contains(n.as_str()) && !missing.iter().any(|m| norm_name(m) == n) {
                missing.push(name);
            }
        }
        if let Some(needed) = needs_smods {
            cause = CrashCause::OldSteamodded {
                needed,
                have: info.smods_version.clone(),
            };
        } else if !missing.is_empty() {
            cause = CrashCause::MissingDependency { names: missing };
        }
        for folder in blamed {
            add(&folder, Evidence::Requirement, &mut culprits);
        }
    }

    // Strongest evidence first: the error line, then requirements, the stack,
    // then failed patches.
    let rank = |c: &Culprit| {
        let mut r = 0;
        for e in &c.evidence {
            r += match e {
                Evidence::Error => 8,
                Evidence::Requirement => 4,
                Evidence::Patch => 3,
                Evidence::Stack => 2,
            };
        }
        r
    };
    culprits.sort_by_key(|c| std::cmp::Reverse(rank(c)));

    info.fixes = fixes_for(&cause, &culprits, &mods);
    info.cause = cause;
    info.culprits = culprits;
    info
}

fn fixes_for(cause: &CrashCause, culprits: &[Culprit], mods: &[ModFacts<'_>]) -> Vec<CrashFix> {
    let mut out = Vec::new();
    let top = culprits.first();
    let update_or_disable = |out: &mut Vec<CrashFix>, c: &Culprit| {
        if let Some(id) = &c.creation {
            out.push(CrashFix::ReinstallCreation {
                id: id.clone(),
                folder: c.folder.clone(),
            });
            out.push(CrashFix::EditCreation { id: id.clone() });
        } else {
            out.push(CrashFix::Update {
                folder: c.folder.clone(),
            });
        }
        out.push(CrashFix::Disable {
            folder: c.folder.clone(),
        });
    };
    match cause {
        CrashCause::DuplicateSteamodded => out.push(CrashFix::HealthCheck),
        CrashCause::OutOfMemory => {
            if let Some(c) = top {
                out.push(CrashFix::Disable {
                    folder: c.folder.clone(),
                });
            }
        }
        CrashCause::NeedsTalisman => {
            out.push(CrashFix::Install {
                name: "Talisman".into(),
            });
            if let Some(c) = top {
                out.push(CrashFix::Disable {
                    folder: c.folder.clone(),
                });
            }
        }
        CrashCause::BigNumbers => {
            if let Some(c) = top.filter(|c| norm_name(&c.folder) != "talisman") {
                update_or_disable(&mut out, c);
            }
            if let Some(t) = mods
                .iter()
                .find(|f| f.m.enabled && f.names.contains("talisman"))
            {
                out.push(CrashFix::Disable {
                    folder: t.m.folder.clone(),
                });
            }
        }
        CrashCause::OldSteamodded { .. } => {
            out.push(CrashFix::UpdateSteamodded);
            if let Some(c) = top {
                out.push(CrashFix::Disable {
                    folder: c.folder.clone(),
                });
            }
        }
        CrashCause::MissingDependency { names } => {
            for n in names.iter().take(3) {
                out.push(CrashFix::Install { name: n.clone() });
            }
            if let Some(c) = top {
                out.push(CrashFix::Disable {
                    folder: c.folder.clone(),
                });
            }
        }
        CrashCause::MissingModule { module } => {
            out.push(CrashFix::Install {
                name: module.split(['.', '/']).next().unwrap_or(module).to_string(),
            });
            if let Some(c) = top {
                out.push(CrashFix::Reinstall {
                    folder: c.folder.clone(),
                });
                out.push(CrashFix::Disable {
                    folder: c.folder.clone(),
                });
            }
        }
        CrashCause::MissingFile { .. } => {
            if let Some(c) = top {
                if let Some(id) = &c.creation {
                    out.push(CrashFix::ReinstallCreation {
                        id: id.clone(),
                        folder: c.folder.clone(),
                    });
                } else {
                    out.push(CrashFix::Reinstall {
                        folder: c.folder.clone(),
                    });
                }
                out.push(CrashFix::Disable {
                    folder: c.folder.clone(),
                });
            }
        }
        CrashCause::BrokenPatch { .. } | CrashCause::ModBug => {
            if let Some(c) = top {
                update_or_disable(&mut out, c);
            }
        }
        CrashCause::Unknown => out.push(CrashFix::HealthCheck),
    }
    out
}

// ---------------------------------------------------------------------------
// Log parsing helpers
// ---------------------------------------------------------------------------

fn floor_char_boundary(s: &str, mut i: usize) -> usize {
    if i >= s.len() {
        return s.len();
    }
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// Strip lovely's `LEVEL - [G] ` prefix from a log line.
pub(crate) fn strip_log_prefix(line: &str) -> &str {
    let mut l = line.trim();
    for level in ["ERROR - ", "WARN - ", "INFO - ", "DEBUG - ", "TRACE - "] {
        if let Some(rest) = l.strip_prefix(level) {
            l = rest;
            break;
        }
    }
    for tag in ["[G] ", "[♥] "] {
        if let Some(rest) = l.strip_prefix(tag) {
            l = rest;
        }
    }
    l.trim()
}

/// The error message, its location prefix, and the raw error line.
fn error_message(tail: &str) -> (String, Option<String>, String) {
    let mut lines = tail.lines().map(|l| l.trim_end_matches('\r'));
    let first = lines.next().unwrap_or_default();
    let first_clean = strip_log_prefix(first);
    let raw = if first_clean.starts_with("Oops! The game crashed") {
        let rest = first_clean
            .trim_start_matches("Oops! The game crashed")
            .trim_start_matches(':')
            .trim();
        if rest.is_empty() {
            lines
                .find(|l| !l.trim().is_empty())
                .map(|l| strip_log_prefix(l).to_string())
                .unwrap_or_default()
        } else {
            rest.to_string()
        }
    } else {
        first_clean.to_string()
    };
    let raw = raw.trim().to_string();
    let (location, message) = split_location(&raw);
    (truncate(message.trim(), 300), location, raw)
}

/// `[SMODS Cryptid "items/joker.lua"]:12: boom` -> (`[SMODS Cryptid "items/joker.lua"]:12`, `boom`).
/// Also handles `card.lua:120: boom`, `[string "card.lua"]:120: boom` and
/// `Syntax error: game.lua:4: boom`.
fn split_location(raw: &str) -> (Option<String>, &str) {
    let body = raw.strip_prefix("Syntax error: ").unwrap_or(raw);
    // find ":<digits>: "
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b':' {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < bytes.len() && bytes[j] == b':' {
                let loc = body[..j].trim();
                // a location never has spaces outside the bracketed chunk name
                let outside = loc.rsplit(']').next().unwrap_or(loc);
                if !loc.is_empty() && !outside.contains(' ') && loc.len() < 200 {
                    let msg = body[j + 1..].trim_start();
                    if raw.starts_with("Syntax error: ") {
                        return (Some(loc.to_string()), raw);
                    }
                    return (Some(loc.to_string()), msg);
                }
            }
        }
        i += 1;
    }
    (None, raw)
}

/// `[SMODS Cryptid "items/joker.lua"]:12` -> `joker.lua`; `functions/common_events.lua:3` -> `common_events.lua`.
fn base_file(loc: &str) -> String {
    let mut s = loc;
    if let (Some(a), Some(b)) = (s.find('"'), s.rfind('"'))
        && b > a
    {
        s = &s[a + 1..b];
    }
    let s = s.split(':').next().unwrap_or(s);
    s.rsplit(['/', '\\']).next().unwrap_or(s).trim().to_ascii_lowercase()
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

fn context_value(tail: &str, key: &str) -> Option<String> {
    let at = tail.find(key)?;
    let rest = &tail[at + key.len()..];
    let v = rest.lines().next()?.trim();
    (!v.is_empty() && v != "???").then(|| v.to_string())
}

/// Lovely logs `INFO - [♥] Lovely 0.7.1` on start.
fn lovely_banner(text: &str) -> Option<String> {
    let head = &text[..floor_char_boundary(text, 4096)];
    for line in head.lines() {
        let l = strip_log_prefix(line);
        if let Some(v) = l.strip_prefix("Lovely ") {
            let v = v.trim();
            if v.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn quoted_after(msg: &str, prefix: &str) -> Option<String> {
    let at = msg.find(prefix)?;
    let rest = &msg[at + prefix.len()..];
    let end = rest.find('\'')?;
    let v = rest[..end].trim();
    (!v.is_empty()).then(|| v.to_string())
}

fn calls_talisman(msg: &str) -> bool {
    if !msg.contains("nil value") {
        return false;
    }
    for kind in ["global", "field", "upvalue", "local", "method"] {
        for name in TALISMAN_GLOBALS {
            if msg.contains(&format!("{kind} '{name}'")) {
                return true;
            }
        }
    }
    false
}

/// Talisman turns scores into tables; mods that don't expect that crash with
/// these.
fn is_big_number_error(lower: &str) -> bool {
    lower.contains("attempt to compare number with table")
        || lower.contains("attempt to compare table with number")
        || lower.contains("attempt to perform arithmetic on a table value")
        || lower.contains("bad argument #1 to 'floor' (number expected, got table)")
        || lower.contains("number expected, got table")
}

fn missing_file(msg: &str) -> Option<String> {
    let lower = msg.to_ascii_lowercase();
    let hit = [
        "could not open file",
        "no such file",
        "does not exist",
        "could not decode",
        "failed to load image",
        "could not find file",
    ]
    .iter()
    .any(|k| lower.contains(k));
    if !hit {
        return None;
    }
    // first thing that looks like a file name
    for word in msg.split([' ', '\'', '"', '(', ')']) {
        let w = word.trim_matches([',', '.', ':']);
        if let Some(dot) = w.rfind('.')
            && dot > 0
            && dot + 1 < w.len()
            && w[dot + 1..].chars().all(|c| c.is_ascii_alphanumeric())
            && (w.contains('/') || w.contains('\\') || w.len() <= 80)
        {
            return Some(w.to_string());
        }
    }
    Some(String::new())
}

/// Lovely's "resulted in no matches" warnings, with the mod they came from.
fn failed_patches(before: &str, installed: &[InstalledMod]) -> Vec<FailedPatch> {
    let mut out: Vec<FailedPatch> = Vec::new();
    for line in before.lines() {
        if !line.contains("on target '") || !line.contains("resulted in") || line.contains("wanted") {
            continue;
        }
        let Some(target) = quoted_after(line, "on target '") else {
            continue;
        };
        let from = line.split(" from ").last().unwrap_or_default();
        let folders = resolve_suspects(&extract_suspect_tokens(from), installed);
        let folder = folders.into_iter().next();
        let p = FailedPatch { folder, target };
        if !out.contains(&p) {
            out.push(p);
        }
        if out.len() >= 20 {
            break;
        }
    }
    out
}

/// Names under Steamodded's `Missing Dependencies:` lines in the crash context.
fn listed_missing_deps(tail: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in tail.lines() {
        let l = line.trim();
        if l.starts_with("Missing Dependencies:") {
            inside = true;
            continue;
        }
        if inside {
            // "1. Talisman (>=2.0)"
            if let Some((num, rest)) = l.split_once(". ")
                && num.chars().all(|c| c.is_ascii_digit())
                && !num.is_empty()
            {
                for alt in manifest::dep_alternatives(rest).into_iter().take(1) {
                    if !out.contains(&alt) {
                        out.push(alt);
                    }
                }
                continue;
            }
            inside = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install;

    fn mods_with(list: &[(&str, &str)]) -> (tempfile::TempDir, Vec<InstalledMod>) {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        for (folder, manifest) in list {
            std::fs::create_dir_all(mods.join(folder)).unwrap();
            if !manifest.is_empty() {
                std::fs::write(mods.join(folder).join("manifest.json"), manifest).unwrap();
            }
        }
        let installed = install::list_installed(&mods).unwrap();
        (tmp, installed)
    }

    const SMODS: (&str, &str) = (
        "smods",
        r#"{"id":"Steamodded","name":"Steamodded","main_file":"x.lua","version":"1.0.0~BETA-0530b"}"#,
    );

    #[test]
    fn real_smods_crash_names_mod_and_versions() {
        let (_t, installed) = mods_with(&[
            SMODS,
            ("CryptidFolder", r#"{"id":"Cryptid","name":"Cryptid","main_file":"c.lua","version":"0.5.3"}"#),
            ("Other", r#"{"id":"Other","main_file":"o.lua"}"#),
        ]);
        let log = "INFO - [♥] Lovely 0.7.1\nINFO - [G] loading\n\
ERROR - [G] Oops! The game crashed\n\
[SMODS Cryptid \"items/joker.lua\"]:12: attempt to index field 'ability' (a nil value)\r\n\
Stack Traceback\n===============\n\
(3) Lua method 'calculate' at file 'items/joker.lua:12' (from mod with id Cryptid)\n\
(4) Lua function '?' at Steamodded file 'src/utils.lua:5'\n\
INFO - [G] Additional Context:\nBalatro Version: 1.0.1o-FULL\nModded Version: 1.0.0~BETA-0530b-STEAMODDED\nLÖVE Version: 11.5.0\nLovely Version: 0.7.1\n";
        let info = explain(log, &installed);
        assert_eq!(info.message, "attempt to index field 'ability' (a nil value)");
        assert_eq!(info.location.as_deref(), Some("[SMODS Cryptid \"items/joker.lua\"]:12"));
        assert_eq!(info.cause, CrashCause::ModBug);
        assert_eq!(info.culprits.len(), 1);
        assert_eq!(info.culprits[0].folder, "CryptidFolder");
        assert_eq!(info.culprits[0].title, "Cryptid");
        assert_eq!(info.culprits[0].version.as_deref(), Some("0.5.3"));
        assert_eq!(info.culprits[0].evidence, vec![Evidence::Error, Evidence::Stack]);
        assert_eq!(info.game_version.as_deref(), Some("1.0.1o-FULL"));
        assert_eq!(info.smods_version.as_deref(), Some("1.0.0~BETA-0530b"));
        assert_eq!(info.lovely_version.as_deref(), Some("0.7.1"));
        assert_eq!(
            info.fixes,
            vec![
                CrashFix::Update { folder: "CryptidFolder".into() },
                CrashFix::Disable { folder: "CryptidFolder".into() },
            ]
        );
    }

    #[test]
    fn error_text_in_stack_locals_does_not_move_the_start() {
        let (_t, installed) = mods_with(&[
            SMODS,
            ("MyMod", r#"{"id":"bmm_test_13","name":"My Test","main_file":"main.lua"}"#),
            ("CryptidFolder", r#"{"id":"Cryptid","name":"Cryptid","main_file":"c.lua"}"#),
        ]);
        let log = "INFO - [G] loading\n\
ERROR - [G] Oops! The game crashed\n\
[SMODS bmm_test_13 \"main.lua\"]:52: bmm test crash\n\
Stack Traceback\n===============\n\
(3) Lua method 'calculate' at file 'main.lua:52' (from mod with id bmm_test_13)\n\
(4) Lua function 'handler' at file 'items/hooks.lua:9' (from mod with id Cryptid)\n\
Local variables:\n\
 msg = string: \"bmm test crash\"\n\
 (*temporary) = string: \"Oops! The game crashed\\\n\
(5) Lua function '?' at Steamodded file 'src/utils.lua:5'\n";
        let info = explain(log, &installed);
        assert_eq!(info.message, "bmm test crash");
        assert_eq!(info.location.as_deref(), Some("[SMODS bmm_test_13 \"main.lua\"]:52"));
        assert_eq!(info.culprits[0].folder, "MyMod");
    }

    #[test]
    fn stack_only_mod_is_found() {
        let (_t, installed) = mods_with(&[("Jokers+", r#"{"id":"jokersplus","main_file":"j.lua"}"#)]);
        let log = "ERROR - [G] Oops! The game crashed\nfunctions/state_events.lua:88: attempt to call a nil value\nStack Traceback\n(2) Lua function 'f' at file 'main.lua:3' (from mod with id jokersplus)\n";
        let info = explain(log, &installed);
        assert_eq!(info.culprits[0].folder, "Jokers+");
        assert_eq!(info.culprits[0].evidence, vec![Evidence::Stack]);
    }

    #[test]
    fn talisman_calls_without_talisman() {
        let (_t, installed) = mods_with(&[("Big", r#"{"id":"Big","main_file":"b.lua"}"#)]);
        let log = "ERROR - [G] Oops! The game crashed\n[SMODS Big \"b.lua\"]:4: attempt to call global 'to_big' (a nil value)\n";
        let info = explain(log, &installed);
        assert_eq!(info.cause, CrashCause::NeedsTalisman);
        assert_eq!(info.fixes[0], CrashFix::Install { name: "Talisman".into() });
    }

    #[test]
    fn big_numbers_with_talisman_on() {
        let (_t, installed) = mods_with(&[
            ("Talisman", r#"{"id":"Talisman","main_file":"t.lua"}"#),
            ("Old", r#"{"id":"OldMod","main_file":"o.lua"}"#),
        ]);
        let log = "ERROR - [G] Oops! The game crashed\n[SMODS OldMod \"o.lua\"]:9: attempt to compare number with table\n";
        let info = explain(log, &installed);
        assert_eq!(info.cause, CrashCause::BigNumbers);
        assert!(info.fixes.contains(&CrashFix::Disable { folder: "Old".into() }));
        assert!(info.fixes.contains(&CrashFix::Disable { folder: "Talisman".into() }));
    }

    #[test]
    fn old_steamodded_beats_generic_error() {
        let (_t, installed) = mods_with(&[
            SMODS,
            ("New", r#"{"id":"NewMod","main_file":"n.lua","dependencies":["Steamodded (>=1.0.0~BETA-0711a)"]}"#),
        ]);
        let log = "ERROR - [G] Oops! The game crashed\n[SMODS NewMod \"n.lua\"]:2: attempt to call field 'pseudorandom_probability' (a nil value)\n";
        let info = explain(log, &installed);
        assert_eq!(
            info.cause,
            CrashCause::OldSteamodded {
                needed: ">=1.0.0~BETA-0711a".into(),
                have: Some("1.0.0~BETA-0530b".into())
            }
        );
        assert_eq!(info.fixes[0], CrashFix::UpdateSteamodded);
        assert!(info.culprits[0].evidence.contains(&Evidence::Requirement));
    }

    #[test]
    fn missing_dependency_from_manifest() {
        let (_t, installed) = mods_with(&[
            ("Addon", r#"{"id":"Addon","main_file":"a.lua","dependencies":["Cryptid (>=0.5)"]}"#),
        ]);
        let log = "ERROR - [G] Oops! The game crashed\n[SMODS Addon \"a.lua\"]:2: attempt to index global 'Cryptid' (a nil value)\n";
        let info = explain(log, &installed);
        assert_eq!(info.cause, CrashCause::MissingDependency { names: vec!["Cryptid".into()] });
        assert_eq!(info.fixes[0], CrashFix::Install { name: "Cryptid".into() });
    }

    #[test]
    fn broken_patch_points_at_failed_patch() {
        let (_t, installed) = mods_with(&[
            ("Patchy", r#"{"id":"Patchy","main_file":"p.lua"}"#),
            ("Fine", r#"{"id":"Fine","main_file":"f.lua"}"#),
        ]);
        let log = "WARN - [♥] Pattern 'local x = 1' on target 'card.lua' for pattern patch from C:\\Games\\Balatro\\Mods\\Patchy\\lovely\\a.toml resulted in no matches\n\
WARN - [♥] Pattern 'y' on target 'game.lua' for pattern patch from /home/a/Mods/Fine/lovely.toml resulted in no matches\n\
ERROR - [G] Oops! The game crashed\nSyntax error: card.lua:120: 'end' expected (to close 'if' at line 100) near 'function'\n";
        let info = explain(log, &installed);
        assert_eq!(info.cause, CrashCause::BrokenPatch { file: "card.lua".into() });
        assert_eq!(info.failed_patches.len(), 2);
        assert_eq!(info.failed_patches[0].folder.as_deref(), Some("Patchy"));
        assert_eq!(info.culprits.len(), 1);
        assert_eq!(info.culprits[0].folder, "Patchy");
        assert_eq!(info.culprits[0].evidence, vec![Evidence::Patch]);
    }

    #[test]
    fn duplicate_smods_and_memory_and_unknown() {
        let (_t, installed) = mods_with(&[]);
        let dup = explain(
            "ERROR - [G] Oops! The game crashed\nSyntax error: game.lua:4: duplicate label 'continue' near 'x'\n",
            &installed,
        );
        assert_eq!(dup.cause, CrashCause::DuplicateSteamodded);
        assert_eq!(dup.fixes, vec![CrashFix::HealthCheck]);
        let oom = explain("ERROR - [G] Oops! The game crashed\nnot enough memory\n", &installed);
        assert_eq!(oom.cause, CrashCause::OutOfMemory);
        let unk = explain("ERROR - [G] Oops! The game crashed\nengine.lua:1: boom\n", &installed);
        assert_eq!(unk.cause, CrashCause::Unknown);
        assert_eq!(explain("all fine", &installed), CrashInfo::default());
    }

    #[test]
    fn missing_file_suggests_reinstall() {
        let (_t, installed) = mods_with(&[("Arty", r#"{"id":"Arty","main_file":"a.lua"}"#)]);
        let log = "ERROR - [G] Oops! The game crashed\n[SMODS Arty \"a.lua\"]:7: Could not open file assets/1x/jokers.png. Does not exist.\n";
        let info = explain(log, &installed);
        assert_eq!(info.cause, CrashCause::MissingFile { file: "assets/1x/jokers.png".into() });
        assert_eq!(info.fixes[0], CrashFix::Reinstall { folder: "Arty".into() });
    }

    #[test]
    fn creations_get_create_tab_fixes() {
        let (t, installed) = mods_with(&[("My Jokers", r#"{"id":"my_jokers","name":"My Jokers","main_file":"main.lua"}"#)]);
        std::fs::write(
            t.path().join("Mods/My Jokers/.bmm-creator.json"),
            r#"{"id":"my_jokers","hash":"x"}"#,
        )
        .unwrap();
        let log = "ERROR - [G] Oops! The game crashed\n[SMODS my_jokers \"main.lua\"]:40: attempt to perform arithmetic on a nil value\n";
        let info = explain(log, &installed);
        assert_eq!(info.culprits[0].creation.as_deref(), Some("my_jokers"));
        assert_eq!(
            info.fixes,
            vec![
                CrashFix::ReinstallCreation { id: "my_jokers".into(), folder: "My Jokers".into() },
                CrashFix::EditCreation { id: "my_jokers".into() },
                CrashFix::Disable { folder: "My Jokers".into() },
            ]
        );
    }

    #[test]
    fn missing_module() {
        let (_t, installed) = mods_with(&[("Req", r#"{"id":"Req","main_file":"r.lua"}"#)]);
        let log = "ERROR - [G] Oops! The game crashed\n[SMODS Req \"r.lua\"]:1: module 'nativefs' not found:\n\tno field package.preload['nativefs']\n";
        let info = explain(log, &installed);
        assert_eq!(info.cause, CrashCause::MissingModule { module: "nativefs".into() });
        assert_eq!(info.fixes[0], CrashFix::Install { name: "nativefs".into() });
        assert_eq!(info.fixes[1], CrashFix::Reinstall { folder: "Req".into() });
    }
}
