//! Health check & diagnostics for an installed Balatro mod setup, with
//! actionable one-click fixes.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::game::{GamePaths, Platform};
use crate::index::{SPECTRALLIB_ID, STEAMODDED_ID, TALISMAN_ID};
use crate::install::InstalledMod;
use crate::lovely::{self, LovelyStatus};
use crate::manifest::{self, Manifest};
use crate::model::{ModEntry, ModIndex, now_unix};
use crate::{Error, Result};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    LovelyMissing,
    LovelyCorrupt,
    LovelyDuplicate,
    LovelyOutdated,
    SteamoddedMissing,
    SteamoddedDisabled,
    DisabledDependency,
    MissingDependency,
    Conflict,
    DuplicateModId,
    BrokenManifest,
    NestedModFolder,
    EmptyModFolder,
    OutdatedMod,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FixAction {
    InstallLovely,
    CleanLovelyDll,
    InstallMod { id: String, title: String },
    EnableMod { folder: String, title: String },
    DisableMod { folder: String, title: String },
    OpenFolder { folder: String },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticIssue {
    pub id: String,
    pub severity: Severity,
    pub kind: IssueKind,
    pub title: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<FixAction>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct DiagnosticSummary {
    pub errors: usize,
    pub warnings: usize,
    pub info: usize,
    pub mods_checked: usize,
    pub enabled_count: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticReport {
    pub checked_at: i64,
    pub summary: DiagnosticSummary,
    pub issues: Vec<DiagnosticIssue>,
}

/// Remove the extra/legacy Lovely DLL when both `winmm.dll` and `version.dll`
/// exist in `game_dir` (Windows or Linux Proton). Newer Lovely ships as
/// `winmm.dll` while older releases used `version.dll`.
pub fn clean_duplicate_lovely(paths: &GamePaths) -> Result<LovelyStatus> {
    let dir = paths
        .game_dir
        .as_deref()
        .ok_or_else(|| Error::msg("can't find the game folder. set it in settings first."))?;
    if paths.platform != Platform::Macos {
        let winmm = dir.join("winmm.dll");
        let version = dir.join("version.dll");
        if winmm.is_file() && version.is_file() {
            let winmm_empty = std::fs::metadata(&winmm)
                .map(|m| m.len() == 0)
                .unwrap_or(false);
            let version_empty = std::fs::metadata(&version)
                .map(|m| m.len() == 0)
                .unwrap_or(false);
            // Keep winmm.dll (newer Lovely) unless it is 0 bytes while version.dll is non-empty.
            let to_remove = if winmm_empty && !version_empty {
                &winmm
            } else {
                &version
            };
            std::fs::remove_file(to_remove).map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    Error::msg(
                        "can't remove duplicate lovely dll while Balatro is open. close the game and try again.",
                    )
                } else {
                    e.into()
                }
            })?;
        }
    }
    Ok(lovely::status(paths.platform, dir))
}

/// Run all health checks against the current game directory, mod index, and
/// installed mods.
pub fn diagnose(
    paths: &GamePaths,
    index: &ModIndex,
    installed: &[InstalledMod],
    lovely_latest: Option<&str>,
) -> DiagnosticReport {
    let lovely_version = paths
        .game_dir
        .as_deref()
        .filter(|d| d.exists())
        .and_then(|d| lovely::status(paths.platform, d).version);
    diagnose_inner(
        paths,
        index,
        installed,
        lovely_version.as_deref(),
        lovely_latest,
    )
}

fn diagnose_inner(
    paths: &GamePaths,
    index: &ModIndex,
    installed: &[InstalledMod],
    lovely_installed_version: Option<&str>,
    lovely_latest: Option<&str>,
) -> DiagnosticReport {
    let mut issues: Vec<DiagnosticIssue> = Vec::new();

    // Filter out non-mod directories defensively (list_installed already does this).
    let mods: Vec<ModInfo<'_>> = installed
        .iter()
        .filter(|m| !is_non_mod_folder(&m.folder))
        .map(|m| {
            let man = manifest::find_manifest(&m.path);
            let entry = m.id().and_then(|id| index.get(id));
            let title = display_title(m, man.as_ref());
            let names = mod_names(m, man.as_ref(), entry);
            let is_smods = is_steamodded(m, man.as_ref());
            ModInfo {
                installed: m,
                manifest: man,
                entry,
                title,
                names,
                is_smods,
            }
        })
        .collect();

    check_lovely(
        paths,
        lovely_installed_version,
        lovely_latest,
        &mut issues,
    );
    check_steamodded(&mods, index, &mut issues);
    check_dependencies(&mods, index, &mut issues);
    check_conflicts(&mods, &mut issues);
    check_clashes(&mods, &mut issues);
    check_duplicate_ids(&mods, &mut issues);
    check_folders_and_manifests(&mods, &mut issues);
    check_outdated(&mods, &mut issues);

    issues.sort_by_key(|i| i.severity);

    let summary = DiagnosticSummary {
        errors: issues.iter().filter(|i| i.severity == Severity::Error).count(),
        warnings: issues
            .iter()
            .filter(|i| i.severity == Severity::Warning)
            .count(),
        info: issues.iter().filter(|i| i.severity == Severity::Info).count(),
        mods_checked: mods.len(),
        enabled_count: mods.iter().filter(|m| m.installed.enabled).count(),
    };

    DiagnosticReport {
        checked_at: now_unix(),
        summary,
        issues,
    }
}

struct ModInfo<'a> {
    installed: &'a InstalledMod,
    manifest: Option<Manifest>,
    entry: Option<&'a ModEntry>,
    title: String,
    names: HashSet<String>,
    is_smods: bool,
}

fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn is_non_mod_folder(folder: &str) -> bool {
    let lower = folder.to_ascii_lowercase();
    lower.starts_with('.') || matches!(lower.as_str(), "lovely" | ".mm-tmp")
}

fn is_ignored_dep(id: &str) -> bool {
    matches!(
        id.to_ascii_lowercase().as_str(),
        "lovely" | "balatro" | "love" | "love2d"
    )
}

fn is_smods_name(id: &str) -> bool {
    matches!(norm(id).as_str(), "steamodded" | "smods")
}

fn is_steamodded(m: &InstalledMod, man: Option<&Manifest>) -> bool {
    if m.id() == Some(STEAMODDED_ID) {
        return true;
    }
    let f = m.folder.to_ascii_lowercase();
    if f.starts_with("smods") || f.starts_with("steamodded") {
        return true;
    }
    man.is_some_and(|x| x.ids().iter().any(|i| is_smods_name(i)))
}

fn display_title(m: &InstalledMod, man: Option<&Manifest>) -> String {
    if let Some(mk) = &m.marker
        && !mk.title.trim().is_empty()
    {
        return mk.title.clone();
    }
    if let Some(x) = man
        && !x.name.trim().is_empty()
    {
        return x.name.clone();
    }
    m.folder.clone()
}

fn mod_names(m: &InstalledMod, man: Option<&Manifest>, entry: Option<&ModEntry>) -> HashSet<String> {
    let mut out = HashSet::new();
    out.insert(norm(&m.folder));
    if let Some(mk) = &m.marker {
        out.insert(norm(&mk.title));
    }
    if let Some(x) = man {
        for id in x.ids() {
            out.insert(norm(&id));
        }
        if !x.name.trim().is_empty() {
            out.insert(norm(&x.name));
        }
    }
    if let Some(e) = entry {
        out.insert(norm(&e.title));
        if let Some(f) = &e.folder_name {
            out.insert(norm(f));
        }
        for id in &e.mod_ids {
            out.insert(norm(id));
        }
    }
    if is_steamodded(m, man) {
        out.insert("steamodded".into());
        out.insert("smods".into());
    }
    out
}

/// Returns true if `latest` represents a newer version than `installed`.
fn is_newer_version(installed: &str, latest: &str) -> bool {
    let clean = |s: &str| {
        s.trim()
            .trim_start_matches(['v', 'V'])
            .trim()
            .to_string()
    };
    let a = clean(installed);
    let b = clean(latest);
    if a.is_empty() || b.is_empty() || a.eq_ignore_ascii_case(&b) {
        return false;
    }
    fn parse_nums(s: &str) -> Option<(Vec<u64>, Option<&str>)> {
        let (core, pre) = match s.find(['-', '~']) {
            Some(idx) => (&s[..idx], Some(&s[idx + 1..])),
            None => (s, None),
        };
        let parts: Option<Vec<u64>> = core.split('.').map(|p| p.parse::<u64>().ok()).collect();
        parts.filter(|v| !v.is_empty()).map(|v| (v, pre))
    }
    if let (Some((an, ap)), Some((bn, bp))) = (parse_nums(&a), parse_nums(&b)) {
        let len = an.len().max(bn.len());
        for i in 0..len {
            let av = *an.get(i).unwrap_or(&0);
            let bv = *bn.get(i).unwrap_or(&0);
            if bv != av {
                return bv > av;
            }
        }
        return match (ap, bp) {
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (Some(x), Some(y)) => y > x,
            (None, None) => false,
        };
    }
    a != b
}

// ---------------------------------------------------------------------------
// (a) Lovely checks
// ---------------------------------------------------------------------------

fn check_lovely(
    paths: &GamePaths,
    installed_version: Option<&str>,
    latest_version: Option<&str>,
    issues: &mut Vec<DiagnosticIssue>,
) {
    let Some(game_dir) = paths.game_dir.as_deref() else {
        return;
    };
    if !game_dir.exists() {
        return;
    }

    let mut corrupt = false;
    let installed;

    if paths.platform == Platform::Macos {
        let dylib = game_dir.join("liblovely.dylib");
        let runner = game_dir.join("run_lovely_macos.sh");
        if !dylib.is_file() {
            issues.push(DiagnosticIssue {
                id: "lovely:missing".into(),
                severity: Severity::Error,
                kind: IssueKind::LovelyMissing,
                title: "lovely injector is not installed".into(),
                detail: "mods won't load without lovely. install it into your Balatro folder to enable modding.".into(),
                mod_folder: None,
                mod_title: None,
                fix: Some(FixAction::InstallLovely),
            });
            return;
        }
        installed = true;
        let empty = std::fs::metadata(&dylib)
            .map(|m| m.len() == 0)
            .unwrap_or(true);
        if empty || !runner.is_file() {
            corrupt = true;
            issues.push(DiagnosticIssue {
                id: "lovely:corrupt".into(),
                severity: Severity::Error,
                kind: IssueKind::LovelyCorrupt,
                title: "lovely installation looks incomplete or corrupt".into(),
                detail: if empty {
                    "liblovely.dylib is 0 bytes. reinstall lovely to repair it.".into()
                } else {
                    "run_lovely_macos.sh is missing from your game folder. reinstall lovely to restore it.".into()
                },
                mod_folder: None,
                mod_title: None,
                fix: Some(FixAction::InstallLovely),
            });
        }
    } else {
        let winmm = game_dir.join("winmm.dll");
        let version = game_dir.join("version.dll");
        let has_winmm = winmm.is_file();
        let has_version = version.is_file();

        if !has_winmm && !has_version {
            issues.push(DiagnosticIssue {
                id: "lovely:missing".into(),
                severity: Severity::Error,
                kind: IssueKind::LovelyMissing,
                title: "lovely injector is not installed".into(),
                detail: "mods won't load without lovely. install it into your Balatro folder to enable modding.".into(),
                mod_folder: None,
                mod_title: None,
                fix: Some(FixAction::InstallLovely),
            });
            return;
        }

        installed = true;

        if has_winmm && has_version {
            issues.push(DiagnosticIssue {
                id: "lovely:duplicate".into(),
                severity: Severity::Error,
                kind: IssueKind::LovelyDuplicate,
                title: "duplicate lovely dlls found".into(),
                detail: "both winmm.dll and version.dll are in your game folder, which loads lovely twice and can crash Balatro. remove the legacy version.dll.".into(),
                mod_folder: None,
                mod_title: None,
                fix: Some(FixAction::CleanLovelyDll),
            });
        }

        let check_dll = |p: &Path, name: &str| -> Option<String> {
            match std::fs::metadata(p) {
                Ok(meta) if meta.len() == 0 => Some(format!(
                    "{name} in your game folder is empty (0 bytes). reinstall lovely to fix it."
                )),
                Err(_) => Some(format!(
                    "couldn't read {name} in your game folder. reinstall lovely to fix it."
                )),
                Ok(_) => None,
            }
        };

        let bad_msg = if has_winmm {
            check_dll(&winmm, "winmm.dll")
        } else {
            check_dll(&version, "version.dll")
        };

        if let Some(detail) = bad_msg {
            corrupt = true;
            issues.push(DiagnosticIssue {
                id: "lovely:corrupt".into(),
                severity: Severity::Error,
                kind: IssueKind::LovelyCorrupt,
                title: "lovely dll is empty or unreadable".into(),
                detail,
                mod_folder: None,
                mod_title: None,
                fix: Some(FixAction::InstallLovely),
            });
        }
    }

    if installed
        && !corrupt
        && let (Some(cur), Some(latest)) = (installed_version, latest_version)
        && is_newer_version(cur, latest)
    {
        issues.push(DiagnosticIssue {
            id: "lovely:outdated".into(),
            severity: Severity::Warning,
            kind: IssueKind::LovelyOutdated,
            title: format!("lovely is outdated ({cur} → {latest})"),
            detail: format!(
                "lovely {latest} is available (you have {cur}). updating lovely helps newer mods load properly."
            ),
            mod_folder: None,
            mod_title: None,
            fix: Some(FixAction::InstallLovely),
        });
    }
}

// ---------------------------------------------------------------------------
// (b) Steamodded missing or disabled
// ---------------------------------------------------------------------------

fn mod_requires_steamodded(m: &ModInfo<'_>) -> bool {
    if m.is_smods {
        return false;
    }
    if m.manifest.is_some() {
        return true;
    }
    if let Some(e) = m.entry {
        if e.requires.iter().any(|r| r == STEAMODDED_ID) {
            return true;
        }
        if e.deps
            .iter()
            .flat_map(|d| manifest::dep_alternatives(d))
            .any(|a| is_smods_name(&a))
        {
            return true;
        }
    }
    false
}

fn check_steamodded(mods: &[ModInfo<'_>], index: &ModIndex, issues: &mut Vec<DiagnosticIssue>) {
    let needy: Vec<&ModInfo<'_>> = mods
        .iter()
        .filter(|m| m.installed.enabled && mod_requires_steamodded(m))
        .collect();
    if needy.is_empty() {
        return;
    }

    if mods.iter().any(|m| m.is_smods && m.installed.enabled) {
        return;
    }

    let sample: Vec<&str> = needy.iter().take(3).map(|m| m.title.as_str()).collect();
    let sample_text = if needy.len() > 3 {
        format!("{}, and {} more", sample.join(", "), needy.len() - 3)
    } else {
        sample.join(", ")
    };

    if let Some(disabled_smods) = mods.iter().find(|m| m.is_smods && !m.installed.enabled) {
        issues.push(DiagnosticIssue {
            id: "steamodded:disabled".into(),
            severity: Severity::Error,
            kind: IssueKind::SteamoddedDisabled,
            title: "steamodded is disabled".into(),
            detail: format!(
                "{} enabled {} need steamodded ({}), but {} is currently turned off.",
                needy.len(),
                if needy.len() == 1 { "mod" } else { "mods" },
                sample_text,
                disabled_smods.installed.folder
            ),
            mod_folder: Some(disabled_smods.installed.folder.clone()),
            mod_title: Some(disabled_smods.title.clone()),
            fix: Some(FixAction::EnableMod {
                folder: disabled_smods.installed.folder.clone(),
                title: disabled_smods.title.clone(),
            }),
        });
    } else {
        let smods_entry = index
            .get(STEAMODDED_ID)
            .or_else(|| manifest::find_by_mod_id(index, "Steamodded"));
        let (fix_id, fix_title) = match smods_entry {
            Some(e) => (e.id.clone(), e.title.clone()),
            None => (STEAMODDED_ID.to_string(), "Steamodded".to_string()),
        };
        issues.push(DiagnosticIssue {
            id: "steamodded:missing".into(),
            severity: Severity::Error,
            kind: IssueKind::SteamoddedMissing,
            title: "steamodded is not installed".into(),
            detail: format!(
                "{} enabled {} need steamodded ({}), which isn't installed yet.",
                needy.len(),
                if needy.len() == 1 { "mod" } else { "mods" },
                sample_text
            ),
            mod_folder: None,
            mod_title: None,
            fix: Some(FixAction::InstallMod {
                id: fix_id,
                title: fix_title,
            }),
        });
    }
}

// ---------------------------------------------------------------------------
// (c) & (d) Disabled & missing dependencies of enabled mods
// ---------------------------------------------------------------------------

fn check_dependencies(mods: &[ModInfo<'_>], index: &ModIndex, issues: &mut Vec<DiagnosticIssue>) {
    let mut enabled_names: HashSet<String> = HashSet::new();
    let mut enabled_ids: HashSet<&str> = HashSet::new();
    let mut disabled_by_name: HashMap<String, &ModInfo<'_>> = HashMap::new();
    let mut disabled_by_id: HashMap<&str, &ModInfo<'_>> = HashMap::new();

    for m in mods {
        if m.installed.enabled {
            enabled_names.extend(m.names.iter().cloned());
            if let Some(id) = m.installed.id() {
                enabled_ids.insert(id);
            }
        } else {
            for n in &m.names {
                disabled_by_name.entry(n.clone()).or_insert(m);
            }
            if let Some(id) = m.installed.id() {
                disabled_by_id.entry(id).or_insert(m);
            }
        }
    }

    for m in mods.iter().filter(|m| m.installed.enabled) {
        let mut seen_disabled: HashSet<String> = HashSet::new();
        let mut seen_missing: HashSet<String> = HashSet::new();
        let mut seen_dep_keys: HashSet<String> = HashSet::new();

        // Collect raw dependency strings from manifest first, then index entry deps.
        let mut raw_deps: Vec<&str> = Vec::new();
        if let Some(man) = &m.manifest {
            raw_deps.extend(man.dependencies.iter().map(String::as_str));
        }
        if let Some(entry) = m.entry {
            raw_deps.extend(entry.deps.iter().map(String::as_str));
        }

        for dep in raw_deps {
            let alts: Vec<String> = manifest::dep_alternatives(dep)
                .into_iter()
                .filter(|a| !is_ignored_dep(a))
                .collect();
            if alts.is_empty() || alts.iter().all(|a| is_smods_name(a)) {
                continue;
            }
            let dep_key = alts.iter().map(|a| norm(a)).collect::<Vec<_>>().join("|");
            if !seen_dep_keys.insert(dep_key.clone()) {
                continue;
            }

            // OR-dep: satisfied if ANY alternative is enabled.
            if alts.iter().any(|a| enabled_names.contains(&norm(a))) {
                continue;
            }

            // Check if any alternative is installed but disabled.
            if let Some(dep_mod) = alts
                .iter()
                .find_map(|a| disabled_by_name.get(&norm(a)).copied())
            {
                if seen_disabled.insert(dep_mod.installed.folder.clone()) {
                    issues.push(DiagnosticIssue {
                        id: format!(
                            "dep:disabled:{}:{}",
                            m.installed.folder, dep_mod.installed.folder
                        ),
                        severity: Severity::Error,
                        kind: IssueKind::DisabledDependency,
                        title: format!("{} needs {}, which is disabled", m.title, dep_mod.title),
                        detail: format!(
                            "{} depends on {}, but {} is turned off (.lovelyignore). enable it so {} can load.",
                            m.title,
                            alts.join(" or "),
                            dep_mod.installed.folder,
                            m.title
                        ),
                        mod_folder: Some(m.installed.folder.clone()),
                        mod_title: Some(m.title.clone()),
                        fix: Some(FixAction::EnableMod {
                            folder: dep_mod.installed.folder.clone(),
                            title: dep_mod.title.clone(),
                        }),
                    });
                }
                continue;
            }

            // Not installed at all: try resolving via index.
            if let Some(entry) = alts.iter().find_map(|a| manifest::find_by_mod_id(index, a)) {
                if seen_missing.insert(entry.id.clone()) {
                    issues.push(DiagnosticIssue {
                        id: format!("dep:missing:{}:{}", m.installed.folder, entry.id),
                        severity: Severity::Error,
                        kind: IssueKind::MissingDependency,
                        title: format!("{} is missing dependency {}", m.title, entry.title),
                        detail: format!(
                            "{} requires {}, which isn't installed yet.",
                            m.title,
                            alts.join(" or ")
                        ),
                        mod_folder: Some(m.installed.folder.clone()),
                        mod_title: Some(m.title.clone()),
                        fix: Some(FixAction::InstallMod {
                            id: entry.id.clone(),
                            title: entry.title.clone(),
                        }),
                    });
                }
            } else if seen_missing.insert(dep_key.clone()) {
                let names = alts.join(" or ");
                issues.push(DiagnosticIssue {
                    id: format!("dep:missing:{}:{}", m.installed.folder, dep_key),
                    severity: Severity::Error,
                    kind: IssueKind::MissingDependency,
                    title: format!("{} is missing dependency {}", m.title, names),
                    detail: format!(
                        "{} requires {}, which isn't installed and wasn't found in the mod index. you'll need to install it manually.",
                        m.title, names
                    ),
                    mod_folder: Some(m.installed.folder.clone()),
                    mod_title: Some(m.title.clone()),
                    fix: None,
                });
            }
        }

        // Also check index-level `requires` (e.g. TALISMAN_ID) not already covered.
        if let Some(entry) = m.entry {
            for req_id in &entry.requires {
                if req_id == STEAMODDED_ID {
                    continue;
                }
                let Some(req_entry) = index.get(req_id) else {
                    continue;
                };
                if is_entry_satisfied(&enabled_ids, &enabled_names, req_entry) {
                    continue;
                }
                if let Some(dep_mod) =
                    find_disabled_for_entry(&disabled_by_id, &disabled_by_name, req_entry)
                {
                    if seen_disabled.insert(dep_mod.installed.folder.clone()) {
                        issues.push(DiagnosticIssue {
                            id: format!(
                                "dep:disabled:{}:{}",
                                m.installed.folder, dep_mod.installed.folder
                            ),
                            severity: Severity::Error,
                            kind: IssueKind::DisabledDependency,
                            title: format!("{} needs {}, which is disabled", m.title, dep_mod.title),
                            detail: format!(
                                "{} depends on {}, but {} is turned off (.lovelyignore). enable it so {} can load.",
                                m.title,
                                req_entry.title,
                                dep_mod.installed.folder,
                                m.title
                            ),
                            mod_folder: Some(m.installed.folder.clone()),
                            mod_title: Some(m.title.clone()),
                            fix: Some(FixAction::EnableMod {
                                folder: dep_mod.installed.folder.clone(),
                                title: dep_mod.title.clone(),
                            }),
                        });
                    }
                } else if seen_missing.insert(req_entry.id.clone()) {
                    issues.push(DiagnosticIssue {
                        id: format!("dep:missing:{}:{}", m.installed.folder, req_entry.id),
                        severity: Severity::Error,
                        kind: IssueKind::MissingDependency,
                        title: format!("{} is missing dependency {}", m.title, req_entry.title),
                        detail: format!(
                            "{} requires {}, which isn't installed yet.",
                            m.title, req_entry.title
                        ),
                        mod_folder: Some(m.installed.folder.clone()),
                        mod_title: Some(m.title.clone()),
                        fix: Some(FixAction::InstallMod {
                            id: req_entry.id.clone(),
                            title: req_entry.title.clone(),
                        }),
                    });
                }
            }
        }
    }
}

fn entry_lookup_names(e: &ModEntry) -> Vec<String> {
    let mut names = vec![norm(&e.title)];
    if let Some(f) = &e.folder_name {
        names.push(norm(f));
    }
    for id in &e.mod_ids {
        names.push(norm(id));
    }
    if e.id == TALISMAN_ID {
        names.push("talisman".into());
        names.push("amulet".into());
    }
    names
}

fn is_entry_satisfied(
    enabled_ids: &HashSet<&str>,
    enabled_names: &HashSet<String>,
    req: &ModEntry,
) -> bool {
    if enabled_ids.contains(req.id.as_str()) {
        return true;
    }
    entry_lookup_names(req)
        .iter()
        .any(|n| enabled_names.contains(n))
}

fn find_disabled_for_entry<'a>(
    disabled_by_id: &HashMap<&str, &'a ModInfo<'a>>,
    disabled_by_name: &HashMap<String, &'a ModInfo<'a>>,
    req: &ModEntry,
) -> Option<&'a ModInfo<'a>> {
    if let Some(m) = disabled_by_id.get(req.id.as_str()) {
        return Some(*m);
    }
    entry_lookup_names(req)
        .into_iter()
        .find_map(|n| disabled_by_name.get(&n).copied())
}

// ---------------------------------------------------------------------------
// (e) Active conflicts between enabled mods
// ---------------------------------------------------------------------------

fn mod_conflicts(m: &ModInfo<'_>) -> HashSet<String> {
    let mut out = HashSet::new();
    if let Some(man) = &m.manifest {
        for c in &man.conflicts {
            for alt in manifest::dep_alternatives(c) {
                out.insert(norm(&alt));
            }
        }
    }
    if let Some(entry) = m.entry {
        for c in &entry.conflicts {
            for alt in manifest::dep_alternatives(c) {
                out.insert(norm(&alt));
            }
        }
    }
    out
}

fn check_conflicts(mods: &[ModInfo<'_>], issues: &mut Vec<DiagnosticIssue>) {
    let enabled: Vec<&ModInfo<'_>> = mods.iter().filter(|m| m.installed.enabled).collect();
    let conflicts: Vec<HashSet<String>> = enabled.iter().map(|m| mod_conflicts(m)).collect();

    for i in 0..enabled.len() {
        for j in (i + 1)..enabled.len() {
            let a = enabled[i];
            let b = enabled[j];
            let a_hits_b = !conflicts[i].is_disjoint(&b.names);
            let b_hits_a = !conflicts[j].is_disjoint(&a.names);
            if a_hits_b || b_hits_a {
                // Prefer not suggesting disabling Steamodded if it's involved.
                let disable = if b.is_smods && !a.is_smods { a } else { b };
                issues.push(DiagnosticIssue {
                    id: format!("conflict:{}:{}", a.installed.folder, b.installed.folder),
                    severity: Severity::Error,
                    kind: IssueKind::Conflict,
                    title: format!("{} conflicts with {}", a.title, b.title),
                    detail: format!(
                        "{} and {} are both enabled, but they're marked as incompatible. disable one of them to avoid crashes.",
                        a.title, b.title
                    ),
                    mod_folder: Some(a.installed.folder.clone()),
                    mod_title: Some(a.title.clone()),
                    fix: Some(FixAction::DisableMod {
                        folder: disable.installed.folder.clone(),
                        title: disable.title.clone(),
                    }),
                });
            }
        }
    }
}

/// Undeclared conflicts found by looking at what the mods change (see [`crate::clash`]).
fn check_clashes(mods: &[ModInfo<'_>], issues: &mut Vec<DiagnosticIssue>) {
    let installed: Vec<InstalledMod> = mods
        .iter()
        .filter(|m| m.installed.enabled && !m.is_smods)
        .map(|m| m.installed.clone())
        .collect();
    for c in crate::clash::find_clashes(&installed) {
        let declared = [format!("conflict:{}:{}", c.a, c.b), format!("conflict:{}:{}", c.b, c.a)];
        if issues.iter().any(|i| declared.contains(&i.id)) {
            continue;
        }
        let (Some(a), Some(b)) = (
            mods.iter().find(|m| m.installed.folder == c.a),
            mods.iter().find(|m| m.installed.folder == c.b),
        ) else {
            continue;
        };
        let (title, detail) = match &c.kind {
            crate::clash::ClashKind::Patch { file } => (
                format!("{} and {} change the same code", a.title, b.title),
                format!(
                    "both replace the same lines of {file}. lovely applies one and skips the other, so part of one mod won't work. turn one off if something seems broken."
                ),
            ),
            crate::clash::ClashKind::Art { atlas } => (
                format!("{} and {} replace the same art", a.title, b.title),
                format!("both swap out the {atlas} sprite sheet, so only one of them will show. turn one off to pick."),
            ),
        };
        issues.push(DiagnosticIssue {
            id: format!("clash:{}:{}", c.a, c.b),
            severity: Severity::Warning,
            kind: IssueKind::Conflict,
            title,
            detail,
            mod_folder: Some(a.installed.folder.clone()),
            mod_title: Some(a.title.clone()),
            fix: Some(FixAction::DisableMod {
                folder: b.installed.folder.clone(),
                title: b.title.clone(),
            }),
        });
    }
}

// ---------------------------------------------------------------------------
// (f) Duplicate mod IDs / colliding `provides` among enabled mods
// ---------------------------------------------------------------------------

fn check_duplicate_ids(mods: &[ModInfo<'_>], issues: &mut Vec<DiagnosticIssue>) {
    let enabled: Vec<&ModInfo<'_>> = mods.iter().filter(|m| m.installed.enabled).collect();
    // Map normalized id -> list of (enabled index, display id)
    let mut providers: HashMap<String, Vec<(usize, String)>> = HashMap::new();

    for (idx, m) in enabled.iter().enumerate() {
        let mut seen_for_mod: HashSet<String> = HashSet::new();
        if let Some(man) = &m.manifest {
            for raw_id in man.ids() {
                let n = norm(&raw_id);
                if !n.is_empty() && seen_for_mod.insert(n.clone()) {
                    providers.entry(n).or_default().push((idx, raw_id));
                }
            }
        } else if m.is_smods && seen_for_mod.insert("steamodded".into()) {
            providers
                .entry("steamodded".into())
                .or_default()
                .push((idx, "Steamodded".into()));
        }
    }

    // Group colliding IDs by unordered mod pair (i, j) so we emit one clean issue per pair.
    let mut pair_collisions: HashMap<(usize, usize), Vec<String>> = HashMap::new();
    for entries in providers.values() {
        if entries.len() < 2 {
            continue;
        }
        for x in 0..entries.len() {
            for y in (x + 1)..entries.len() {
                let (i, ref id_a) = entries[x];
                let (j, _) = entries[y];
                let pair = if i < j { (i, j) } else { (j, i) };
                let list = pair_collisions.entry(pair).or_default();
                if !list.iter().any(|existing| norm(existing) == norm(id_a)) {
                    list.push(id_a.clone());
                }
            }
        }
    }

    let mut pairs: Vec<((usize, usize), Vec<String>)> = pair_collisions.into_iter().collect();
    pairs.sort_by_key(|((i, j), _)| (*i, *j));

    for ((i, j), mut ids) in pairs {
        ids.sort();
        let a = enabled[i];
        let b = enabled[j];

        // If one mod supersedes the other via `provides` (e.g. Amulet provides Talisman),
        // suggest disabling the superseded one.
        let a_provides_b = a.manifest.as_ref().is_some_and(|am| {
            b.manifest.as_ref().is_some_and(|bm| {
                am.provides
                    .iter()
                    .any(|p| norm(&manifest::dep_name(p)) == norm(&bm.id))
            })
        });
        let b_provides_a = b.manifest.as_ref().is_some_and(|bm| {
            a.manifest.as_ref().is_some_and(|am| {
                bm.provides
                    .iter()
                    .any(|p| norm(&manifest::dep_name(p)) == norm(&am.id))
            })
        });
        let disable = if b_provides_a && !a_provides_b { a } else { b };

        let id_list = ids.join(", ");
        issues.push(DiagnosticIssue {
            id: format!("duplicate:{}:{}", a.installed.folder, b.installed.folder),
            severity: Severity::Warning,
            kind: IssueKind::DuplicateModId,
            title: format!("duplicate mod id: {id_list}"),
            detail: format!(
                "both {} ({}) and {} ({}) are enabled and provide {}. disable one so they don't clash.",
                a.title, a.installed.folder, b.title, b.installed.folder, id_list
            ),
            mod_folder: Some(disable.installed.folder.clone()),
            mod_title: Some(disable.title.clone()),
            fix: Some(FixAction::DisableMod {
                folder: disable.installed.folder.clone(),
                title: disable.title.clone(),
            }),
        });
    }
}

// ---------------------------------------------------------------------------
// (g) Broken/unreadable manifests & malformed mod folders
// ---------------------------------------------------------------------------

fn is_ignored_fs_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.')
        || matches!(lower.as_str(), "__macosx" | "thumbs.db" | "desktop.ini")
}

fn dir_has_mod_content(dir: &Path, depth: usize) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return false;
    };
    for entry in rd.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().to_string();
        if is_ignored_fs_entry(&name) {
            continue;
        }
        let path = entry.path();
        let lower = name.to_ascii_lowercase();
        if path.is_file() {
            if lower.ends_with(".lua")
                || lower.ends_with(".toml")
                || (!manifest::skip_json(&name) && lower.ends_with(".json"))
            {
                return true;
            }
        } else if path.is_dir() {
            if lower == "lovely" {
                return true;
            }
            if depth > 0 && dir_has_mod_content(&path, depth - 1) {
                return true;
            }
        }
    }
    false
}

fn check_folders_and_manifests(mods: &[ModInfo<'_>], issues: &mut Vec<DiagnosticIssue>) {
    for m in mods.iter().filter(|m| m.installed.enabled) {
        let dir = &m.installed.path;
        if !dir.is_dir() {
            continue;
        }

        let Ok(rd) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
        entries.sort_by_key(|e| e.file_name());

        // 1. Check top-level .json files for malformed JSON (excluding .mm.json & skip_json).
        for e in &entries {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || manifest::skip_json(&name) || !e.path().is_file() {
                continue;
            }
            match std::fs::read_to_string(e.path()) {
                Ok(raw) => {
                    let cleaned = crate::index::lenient_json(&raw);
                    if let Err(err) = serde_json::from_str::<serde_json::Value>(&cleaned) {
                        issues.push(DiagnosticIssue {
                            id: format!("manifest:broken:{}:{name}", m.installed.folder),
                            severity: Severity::Warning,
                            kind: IssueKind::BrokenManifest,
                            title: format!("broken json manifest in {}", m.title),
                            detail: format!(
                                "{name} in {} couldn't be parsed as json ({err}). Steamodded may fail to load this mod.",
                                m.installed.folder
                            ),
                            mod_folder: Some(m.installed.folder.clone()),
                            mod_title: Some(m.title.clone()),
                            fix: Some(FixAction::OpenFolder {
                                folder: m.installed.folder.clone(),
                            }),
                        });
                    }
                }
                Err(err) => {
                    issues.push(DiagnosticIssue {
                        id: format!("manifest:broken:{}:{name}", m.installed.folder),
                        severity: Severity::Warning,
                        kind: IssueKind::BrokenManifest,
                        title: format!("unreadable manifest in {}", m.title),
                        detail: format!(
                            "couldn't read {name} in {} ({err}).",
                            m.installed.folder
                        ),
                        mod_folder: Some(m.installed.folder.clone()),
                        mod_title: Some(m.title.clone()),
                        fix: Some(FixAction::OpenFolder {
                            folder: m.installed.folder.clone(),
                        }),
                    });
                }
            }
        }

        // 2. Check doubly-nested folder (only contains a single non-hidden subfolder
        // that isn't `lovely`, and that subfolder has mod files).
        let visible: Vec<_> = entries
            .iter()
            .filter(|e| !is_ignored_fs_entry(&e.file_name().to_string_lossy()))
            .collect();

        if visible.len() == 1 && visible[0].path().is_dir() {
            let sub_name = visible[0].file_name().to_string_lossy().to_string();
            if !sub_name.eq_ignore_ascii_case("lovely")
                && dir_has_mod_content(&visible[0].path(), 1)
            {
                issues.push(DiagnosticIssue {
                    id: format!("folder:nested:{}", m.installed.folder),
                    severity: Severity::Warning,
                    kind: IssueKind::NestedModFolder,
                    title: format!("{} looks doubly nested", m.title),
                    detail: format!(
                        "{} only contains a single subfolder ({sub_name}). if you unzipped it by hand, move the files inside {sub_name} up into {}.",
                        m.installed.folder, m.installed.folder
                    ),
                    mod_folder: Some(m.installed.folder.clone()),
                    mod_title: Some(m.title.clone()),
                    fix: Some(FixAction::OpenFolder {
                        folder: m.installed.folder.clone(),
                    }),
                });
                continue;
            }
        }

        // 3. Check empty mod folder (no .lua, manifest .json, .toml, or lovely folder).
        if !dir_has_mod_content(dir, 2) {
            issues.push(DiagnosticIssue {
                id: format!("folder:empty:{}", m.installed.folder),
                severity: Severity::Warning,
                kind: IssueKind::EmptyModFolder,
                title: format!("{} has no mod files", m.title),
                detail: format!(
                    "{} doesn't contain any .lua, manifest .json, or lovely patch files, so Balatro won't load anything from it.",
                    m.installed.folder
                ),
                mod_folder: Some(m.installed.folder.clone()),
                mod_title: Some(m.title.clone()),
                fix: Some(FixAction::OpenFolder {
                    folder: m.installed.folder.clone(),
                }),
            });
        }
    }
}

// ---------------------------------------------------------------------------
// (h) Outdated Steamodded / enabled mods
// ---------------------------------------------------------------------------

fn check_outdated(mods: &[ModInfo<'_>], issues: &mut Vec<DiagnosticIssue>) {
    for m in mods.iter().filter(|m| m.installed.enabled) {
        let (Some(marker), Some(entry)) = (&m.installed.marker, m.entry) else {
            continue;
        };
        if marker.version.trim().is_empty()
            || entry.version.trim().is_empty()
            || marker.version == entry.version
        {
            continue;
        }
        let is_smods = entry.id == STEAMODDED_ID;
        let is_core = matches!(entry.id.as_str(), TALISMAN_ID | SPECTRALLIB_ID);
        let severity = if is_smods {
            Severity::Warning
        } else {
            Severity::Info
        };
        let detail = if is_smods {
            format!(
                "installed {} but {} is available. keeping steamodded up to date prevents mod compatibility issues.",
                marker.version, entry.version
            )
        } else if is_core {
            format!(
                "core library {} has an update ({} → {}).",
                entry.title, marker.version, entry.version
            )
        } else {
            format!(
                "installed {} → {} is available.",
                marker.version, entry.version
            )
        };
        issues.push(DiagnosticIssue {
            id: format!("outdated:{}", m.installed.folder),
            severity,
            kind: IssueKind::OutdatedMod,
            title: format!("{} update available", entry.title),
            detail,
            mod_folder: Some(m.installed.folder.clone()),
            mod_title: Some(entry.title.clone()),
            fix: Some(FixAction::InstallMod {
                id: entry.id.clone(),
                title: entry.title.clone(),
            }),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::{IGNORE, MARKER, Marker, list_installed};
    use crate::model::Source;

    fn make_entry(id: &str, title: &str, version: &str, mod_ids: &[&str]) -> ModEntry {
        ModEntry {
            id: id.into(),
            source: Source::Bmi,
            title: title.into(),
            version: version.into(),
            mod_ids: mod_ids.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    fn write_marker(dir: &Path, id: &str, title: &str, version: &str) {
        let mk = Marker {
            id: id.into(),
            title: title.into(),
            version: version.into(),
            source: Source::Bmi,
            installed_at: 0,
        };
        std::fs::write(dir.join(MARKER), serde_json::to_vec(&mk).unwrap()).unwrap();
    }

    fn make_paths(game_dir: &Path, mods_dir: &Path) -> GamePaths {
        GamePaths {
            platform: Platform::Windows,
            game_dir: Some(game_dir.to_path_buf()),
            mods_dir: Some(mods_dir.to_path_buf()),
            proton: false,
        }
    }

    fn setup_healthy() -> (tempfile::TempDir, GamePaths, ModIndex) {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("game");
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::write(game.join("winmm.dll"), b"lovely-dll-bytes").unwrap();

        // Lovely internal dir should never be flagged
        std::fs::create_dir_all(mods.join("lovely")).unwrap();

        // Steamodded
        let smods_dir = mods.join("smods");
        std::fs::create_dir_all(&smods_dir).unwrap();
        std::fs::write(smods_dir.join("core.lua"), "-- smods").unwrap();
        write_marker(&smods_dir, STEAMODDED_ID, "Steamodded", "1.0.0");

        // Regular healthy mod with manifest
        let cool_dir = mods.join("CoolMod");
        std::fs::create_dir_all(&cool_dir).unwrap();
        std::fs::write(cool_dir.join("main.lua"), "-- cool").unwrap();
        std::fs::write(
            cool_dir.join("cool.json"),
            r#"{"id":"CoolMod","name":"Cool Mod","main_file":"main.lua","dependencies":["Steamodded (>=1.0)"]}"#,
        )
        .unwrap();
        write_marker(&cool_dir, "bmi:a@CoolMod", "Cool Mod", "1.0.0");

        let index = ModIndex {
            generated_at: 0,
            mods: vec![
                make_entry(STEAMODDED_ID, "Steamodded", "1.0.0", &["Steamodded"]),
                make_entry(TALISMAN_ID, "Talisman", "2.0.0", &["Talisman", "Amulet"]),
                make_entry("bmi:a@CoolMod", "Cool Mod", "1.0.0", &["CoolMod"]),
                make_entry("bmi:b@LibX", "Lib X", "1.0.0", &["LibX"]),
            ],
        };

        let paths = make_paths(&game, &mods);
        (tmp, paths, index)
    }

    #[test]
    fn healthy_setup_has_zero_issues() {
        let (_tmp, paths, index) = setup_healthy();
        let installed = list_installed(paths.mods_dir.as_deref().unwrap()).unwrap();
        let report = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));
        assert!(report.issues.is_empty(), "expected 0 issues, got: {:?}", report.issues);
        assert_eq!(report.summary.errors, 0);
        assert_eq!(report.summary.warnings, 0);
        assert_eq!(report.summary.info, 0);
        assert_eq!(report.summary.mods_checked, 2);
        assert_eq!(report.summary.enabled_count, 2);
    }

    #[test]
    fn detects_lovely_missing_corrupt_duplicate_and_outdated() {
        let (_tmp, paths, index) = setup_healthy();
        let game = paths.game_dir.as_deref().unwrap();
        let installed = list_installed(paths.mods_dir.as_deref().unwrap()).unwrap();

        // Missing lovely
        std::fs::remove_file(game.join("winmm.dll")).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, None, Some("v0.9.0"));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::LovelyMissing
                && i.severity == Severity::Error
                && i.fix == Some(FixAction::InstallLovely)
        }));

        // 0-byte / corrupt lovely
        std::fs::write(game.join("winmm.dll"), b"").unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.8.0"), Some("v0.9.0"));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::LovelyCorrupt
                && i.severity == Severity::Error
                && i.fix == Some(FixAction::InstallLovely)
        }));
        // Should not also report outdated when corrupt
        assert!(!r.issues.iter().any(|i| i.kind == IssueKind::LovelyOutdated));

        // Duplicate lovely DLLs (both winmm.dll and version.dll)
        std::fs::write(game.join("winmm.dll"), b"real-winmm").unwrap();
        std::fs::write(game.join("version.dll"), b"old-version").unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.8.0"), Some("v0.9.0"));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::LovelyDuplicate
                && i.severity == Severity::Error
                && i.fix == Some(FixAction::CleanLovelyDll)
        }));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::LovelyOutdated
                && i.severity == Severity::Warning
                && i.fix == Some(FixAction::InstallLovely)
        }));

        // Clean duplicate removes legacy version.dll and keeps winmm.dll
        let status = clean_duplicate_lovely(&paths).unwrap();
        assert!(status.installed);
        assert!(game.join("winmm.dll").exists());
        assert!(!game.join("version.dll").exists());

        // Newer local lovely version should not be flagged as outdated
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.10.0"), Some("v0.9.0"));
        assert!(!r.issues.iter().any(|i| i.kind == IssueKind::LovelyOutdated));
    }

    #[test]
    fn detects_steamodded_disabled_and_missing() {
        let (_tmp, paths, index) = setup_healthy();
        let mods = paths.mods_dir.as_deref().unwrap();

        // Disable Steamodded
        std::fs::write(mods.join("smods").join(IGNORE), b"").unwrap();
        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::SteamoddedDisabled
                && i.severity == Severity::Error
                && matches!(&i.fix, Some(FixAction::EnableMod { folder, .. }) if folder == "smods")
        }));
        // Should not spam per-mod disabled dep for Steamodded
        assert!(!r.issues.iter().any(|i| i.kind == IssueKind::DisabledDependency));

        // Remove Steamodded completely
        std::fs::remove_dir_all(mods.join("smods")).unwrap();
        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::SteamoddedMissing
                && i.severity == Severity::Error
                && matches!(&i.fix, Some(FixAction::InstallMod { id, .. }) if id == STEAMODDED_ID)
        }));
    }

    #[test]
    fn detects_disabled_missing_and_or_alternative_deps() {
        let (_tmp, paths, index) = setup_healthy();
        let mods = paths.mods_dir.as_deref().unwrap();

        // Install LibX disabled
        let libx = mods.join("LibX");
        std::fs::create_dir_all(&libx).unwrap();
        std::fs::write(libx.join("main.lua"), "-- libx").unwrap();
        std::fs::write(libx.join("lib.json"), r#"{"id":"LibX","name":"Lib X","main_file":"main.lua"}"#).unwrap();
        std::fs::write(libx.join(IGNORE), b"").unwrap();

        // Install Amulet enabled (satisfies Talisman | Amulet)
        let amulet = mods.join("Amulet");
        std::fs::create_dir_all(&amulet).unwrap();
        std::fs::write(amulet.join("a.lua"), "-- amulet").unwrap();
        std::fs::write(
            amulet.join("a.json"),
            r#"{"id":"Amulet","name":"Amulet","main_file":"a.lua","provides":["Talisman"]}"#,
        )
        .unwrap();

        // Mod needing: LibX (disabled), UnknownDep (missing, not in index),
        // CoolMod | MissingAlt (OR satisfied by enabled CoolMod),
        // Talisman | Amulet (OR satisfied by Amulet),
        // and another mod needing an index-resolvable missing mod.
        let needer = mods.join("Needer");
        std::fs::create_dir_all(&needer).unwrap();
        std::fs::write(needer.join("n.lua"), "-- needer").unwrap();
        std::fs::write(
            needer.join("n.json"),
            r#"{"id":"Needer","name":"Needer","main_file":"n.lua","dependencies":["LibX (>=1.0)","UnknownDep","CoolMod | MissingAlt","Talisman | Amulet","Lovely (>=0.9)"]}"#,
        )
        .unwrap();

        // Disabled mod with missing deps should be skipped completely
        let off_mod = mods.join("DisabledMod");
        std::fs::create_dir_all(&off_mod).unwrap();
        std::fs::write(off_mod.join("d.lua"), "-- off").unwrap();
        std::fs::write(
            off_mod.join("d.json"),
            r#"{"id":"DisabledMod","main_file":"d.lua","dependencies":["TotallyMissingMod"]}"#,
        )
        .unwrap();
        std::fs::write(off_mod.join(IGNORE), b"").unwrap();

        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));

        // Disabled dependency LibX -> EnableMod
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::DisabledDependency
                && i.mod_folder.as_deref() == Some("Needer")
                && matches!(&i.fix, Some(FixAction::EnableMod { folder, .. }) if folder == "LibX")
        }));
        // UnknownDep -> MissingDependency with fix: None
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::MissingDependency
                && i.title.contains("UnknownDep")
                && i.fix.is_none()
        }));
        // OR alternatives satisfied -> no issue for MissingAlt, Talisman, or Amulet
        assert!(!r.issues.iter().any(|i| i.title.contains("MissingAlt")));
        assert!(!r.issues.iter().any(|i| i.title.contains("Talisman")));
        // DisabledMod skipped
        assert!(!r.issues.iter().any(|i| i.title.contains("TotallyMissingMod")));

        // Remove LibX completely -> should now be MissingDependency with InstallMod fix from index
        std::fs::remove_dir_all(&libx).unwrap();
        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::MissingDependency
                && matches!(&i.fix, Some(FixAction::InstallMod { id, .. }) if id == "bmi:b@LibX")
        }));
    }

    #[test]
    fn detects_active_conflicts_and_deduplicates_pairs() {
        let (_tmp, paths, mut index) = setup_healthy();
        let mods = paths.mods_dir.as_deref().unwrap();

        // Mod A conflicts with Mod B in manifest, and Mod B also conflicts with Mod A in index
        let mod_a = mods.join("Alpha");
        std::fs::create_dir_all(&mod_a).unwrap();
        std::fs::write(mod_a.join("a.lua"), "-- a").unwrap();
        std::fs::write(
            mod_a.join("a.json"),
            r#"{"id":"Alpha","name":"Alpha","main_file":"a.lua","conflicts":["Beta"]}"#,
        )
        .unwrap();

        let mod_b = mods.join("Beta");
        std::fs::create_dir_all(&mod_b).unwrap();
        std::fs::write(mod_b.join("b.lua"), "-- b").unwrap();
        std::fs::write(
            mod_b.join("b.json"),
            r#"{"id":"Beta","name":"Beta","main_file":"b.lua","conflicts":["Alpha"]}"#,
        )
        .unwrap();
        write_marker(&mod_b, "bmi:x@Beta", "Beta", "1.0.0");

        let mut beta_entry = make_entry("bmi:x@Beta", "Beta", "1.0.0", &["Beta"]);
        beta_entry.conflicts = vec!["Alpha".into()];
        index.mods.push(beta_entry);

        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));
        let conflict_issues: Vec<_> = r
            .issues
            .iter()
            .filter(|i| i.kind == IssueKind::Conflict)
            .collect();
        assert_eq!(conflict_issues.len(), 1, "A<->B conflict should be deduplicated");
        assert_eq!(conflict_issues[0].severity, Severity::Error);
        assert!(matches!(conflict_issues[0].fix, Some(FixAction::DisableMod { .. })));

        // Disabling Beta resolves the active conflict
        std::fs::write(mod_b.join(IGNORE), b"").unwrap();
        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));
        assert!(!r.issues.iter().any(|i| i.kind == IssueKind::Conflict));
    }

    #[test]
    fn detects_duplicate_mod_ids_and_colliding_provides() {
        let (_tmp, paths, index) = setup_healthy();
        let mods = paths.mods_dir.as_deref().unwrap();

        let old_t = mods.join("OldTalisman");
        std::fs::create_dir_all(&old_t).unwrap();
        std::fs::write(old_t.join("t.lua"), "-- t").unwrap();
        std::fs::write(
            old_t.join("t.json"),
            r#"{"id":"Talisman","name":"Old Talisman","main_file":"t.lua"}"#,
        )
        .unwrap();

        let amulet = mods.join("Amulet");
        std::fs::create_dir_all(&amulet).unwrap();
        std::fs::write(amulet.join("a.lua"), "-- a").unwrap();
        std::fs::write(
            amulet.join("a.json"),
            r#"{"id":"Amulet","name":"Amulet","main_file":"a.lua","provides":["Talisman","cdataman"]}"#,
        )
        .unwrap();

        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));
        let dups: Vec<_> = r
            .issues
            .iter()
            .filter(|i| i.kind == IssueKind::DuplicateModId)
            .collect();
        assert_eq!(dups.len(), 1);
        assert_eq!(dups[0].severity, Severity::Warning);
        // Should suggest disabling OldTalisman since Amulet provides Talisman
        assert!(matches!(
            &dups[0].fix,
            Some(FixAction::DisableMod { folder, .. }) if folder == "OldTalisman"
        ));
    }

    #[test]
    fn detects_broken_manifest_nested_folder_and_empty_folder() {
        let (_tmp, paths, index) = setup_healthy();
        let mods = paths.mods_dir.as_deref().unwrap();

        // Broken manifest
        let broken = mods.join("BrokenMod");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("main.lua"), "-- hi").unwrap();
        std::fs::write(broken.join("mod.json"), r#"{"id": "Broken", bad json"#).unwrap();

        // Doubly nested folder
        let nested = mods.join("NestedMod");
        std::fs::create_dir_all(nested.join("NestedMod-main")).unwrap();
        std::fs::write(nested.join("NestedMod-main").join("main.lua"), "-- nested").unwrap();

        // Empty folder (only has .mm.json and readme.txt)
        let empty = mods.join("EmptyMod");
        std::fs::create_dir_all(&empty).unwrap();
        write_marker(&empty, "bmi:x@EmptyMod", "Empty Mod", "1.0.0");
        std::fs::write(empty.join("README.txt"), "just text").unwrap();

        // Legitimate Lovely-only patch mod (only has lovely/ subdir) -> should NOT be flagged!
        let lovely_patch = mods.join("PatchMod");
        std::fs::create_dir_all(lovely_patch.join("lovely")).unwrap();
        std::fs::write(lovely_patch.join("lovely").join("patch.toml"), "manifest = 1").unwrap();

        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));

        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::BrokenManifest
                && i.mod_folder.as_deref() == Some("BrokenMod")
                && matches!(&i.fix, Some(FixAction::OpenFolder { folder }) if folder == "BrokenMod")
        }));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::NestedModFolder
                && i.mod_folder.as_deref() == Some("NestedMod")
                && matches!(&i.fix, Some(FixAction::OpenFolder { folder }) if folder == "NestedMod")
        }));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::EmptyModFolder
                && i.mod_folder.as_deref() == Some("EmptyMod")
                && matches!(&i.fix, Some(FixAction::OpenFolder { folder }) if folder == "EmptyMod")
        }));
        // PatchMod must NOT trigger NestedModFolder or EmptyModFolder
        assert!(!r.issues.iter().any(|i| i.mod_folder.as_deref() == Some("PatchMod")));
    }

    #[test]
    fn detects_outdated_steamodded_and_mods() {
        let (_tmp, paths, mut index) = setup_healthy();
        let mods = paths.mods_dir.as_deref().unwrap();

        // Bump versions in index
        for m in &mut index.mods {
            if m.id == STEAMODDED_ID {
                m.version = "1.1.0".into();
            }
            if m.id == "bmi:a@CoolMod" {
                m.version = "2.0.0".into();
            }
        }

        let installed = list_installed(mods).unwrap();
        let r = diagnose_inner(&paths, &index, &installed, Some("v0.9.0"), Some("v0.9.0"));

        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::OutdatedMod
                && i.severity == Severity::Warning
                && matches!(&i.fix, Some(FixAction::InstallMod { id, .. }) if id == STEAMODDED_ID)
        }));
        assert!(r.issues.iter().any(|i| {
            i.kind == IssueKind::OutdatedMod
                && i.severity == Severity::Info
                && matches!(&i.fix, Some(FixAction::InstallMod { id, .. }) if id == "bmi:a@CoolMod")
        }));
    }
}
