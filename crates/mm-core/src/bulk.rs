//! Bulk mod operations (enable, disable, uninstall, pack from selection) and
//! safe folder resolution for opening Balatro / Lovely / mod directories.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::game::GamePaths;
use crate::install;
use crate::modpack::{self, Modpack};
use crate::saves;
use crate::{Error, Result};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct BulkFailure {
    pub folder: String,
    pub error: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct BulkReport {
    pub succeeded: Vec<String>,
    pub failed: Vec<BulkFailure>,
}

/// Enable or disable multiple mod folders in one pass, deduplicating inputs and
/// collecting per-folder successes and failures without aborting on the first error.
pub fn bulk_set_enabled(mods_dir: &Path, folders: &[String], enabled: bool) -> BulkReport {
    let mut report = BulkReport::default();
    let mut seen: HashSet<&str> = HashSet::new();
    for folder in folders {
        if !seen.insert(folder.as_str()) {
            continue;
        }
        match install::set_enabled(mods_dir, folder, enabled) {
            Ok(()) => report.succeeded.push(folder.clone()),
            Err(e) => report.failed.push(BulkFailure {
                folder: folder.clone(),
                error: e.to_string(),
            }),
        }
    }
    report
}

/// Uninstall multiple mod folders in one pass, deduplicating inputs and
/// collecting per-folder successes and failures cleanly.
pub fn bulk_uninstall(mods_dir: &Path, folders: &[String]) -> BulkReport {
    let mut report = BulkReport::default();
    let mut seen: HashSet<&str> = HashSet::new();
    for folder in folders {
        if !seen.insert(folder.as_str()) {
            continue;
        }
        match install::uninstall(mods_dir, folder) {
            Ok(()) => report.succeeded.push(folder.clone()),
            Err(e) => report.failed.push(BulkFailure {
                folder: folder.clone(),
                error: e.to_string(),
            }),
        }
    }
    report
}

/// Build a modpack containing only the selected installed mod folders.
/// Returns `(pack, skipped_hand_installed_folders)`.
pub fn pack_from_folders(
    mods_dir: &Path,
    name: &str,
    folders: &[String],
) -> Result<(Modpack, Vec<String>)> {
    let wanted: HashSet<&str> = folders.iter().map(String::as_str).collect();
    let selected: Vec<_> = install::list_installed(mods_dir)?
        .into_iter()
        .filter(|m| wanted.contains(m.folder.as_str()))
        .collect();
    Ok(modpack::from_installed(name, &selected, false))
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FolderTarget {
    Mods,
    Game,
    Logs,
    Saves,
    Mod { folder: String },
}

fn is_single_normal_component(folder: &str) -> bool {
    if folder.is_empty() || folder.contains(['/', '\\', '\0']) {
        return false;
    }
    let mut comps = Path::new(folder).components();
    matches!(
        (comps.next(), comps.next()),
        (Some(Component::Normal(_)), None)
    )
}

/// Resolve a requested quick-open folder target to an existing directory on disk.
pub fn resolve_folder(paths: &GamePaths, target: &FolderTarget) -> Result<PathBuf> {
    match target {
        FolderTarget::Mods => {
            let dir = paths
                .mods_dir
                .as_ref()
                .ok_or_else(|| Error::msg("can't find your Mods folder. set it in settings."))?;
            std::fs::create_dir_all(dir)?;
            Ok(dir.clone())
        }
        FolderTarget::Game => {
            let dir = paths
                .game_dir
                .as_ref()
                .ok_or_else(|| Error::msg("can't find the game folder. set it in settings."))?;
            if !dir.is_dir() {
                return Err(Error::msg("the game folder doesn't exist. check settings."));
            }
            Ok(dir.clone())
        }
        FolderTarget::Logs => {
            let mods_dir = paths
                .mods_dir
                .as_ref()
                .ok_or_else(|| Error::msg("can't find your Mods folder. set it in settings."))?;
            let log_dir = mods_dir.join("lovely").join("log");
            if log_dir.is_dir() {
                return Ok(log_dir);
            }
            let lovely_dir = mods_dir.join("lovely");
            if lovely_dir.is_dir() {
                return Ok(lovely_dir);
            }
            Err(Error::msg(
                "no lovely logs yet. launch the game with lovely installed first.",
            ))
        }
        FolderTarget::Saves => {
            let mods_dir = paths
                .mods_dir
                .as_ref()
                .ok_or_else(|| Error::msg("can't find your Mods folder. set it in settings."))?;
            let root = saves::save_root(mods_dir)?;
            if !root.is_dir() {
                return Err(Error::msg(
                    "can't find Balatro's save folder yet. launch the game once first.",
                ));
            }
            Ok(root)
        }
        FolderTarget::Mod { folder } => {
            let mods_dir = paths
                .mods_dir
                .as_ref()
                .ok_or_else(|| Error::msg("can't find your Mods folder. set it in settings."))?;
            if !is_single_normal_component(folder) {
                return Err(Error::msg(format!("{folder} isn't a valid mod folder")));
            }
            let target_dir = mods_dir.join(folder);
            if target_dir.parent() == Some(mods_dir.as_path()) && target_dir.is_dir() {
                Ok(target_dir)
            } else {
                Err(Error::msg(format!(
                    "{folder} isn't an installed mod folder"
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Platform;
    use crate::install::{IGNORE, MARKER, Marker};
    use crate::model::Source;

    fn make_mod(mods_dir: &Path, folder: &str, marker: Option<Marker>) {
        let dir = mods_dir.join(folder);
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(mk) = marker {
            std::fs::write(dir.join(MARKER), serde_json::to_vec_pretty(&mk).unwrap()).unwrap();
        }
    }

    fn sample_marker(id: &str, title: &str, version: &str) -> Marker {
        Marker {
            id: id.into(),
            title: title.into(),
            version: version.into(),
            source: Source::Bmi,
            installed_at: 100,
        }
    }

    fn paths_for(game: Option<PathBuf>, mods: Option<PathBuf>) -> GamePaths {
        GamePaths {
            platform: Platform::current(),
            game_dir: game,
            mods_dir: mods,
            proton: false,
        }
    }

    #[test]
    fn bulk_set_enabled_toggles_dedups_and_collects_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        make_mod(mods, "Alpha", None);
        make_mod(mods, "Beta", None);

        let folders = vec![
            "Alpha".into(),
            "Alpha".into(),
            "Missing".into(),
            "../Escape".into(),
            "Beta".into(),
        ];

        let off = bulk_set_enabled(mods, &folders, false);
        assert_eq!(off.succeeded, vec!["Alpha", "Beta"]);
        assert_eq!(off.failed.len(), 2);
        assert_eq!(off.failed[0].folder, "Missing");
        assert_eq!(off.failed[1].folder, "../Escape");
        assert!(mods.join("Alpha").join(IGNORE).exists());
        assert!(mods.join("Beta").join(IGNORE).exists());

        let on = bulk_set_enabled(mods, &["Alpha".into(), "Alpha".into(), "Beta".into()], true);
        assert_eq!(on.succeeded, vec!["Alpha", "Beta"]);
        assert!(on.failed.is_empty());
        assert!(!mods.join("Alpha").join(IGNORE).exists());
        assert!(!mods.join("Beta").join(IGNORE).exists());
    }

    #[test]
    fn bulk_uninstall_removes_valid_and_reports_invalid() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        make_mod(mods, "Keep", None);
        make_mod(mods, "Drop", None);

        let report = bulk_uninstall(
            mods,
            &["Drop".into(), "Drop".into(), "Ghost".into(), "..".into()],
        );
        assert_eq!(report.succeeded, vec!["Drop"]);
        assert_eq!(report.failed.len(), 2);
        assert_eq!(report.failed[0].folder, "Ghost");
        assert_eq!(report.failed[1].folder, "..");
        assert!(!mods.join("Drop").exists());
        assert!(mods.join("Keep").exists());
    }

    #[test]
    fn pack_from_folders_includes_indexed_and_skips_hand_installed() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        make_mod(
            mods,
            "Cryptid",
            Some(sample_marker("bmi:Math@Cryptid", "Cryptid", "0.5")),
        );
        make_mod(
            mods,
            "Handy",
            Some(sample_marker("ts:a-Handy", "Handy", "2.0")),
        );
        make_mod(mods, "CustomLocal", None);
        make_mod(
            mods,
            "NotSelected",
            Some(sample_marker("bmi:x@y", "Other", "1.0")),
        );

        // Disable Handy to verify selection includes disabled mods too
        install::set_enabled(mods, "Handy", false).unwrap();

        let (pack, skipped) = pack_from_folders(
            mods,
            "My Selection",
            &[
                "Cryptid".into(),
                "Cryptid".into(),
                "Handy".into(),
                "CustomLocal".into(),
                "DoesNotExist".into(),
            ],
        )
        .unwrap();

        assert_eq!(pack.name, "My Selection");
        let ids: Vec<&str> = pack.mods.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["bmi:Math@Cryptid", "ts:a-Handy"]);
        assert_eq!(skipped, vec!["CustomLocal"]);
    }

    #[test]
    fn resolve_folder_handles_all_variants() {
        let tmp = tempfile::tempdir().unwrap();
        let game = tmp.path().join("Game");
        let balatro = tmp.path().join("Balatro");
        let mods = balatro.join("Mods");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::create_dir_all(&balatro).unwrap();
        let paths = paths_for(Some(game.clone()), Some(mods.clone()));

        // Mods creates the directory if missing
        assert!(!mods.exists());
        assert_eq!(resolve_folder(&paths, &FolderTarget::Mods).unwrap(), mods);
        assert!(mods.is_dir());

        // Game returns existing game_dir and errors if missing
        assert_eq!(resolve_folder(&paths, &FolderTarget::Game).unwrap(), game);
        let no_game = paths_for(None, Some(mods.clone()));
        assert!(resolve_folder(&no_game, &FolderTarget::Game).is_err());

        // Saves returns Balatro parent folder
        assert_eq!(
            resolve_folder(&paths, &FolderTarget::Saves).unwrap(),
            balatro
        );

        // Logs errors before lovely exists, falls back to lovely/, prefers lovely/log/
        assert!(resolve_folder(&paths, &FolderTarget::Logs).is_err());
        let lovely = mods.join("lovely");
        std::fs::create_dir_all(&lovely).unwrap();
        assert_eq!(resolve_folder(&paths, &FolderTarget::Logs).unwrap(), lovely);
        let logs = lovely.join("log");
        std::fs::create_dir_all(&logs).unwrap();
        assert_eq!(resolve_folder(&paths, &FolderTarget::Logs).unwrap(), logs);

        // Mod resolves installed child folder
        make_mod(&mods, "CoolMod", None);
        assert_eq!(
            resolve_folder(
                &paths,
                &FolderTarget::Mod {
                    folder: "CoolMod".into()
                }
            )
            .unwrap(),
            mods.join("CoolMod")
        );
    }

    #[test]
    fn resolve_folder_rejects_traversal_and_missing_mod() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("Balatro").join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        let paths = paths_for(None, Some(mods.clone()));

        let bad_inputs = [
            "",
            ".",
            "..",
            "../",
            "../Balatro",
            "a/b",
            "a\\b",
            "/etc",
            "C:\\Windows",
            "NonExistentMod",
        ];
        for bad in bad_inputs {
            let res = resolve_folder(&paths, &FolderTarget::Mod { folder: bad.into() });
            assert!(res.is_err(), "expected error for {bad:?}");
        }
    }
}
