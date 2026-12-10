//! Save backups, profiles, mod settings and crash logs: everything that lives
//! in Balatro's own folder (the parent of the Mods folder).

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::install::{self, InstalledMod};
use crate::model::now_unix;
use crate::{Error, Result};

/// Balatro's save slots. `settings.jkr` (game options) is backed up but shared
/// between profiles.
const SLOTS: &[&str] = &["1", "2", "3"];
const KEEP_BACKUPS: usize = 30;

pub fn save_root(mods_dir: &Path) -> Result<PathBuf> {
    mods_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| Error::msg("can't find Balatro's save folder"))
}

fn app_dir(name: &str) -> PathBuf {
    crate::config::settings_path().with_file_name(name)
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Backups
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
pub struct Backup {
    pub file: String,
    pub created_at: i64,
    pub label: String,
    pub size: u64,
}

fn zip_saves(root: &Path) -> Result<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut add = |rel: &str, path: &Path| -> Result<()> {
            z.start_file(rel, opts)?;
            z.write_all(&std::fs::read(path)?)?;
            Ok(())
        };
        if root.join("settings.jkr").is_file() {
            add("settings.jkr", &root.join("settings.jkr"))?;
        }
        for slot in SLOTS {
            let dir = root.join(slot);
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in rd.flatten() {
                if e.path().is_file() {
                    add(
                        &format!("{slot}/{}", e.file_name().to_string_lossy()),
                        &e.path(),
                    )?;
                }
            }
        }
        z.finish()?;
    }
    Ok(buf.into_inner())
}

fn backups_dir() -> PathBuf {
    app_dir("backups")
}

/// Back up the save slots. `label` says why ("before installing Cryptid").
pub fn backup(mods_dir: &Path, label: &str) -> Result<Backup> {
    backup_to(&backups_dir(), mods_dir, label)
}

pub fn backup_to(dir: &Path, mods_dir: &Path, label: &str) -> Result<Backup> {
    let root = save_root(mods_dir)?;
    let data = zip_saves(&root)?;
    std::fs::create_dir_all(dir)?;
    let ts = now_unix();
    let slug: String = label
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    let mut name = format!("{ts}_{slug}.zip");
    let mut n = 1;
    while dir.join(&name).exists() {
        n += 1;
        name = format!("{ts}-{n}_{slug}.zip");
    }
    std::fs::write(dir.join(&name), &data)?;
    std::fs::write(dir.join(format!("{name}.label")), label)?;
    prune(dir);
    Ok(Backup {
        file: name,
        created_at: ts,
        label: label.into(),
        size: data.len() as u64,
    })
}

fn prune(dir: &Path) {
    let list = list_in(dir);
    for b in list.into_iter().skip(KEEP_BACKUPS) {
        let _ = std::fs::remove_file(dir.join(&b.file));
        let _ = std::fs::remove_file(dir.join(format!("{}.label", b.file)));
    }
}

pub fn list_backups() -> Vec<Backup> {
    list_in(&backups_dir())
}

fn list_in(dir: &Path) -> Vec<Backup> {
    let mut out: Vec<Backup> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().to_string();
            if !file.ends_with(".zip") {
                return None;
            }
            let created_at = file.split(['_', '-']).next()?.parse().ok()?;
            let label =
                std::fs::read_to_string(dir.join(format!("{file}.label"))).unwrap_or_default();
            Some(Backup {
                size: e.metadata().map(|m| m.len()).unwrap_or(0),
                file,
                created_at,
                label,
            })
        })
        .collect();
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.file.cmp(&a.file)));
    out
}

fn clear_slots(root: &Path) -> Result<()> {
    for slot in SLOTS {
        let d = root.join(slot);
        if d.exists() {
            std::fs::remove_dir_all(d)?;
        }
    }
    Ok(())
}

/// Put a backup back. The current saves get backed up first, so this can be undone.
pub fn restore(mods_dir: &Path, file: &str) -> Result<()> {
    restore_from(&backups_dir(), mods_dir, file)
}

pub fn restore_from(dir: &Path, mods_dir: &Path, file: &str) -> Result<()> {
    if file.contains(['/', '\\']) || !file.ends_with(".zip") {
        return Err(Error::msg("bad backup name"));
    }
    let data = std::fs::read(dir.join(file)).map_err(|_| Error::msg("that backup is gone"))?;
    backup_to(dir, mods_dir, "before restoring a backup")?;
    let root = save_root(mods_dir)?;
    clear_slots(&root)?;
    let mut z = zip::ZipArchive::new(Cursor::new(data))?;
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        let out = root.join(rel);
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        std::fs::write(out, buf)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Profiles: a set of turned-on mods plus its own save slots
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    /// Mod folders that are on in this profile.
    pub enabled: Vec<String>,
    #[serde(default)]
    pub created_at: i64,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
struct ProfileState {
    active: Option<String>,
}

pub struct Profiles {
    dir: PathBuf,
    backups: PathBuf,
}

fn safe_name(name: &str) -> Result<String> {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.trim().is_empty() {
        Err(Error::msg("give the profile a name"))
    } else {
        Ok(clean)
    }
}

impl Default for Profiles {
    fn default() -> Self {
        Self {
            dir: app_dir("profiles"),
            backups: backups_dir(),
        }
    }
}

impl Profiles {
    pub fn at(dir: PathBuf) -> Self {
        Self {
            backups: dir.join("_backups"),
            dir,
        }
    }

    fn state(&self) -> ProfileState {
        std::fs::read(self.dir.join("state.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    fn set_active(&self, name: Option<&str>) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let st = ProfileState {
            active: name.map(String::from),
        };
        std::fs::write(self.dir.join("state.json"), serde_json::to_vec(&st)?)?;
        Ok(())
    }

    pub fn active(&self) -> Option<String> {
        self.state().active
    }

    pub fn list(&self) -> Vec<Profile> {
        let mut out: Vec<Profile> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                serde_json::from_slice(&std::fs::read(e.path().join("profile.json")).ok()?).ok()
            })
            .collect();
        out.sort_by_key(|p| p.created_at);
        out
    }

    fn path(&self, name: &str) -> Result<PathBuf> {
        Ok(self.dir.join(safe_name(name)?))
    }

    /// Make a profile from how things are right now (mods that are on + current saves).
    pub fn create(&self, mods_dir: &Path, name: &str) -> Result<Profile> {
        let p = self.path(name)?;
        if p.join("profile.json").exists() {
            return Err(Error::msg("there's already a profile with that name"));
        }
        let installed = install::list_installed(mods_dir)?;
        let profile = Profile {
            name: name.trim().into(),
            enabled: installed
                .iter()
                .filter(|m| m.enabled)
                .map(|m| m.folder.clone())
                .collect(),
            created_at: now_unix(),
        };
        std::fs::create_dir_all(&p)?;
        self.store_saves(mods_dir, &p)?;
        std::fs::write(p.join("profile.json"), serde_json::to_vec_pretty(&profile)?)?;
        self.set_active(Some(&profile.name))?;
        Ok(profile)
    }

    fn store_saves(&self, mods_dir: &Path, profile_dir: &Path) -> Result<()> {
        let root = save_root(mods_dir)?;
        let saves = profile_dir.join("saves");
        if saves.exists() {
            std::fs::remove_dir_all(&saves)?;
        }
        std::fs::create_dir_all(&saves)?;
        for slot in SLOTS {
            if root.join(slot).is_dir() {
                copy_dir(&root.join(slot), &saves.join(slot))?;
            }
        }
        Ok(())
    }

    /// Remember the current mods + saves into the active profile.
    pub fn save_current(&self, mods_dir: &Path) -> Result<()> {
        let Some(active) = self.active() else {
            return Ok(());
        };
        let p = self.path(&active)?;
        let Ok(bytes) = std::fs::read(p.join("profile.json")) else {
            return Ok(());
        };
        let mut profile: Profile = serde_json::from_slice(&bytes)?;
        let installed = install::list_installed(mods_dir)?;
        profile.enabled = installed
            .iter()
            .filter(|m| m.enabled)
            .map(|m| m.folder.clone())
            .collect();
        self.store_saves(mods_dir, &p)?;
        std::fs::write(p.join("profile.json"), serde_json::to_vec_pretty(&profile)?)?;
        Ok(())
    }

    /// Switch: stash the current profile, back up, then load the other one's mods and saves.
    pub fn switch(&self, mods_dir: &Path, name: &str) -> Result<Vec<String>> {
        let p = self.path(name)?;
        let profile: Profile = serde_json::from_slice(
            &std::fs::read(p.join("profile.json"))
                .map_err(|_| Error::msg("that profile is gone"))?,
        )?;
        self.save_current(mods_dir)?;
        backup_to(
            &self.backups,
            mods_dir,
            &format!("before switching to {}", profile.name),
        )?;
        let root = save_root(mods_dir)?;
        clear_slots(&root)?;
        for slot in SLOTS {
            let from = p.join("saves").join(slot);
            if from.is_dir() {
                copy_dir(&from, &root.join(slot))?;
            }
        }
        let keep: HashSet<String> = profile.enabled.iter().cloned().collect();
        let off = install::enable_only(mods_dir, &keep)?;
        self.set_active(Some(&profile.name))?;
        Ok(off)
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        let p = self.path(name)?;
        if p.exists() {
            std::fs::remove_dir_all(p)?;
        }
        if self.active().as_deref() == Some(name.trim()) {
            self.set_active(None)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Mod settings (Steamodded's config/<id>.jkr)
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
pub struct ModConfig {
    pub mod_id: String,
    /// The settings, or None if the mod has none we can edit.
    pub config: Option<crate::luatable::Lua>,
    /// Came from the mod's defaults (it was never changed in game).
    pub is_default: bool,
    pub error: Option<String>,
}

fn config_path(mods_dir: &Path, mod_id: &str) -> Result<PathBuf> {
    if mod_id.is_empty() || mod_id.contains(['/', '\\', '.']) {
        return Err(Error::msg("bad mod id"));
    }
    Ok(save_root(mods_dir)?
        .join("config")
        .join(format!("{mod_id}.jkr")))
}

/// Settings for an installed mod (by folder).
pub fn read_config(mods_dir: &Path, m: &InstalledMod) -> Result<ModConfig> {
    let Some(man) = crate::manifest::find_manifest(&m.path) else {
        return Ok(ModConfig { mod_id: String::new(), config: None, is_default: false, error: Some("this mod doesn't have a Steamodded manifest, so its settings can't be edited here.".into()) });
    };
    let saved = config_path(mods_dir, &man.id)?;
    let (src, is_default) = match std::fs::read_to_string(&saved) {
        Ok(s) => (Some(s), false),
        Err(_) => (
            std::fs::read_to_string(m.path.join("config.lua")).ok(),
            true,
        ),
    };
    let Some(src) = src else {
        return Ok(ModConfig {
            mod_id: man.id,
            config: None,
            is_default,
            error: Some("this mod has no settings.".into()),
        });
    };
    match crate::luatable::parse(&src) {
        Ok(v) => Ok(ModConfig {
            mod_id: man.id,
            config: Some(v),
            is_default,
            error: None,
        }),
        Err(e) => Ok(ModConfig {
            mod_id: man.id,
            config: None,
            is_default,
            error: Some(e.to_string()),
        }),
    }
}

pub fn write_config(mods_dir: &Path, mod_id: &str, value: &crate::luatable::Lua) -> Result<()> {
    let p = config_path(mods_dir, mod_id)?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(p, crate::luatable::to_source(value))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Crash logs (lovely writes them to Mods/lovely/log)
// ---------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug)]
pub struct Crash {
    pub log_file: String,
    pub time: i64,
    /// The crash message and stack trace.
    pub excerpt: String,
    /// Mod folders that show up in the stack trace, most likely first.
    pub suspects: Vec<String>,
}

const CRASH_MARKERS: &[&str] = &[
    "Oops! The game crashed",
    "stack traceback",
    "[ERROR]",
    "ERROR -",
];

/// Look at the newest lovely log and report a crash if there is one.
pub fn last_crash(mods_dir: &Path) -> Result<Option<Crash>> {
    let dir = mods_dir.join("lovely").join("log");
    let newest = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "log"))
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
    let Some(log) = newest else { return Ok(None) };
    let text = String::from_utf8_lossy(&std::fs::read(log.path())?).into_owned();
    let installed = install::list_installed(mods_dir).unwrap_or_default();
    let time = log
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok(analyze(&text, &installed).map(|(excerpt, suspects)| Crash {
        log_file: log.path().to_string_lossy().into_owned(),
        time,
        excerpt,
        suspects,
    }))
}

/// Find the crash in a log and which installed mods it mentions.
pub fn analyze(text: &str, installed: &[InstalledMod]) -> Option<(String, Vec<String>)> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines
        .iter()
        .position(|l| CRASH_MARKERS[..2].iter().any(|m| l.contains(m)))
        .or_else(|| {
            lines
                .iter()
                .position(|l| CRASH_MARKERS[2..].iter().any(|m| l.contains(m)))
        })?;
    let excerpt: Vec<&str> = lines[start..].iter().take(60).copied().collect();
    let excerpt = excerpt.join("\n");

    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    // what each installed mod is called in stack traces
    let names: Vec<(String, HashSet<String>)> = installed
        .iter()
        .map(|m| {
            let mut n: HashSet<String> = [norm(&m.folder)].into();
            if let Some(man) = crate::manifest::find_manifest(&m.path) {
                n.insert(norm(&man.id));
            }
            (m.folder.clone(), n)
        })
        .collect();
    let mut hits: Vec<(String, usize)> = Vec::new();
    for line in excerpt.lines() {
        let mut found: Vec<String> = Vec::new();
        // [SMODS Cryptid "items/joker.lua"]:12:
        for part in line.split("[SMODS ").skip(1) {
            if let Some(id) = part.split([' ', '"', ']']).next() {
                found.push(norm(id));
            }
        }
        // .../Mods/Cryptid/items/joker.lua:12:
        for sep in ["Mods/", "Mods\\"] {
            for part in line.split(sep).skip(1) {
                if let Some(f) = part.split(['/', '\\']).next() {
                    found.push(norm(f));
                }
            }
        }
        for f in found {
            if f == "lovely" || f == "steamodded" || f == "smods" {
                continue;
            }
            if let Some((folder, _)) = names.iter().find(|(_, n)| n.contains(&f)) {
                match hits.iter_mut().find(|(h, _)| h == folder) {
                    Some(h) => h.1 += 1,
                    None => hits.push((folder.clone(), 1)),
                }
            }
        }
    }
    // keep first-seen order (top of the trace is closest to the error)
    Some((excerpt, hits.into_iter().map(|(f, _)| f).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, PathBuf) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Balatro");
        let mods = root.join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        std::fs::create_dir_all(root.join("1")).unwrap();
        std::fs::write(root.join("1/save.jkr"), "run one").unwrap();
        std::fs::write(root.join("settings.jkr"), "opts").unwrap();
        (tmp, mods)
    }

    #[test]
    fn backup_and_restore() {
        let (tmp, mods) = setup();
        let bdir = tmp.path().join("backups");
        let b = backup_to(&bdir, &mods, "test").unwrap();
        let root = mods.parent().unwrap();
        std::fs::write(root.join("1/save.jkr"), "changed").unwrap();
        std::fs::create_dir_all(root.join("2")).unwrap();
        restore_from(&bdir, &mods, &b.file).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("1/save.jkr")).unwrap(),
            "run one"
        );
        assert!(!root.join("2").exists());
        // restoring made its own backup first
        assert_eq!(list_in(&bdir).len(), 2);
        assert!(restore_from(&bdir, &mods, "../x.zip").is_err());
    }

    #[test]
    fn profiles_swap_saves_and_mods() {
        let (tmp, mods) = setup();
        std::fs::create_dir_all(mods.join("Cool")).unwrap();
        let profiles = Profiles::at(tmp.path().join("profiles"));
        profiles.create(&mods, "modded").unwrap();
        // make a second profile with no mods and a different save
        install::set_enabled(&mods, "Cool", false).unwrap();
        let root = mods.parent().unwrap().to_path_buf();
        std::fs::write(root.join("1/save.jkr"), "vanilla run").unwrap();
        profiles.create(&mods, "vanilla").unwrap();
        assert_eq!(profiles.active().as_deref(), Some("vanilla"));

        profiles.switch(&mods, "modded").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("1/save.jkr")).unwrap(),
            "run one"
        );
        assert!(install::list_installed(&mods).unwrap()[0].enabled);

        profiles.switch(&mods, "vanilla").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("1/save.jkr")).unwrap(),
            "vanilla run"
        );
        assert!(!install::list_installed(&mods).unwrap()[0].enabled);
        assert_eq!(profiles.list().len(), 2);
    }

    #[test]
    fn finds_crash_suspects() {
        let (_tmp, mods) = setup();
        std::fs::create_dir_all(mods.join("CryptidMod")).unwrap();
        std::fs::write(
            mods.join("CryptidMod/c.json"),
            r#"{"id":"Cryptid","main_file":"c.lua"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(mods.join("Other")).unwrap();
        let installed = install::list_installed(&mods).unwrap();
        let log = "INFO - loading\nERROR - [G] Oops! The game crashed\n[SMODS Cryptid \"items/joker.lua\"]:12: attempt to index nil\nstack traceback:\n\t[SMODS _ \"src/utils.lua\"]:5: in function\n\t.../Mods/smods/src/x.lua:3";
        let (ex, sus) = analyze(log, &installed).unwrap();
        assert!(ex.starts_with("ERROR - [G] Oops!"));
        assert_eq!(sus, vec!["CryptidMod"]);
        assert!(analyze("all good\nINFO - fine", &installed).is_none());
    }
}
