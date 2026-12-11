//! Save backups, profiles, mod settings and crash logs: everything that lives
//! in Balatro's own folder (the parent of the Mods folder).

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::install::{self, InstalledMod};
use crate::model::now_unix;
use crate::{Error, Result};

/// Balatro's save slots. `settings.jkr` (game options) is backed up but shared
/// between profiles.
const SLOTS: &[&str] = &["1", "2", "3"];
const KEEP_BACKUPS: usize = 30;
const IO_BUF_SIZE: usize = 64 * 1024;
static BACKUP_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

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
        let src = e.path();
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&src, &target)?;
        } else {
            std::fs::copy(&src, &target)?;
        }
    }
    Ok(())
}

fn copy_buffered(src: &mut impl Read, dst: &mut impl Write, buf: &mut [u8]) -> std::io::Result<()> {
    loop {
        let n = src.read(buf)?;
        if n == 0 {
            return Ok(());
        }
        dst.write_all(&buf[..n])?;
    }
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

fn zip_saves_to_file(root: &Path, dest: &Path) -> Result<u64> {
    let file = std::fs::File::create(dest)?;
    let writer = BufWriter::with_capacity(IO_BUF_SIZE, file);
    let mut z = zip::ZipWriter::new(writer);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut copy_buf = vec![0u8; IO_BUF_SIZE];

    let mut add = |rel: &str, path: &Path| -> Result<()> {
        z.start_file(rel, opts)?;
        let mut src = std::fs::File::open(path)?;
        copy_buffered(&mut src, &mut z, &mut copy_buf)?;
        Ok(())
    };

    let settings = root.join("settings.jkr");
    if settings.is_file() {
        add("settings.jkr", &settings)?;
    }
    for slot in SLOTS {
        let dir = root.join(slot);
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            let is_file = e
                .file_type()
                .map(|t| t.is_file())
                .unwrap_or_else(|_| e.path().is_file());
            if is_file {
                let path = e.path();
                add(&format!("{slot}/{}", e.file_name().to_string_lossy()), &path)?;
            }
        }
    }
    let mut writer = z.finish()?;
    writer.flush()?;
    let file = writer.into_inner().map_err(|e| e.into_error())?;
    Ok(file.metadata()?.len())
}

fn backups_dir() -> PathBuf {
    app_dir("backups")
}

/// Back up the save slots. `label` says why ("before installing Cryptid").
pub fn backup(mods_dir: &Path, label: &str) -> Result<Backup> {
    backup_to(&backups_dir(), mods_dir, label)
}

/// Async wrapper for [`backup`] off the Tokio worker threads.
pub async fn backup_async(mods_dir: PathBuf, label: String) -> Result<Backup> {
    tokio::task::spawn_blocking(move || backup(&mods_dir, &label))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

pub fn backup_to(dir: &Path, mods_dir: &Path, label: &str) -> Result<Backup> {
    let root = save_root(mods_dir)?;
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

    let seq = BACKUP_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_zip = dir.join(format!(".backup.{}.{seq}.tmp", std::process::id()));
    let size = match zip_saves_to_file(&root, &tmp_zip) {
        Ok(sz) => sz,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_zip);
            return Err(e);
        }
    };
    let final_zip = dir.join(&name);
    if std::fs::rename(&tmp_zip, &final_zip).is_err() {
        let res = std::fs::copy(&tmp_zip, &final_zip);
        let _ = std::fs::remove_file(&tmp_zip);
        res?;
    }
    std::fs::write(dir.join(format!("{name}.label")), label)?;
    prune(dir);
    Ok(Backup {
        file: name,
        created_at: ts,
        label: label.into(),
        size,
    })
}

fn prune(dir: &Path) {
    let mut entries: Vec<(i64, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            if !file.ends_with(".zip") {
                return None;
            }
            let created_at = file.split(['_', '-']).next()?.parse().ok()?;
            Some((created_at, file))
        })
        .collect();
    if entries.len() <= KEEP_BACKUPS {
        return;
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    for (_, file) in entries.into_iter().skip(KEEP_BACKUPS) {
        let _ = std::fs::remove_file(dir.join(&file));
        let _ = std::fs::remove_file(dir.join(format!("{file}.label")));
    }
}

pub fn list_backups() -> Vec<Backup> {
    list_in(&backups_dir())
}

/// Async wrapper for [`list_backups`] off the Tokio worker threads.
pub async fn list_backups_async() -> Result<Vec<Backup>> {
    tokio::task::spawn_blocking(list_backups)
        .await
        .map_err(|e| Error::msg(e.to_string()))
}

fn list_in(dir: &Path) -> Vec<Backup> {
    let mut zips: Vec<(String, i64, u64)> = Vec::new();
    let mut labels: HashSet<String> = HashSet::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let Some(name_str) = name.to_str() else {
            let file = name.to_string_lossy().into_owned();
            if file.ends_with(".zip")
                && let Some(created_at) = file.split(['_', '-']).next().and_then(|s| s.parse().ok())
            {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                zips.push((file, created_at, size));
            } else if let Some(base) = file.strip_suffix(".label") {
                labels.insert(base.to_owned());
            }
            continue;
        };
        if name_str.ends_with(".zip") {
            if let Some(created_at) = name_str
                .split(['_', '-'])
                .next()
                .and_then(|s| s.parse().ok())
            {
                let size = e.metadata().map(|m| m.len()).unwrap_or(0);
                zips.push((name_str.to_owned(), created_at, size));
            }
        } else if let Some(base) = name_str.strip_suffix(".label") {
            labels.insert(base.to_owned());
        }
    }
    let mut out: Vec<Backup> = zips
        .into_iter()
        .map(|(file, created_at, size)| {
            let label = if labels.contains(&file) {
                std::fs::read_to_string(dir.join(format!("{file}.label"))).unwrap_or_default()
            } else {
                String::new()
            };
            Backup {
                file,
                created_at,
                label,
                size,
            }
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

/// Async wrapper for [`restore`] off the Tokio worker threads.
pub async fn restore_async(mods_dir: PathBuf, file: String) -> Result<()> {
    tokio::task::spawn_blocking(move || restore(&mods_dir, &file))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

pub fn restore_from(dir: &Path, mods_dir: &Path, file: &str) -> Result<()> {
    if file.contains(['/', '\\']) || !file.ends_with(".zip") {
        return Err(Error::msg("bad backup name"));
    }
    let zip_file =
        std::fs::File::open(dir.join(file)).map_err(|_| Error::msg("that backup is gone"))?;
    backup_to(dir, mods_dir, "before restoring a backup")?;
    let root = save_root(mods_dir)?;
    clear_slots(&root)?;
    let mut z = zip::ZipArchive::new(BufReader::with_capacity(IO_BUF_SIZE, zip_file))?;
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();
    let mut copy_buf = vec![0u8; IO_BUF_SIZE];
    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        let out = root.join(rel);
        if let Some(p) = out.parent()
            && created_dirs.insert(p.to_path_buf())
        {
            std::fs::create_dir_all(p)?;
        }
        let mut dst = BufWriter::with_capacity(IO_BUF_SIZE, std::fs::File::create(&out)?);
        copy_buffered(&mut f, &mut dst, &mut copy_buf)?;
        dst.flush()?;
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
            .filter(|e| {
                e.file_type().is_ok_and(|t| t.is_dir())
                    && e.file_name().to_str() != Some("_backups")
            })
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

/// Async wrapper for [`read_config`] off the Tokio worker threads.
pub async fn read_config_async(mods_dir: PathBuf, m: InstalledMod) -> Result<ModConfig> {
    tokio::task::spawn_blocking(move || read_config(&mods_dir, &m))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

/// Async wrapper for [`write_config`] off the Tokio worker threads.
pub async fn write_config_async(
    mods_dir: PathBuf,
    mod_id: String,
    value: crate::luatable::Lua,
) -> Result<()> {
    tokio::task::spawn_blocking(move || write_config(&mods_dir, &mod_id, &value))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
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

fn norm_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if c.is_alphanumeric() {
            for lc in c.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

/// Extract up to 60 lines starting at the earliest crash marker line.
/// Scans with `str::find` directly over the buffer to avoid splitting the entire log into lines.
fn find_crash_excerpt(text: &str) -> Option<String> {
    let pos = CRASH_MARKERS[..2]
        .iter()
        .filter_map(|m| text.find(m))
        .min()
        .or_else(|| CRASH_MARKERS[2..].iter().filter_map(|m| text.find(m)).min())?;
    let line_start = text[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let mut excerpt = String::new();
    for (idx, line) in text[line_start..].lines().take(60).enumerate() {
        if idx > 0 {
            excerpt.push('\n');
        }
        excerpt.push_str(line);
    }
    Some(excerpt)
}

fn extract_suspect_tokens(excerpt: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for line in excerpt.lines() {
        // [SMODS Cryptid "items/joker.lua"]:12:
        for part in line.split("[SMODS ").skip(1) {
            if let Some(id) = part.split([' ', '"', ']']).next() {
                let n = norm_name(id);
                if !n.is_empty() && !matches!(n.as_str(), "lovely" | "steamodded" | "smods") {
                    tokens.push(n);
                }
            }
        }
        // .../Mods/Cryptid/items/joker.lua:12:
        for sep in ["Mods/", "Mods\\"] {
            for part in line.split(sep).skip(1) {
                if let Some(f) = part.split(['/', '\\']).next() {
                    let n = norm_name(f);
                    if !n.is_empty() && !matches!(n.as_str(), "lovely" | "steamodded" | "smods") {
                        tokens.push(n);
                    }
                }
            }
        }
    }
    tokens
}

fn resolve_suspects(tokens: &[String], installed: &[InstalledMod]) -> Vec<String> {
    if tokens.is_empty() || installed.is_empty() {
        return Vec::new();
    }
    // Map normalized folder/manifest-id -> first matching installed mod index (preserves order).
    let mut name_to_idx: HashMap<String, usize> = HashMap::with_capacity(installed.len() * 2);
    for (idx, m) in installed.iter().enumerate() {
        name_to_idx.entry(norm_name(&m.folder)).or_insert(idx);
        if let Some(man) = crate::manifest::find_manifest(&m.path) {
            name_to_idx.entry(norm_name(&man.id)).or_insert(idx);
        }
    }
    let mut seen: HashSet<usize> = HashSet::new();
    let mut suspects: Vec<String> = Vec::new();
    for tok in tokens {
        if let Some(&idx) = name_to_idx.get(tok)
            && seen.insert(idx)
        {
            suspects.push(installed[idx].folder.clone());
        }
    }
    suspects
}

/// Look at the newest lovely log and report a crash if there is one.
pub fn last_crash(mods_dir: &Path) -> Result<Option<Crash>> {
    let dir = mods_dir.join("lovely").join("log");
    let mut newest: Option<(PathBuf, Option<std::time::SystemTime>)> = None;
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        if Path::new(&name).extension().is_none_or(|x| x != "log") {
            continue;
        }
        let modified = e.metadata().and_then(|m| m.modified()).ok();
        let is_newer = match &newest {
            None => true,
            Some((_, prev)) => modified > *prev,
        };
        if is_newer {
            newest = Some((e.path(), modified));
        }
    }
    let Some((log_path, modified)) = newest else {
        return Ok(None);
    };
    let bytes = std::fs::read(&log_path)?;
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    let Some(excerpt) = find_crash_excerpt(&text) else {
        return Ok(None);
    };
    let tokens = extract_suspect_tokens(&excerpt);
    let suspects = if tokens.is_empty() {
        Vec::new()
    } else {
        let installed = install::list_installed(mods_dir).unwrap_or_default();
        resolve_suspects(&tokens, &installed)
    };
    let time = modified
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok(Some(Crash {
        log_file: log_path.to_string_lossy().into_owned(),
        time,
        excerpt,
        suspects,
    }))
}

/// Async wrapper for [`last_crash`] off the Tokio worker threads.
pub async fn last_crash_async(mods_dir: PathBuf) -> Result<Option<Crash>> {
    tokio::task::spawn_blocking(move || last_crash(&mods_dir))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

/// Find the crash in a log and which installed mods it mentions.
pub fn analyze(text: &str, installed: &[InstalledMod]) -> Option<(String, Vec<String>)> {
    let excerpt = find_crash_excerpt(text)?;
    let tokens = extract_suspect_tokens(&excerpt);
    let suspects = resolve_suspects(&tokens, installed);
    Some((excerpt, suspects))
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

    #[test]
    fn prune_keeps_newest_backups_without_labels() {
        let (tmp, mods) = setup();
        let bdir = tmp.path().join("backups");
        std::fs::create_dir_all(&bdir).unwrap();
        for i in 0..35 {
            let name = format!("{}_old.zip", 1_700_000_000 + i);
            std::fs::write(bdir.join(&name), b"zip").unwrap();
            if i % 2 == 0 {
                std::fs::write(bdir.join(format!("{name}.label")), format!("lbl {i}")).unwrap();
            }
        }
        let b = backup_to(&bdir, &mods, "latest").unwrap();
        let listed = list_in(&bdir);
        assert_eq!(listed.len(), KEEP_BACKUPS);
        assert_eq!(listed[0].file, b.file);
        assert_eq!(listed[0].label, "latest");
    }

    #[test]
    fn analyze_prioritizes_crash_markers_over_earlier_error() {
        let log = "INFO - start\n[ERROR] minor warning\nINFO - continuing\nstack traceback:\n\t.../Mods/MyMod/a.lua:1\n";
        let (ex, sus) = analyze(log, &[]).unwrap();
        assert!(ex.starts_with("stack traceback:"));
        assert!(sus.is_empty());

        let log2 = "INFO - start\n[ERROR] only error\nline2\n";
        let (ex2, _) = analyze(log2, &[]).unwrap();
        assert!(ex2.starts_with("[ERROR] only error"));
    }

    #[test]
    #[ignore = "perf benchmark"]
    fn bench_saves_hot_paths() {
        use std::time::Instant;

        let (tmp, mods) = setup();
        let root = mods.parent().unwrap().to_path_buf();
        let bdir = tmp.path().join("backups");
        let payload_big = vec![b'A'; 256 * 1024];
        let payload_med = vec![b'B'; 64 * 1024];
        for slot in SLOTS {
            let sdir = root.join(slot);
            std::fs::create_dir_all(&sdir).unwrap();
            for j in 0..5 {
                let p = if j == 0 { &payload_big } else { &payload_med };
                std::fs::write(sdir.join(format!("save_{j}.jkr")), p).unwrap();
            }
        }
        std::fs::write(root.join("settings.jkr"), &payload_med).unwrap();

        // Seed 35 backups so prune() does real work
        for k in 0..35 {
            std::fs::create_dir_all(&bdir).unwrap();
            let fname = format!("{}_seed.zip", 1_700_000_000 + k);
            std::fs::write(bdir.join(&fname), b"dummy").unwrap();
            std::fs::write(bdir.join(format!("{fname}.label")), format!("seed {k}")).unwrap();
        }

        let iters = 10;
        let mut last_file = String::new();
        let t0 = Instant::now();
        for i in 0..iters {
            let b = backup_to(&bdir, &mods, &format!("bench {i}")).unwrap();
            last_file = b.file;
        }
        let backup_ms = t0.elapsed().as_secs_f64() * 1000.0;

        let t1 = Instant::now();
        for _ in 0..iters {
            restore_from(&bdir, &mods, &last_file).unwrap();
        }
        let restore_ms = t1.elapsed().as_secs_f64() * 1000.0;

        // Crash log benchmark: 60 mods + 5MB log (no crash vs crash at end)
        for m in 0..60 {
            let mdir = mods.join(format!("ModFolder_{m:02}"));
            std::fs::create_dir_all(&mdir).unwrap();
            std::fs::write(
                mdir.join("mod.json"),
                format!(r#"{{"id":"ModId{m:02}","main_file":"main.lua"}}"#),
            )
            .unwrap();
        }
        let log_dir = mods.join("lovely").join("log");
        std::fs::create_dir_all(&log_dir).unwrap();
        let mut clean_log = String::with_capacity(5_000_000);
        for line_i in 0..80_000 {
            clean_log.push_str(&format!("INFO - [lovely] patching file_{line_i}.lua ok\n"));
        }
        std::fs::write(log_dir.join("lovely.log"), &clean_log).unwrap();

        let crash_iters = 15;
        let t2 = Instant::now();
        for _ in 0..crash_iters {
            assert!(last_crash(&mods).unwrap().is_none());
        }
        let no_crash_ms = t2.elapsed().as_secs_f64() * 1000.0;

        let mut crash_log = clean_log;
        crash_log.push_str("ERROR - [G] Oops! The game crashed\n");
        crash_log.push_str("[SMODS ModId42 \"items/joker.lua\"]:12: attempt to index nil\n");
        crash_log.push_str("stack traceback:\n\t.../Mods/ModFolder_07/src/x.lua:3\n");
        std::fs::write(log_dir.join("lovely.log"), &crash_log).unwrap();

        let t3 = Instant::now();
        for _ in 0..crash_iters {
            let c = last_crash(&mods).unwrap().unwrap();
            assert_eq!(c.suspects, vec!["ModFolder_42", "ModFolder_07"]);
        }
        let with_crash_ms = t3.elapsed().as_secs_f64() * 1000.0;

        println!(
            "[bench:saves] backup_to={backup_ms:.2}ms ({:.2}ms/op) restore_from={restore_ms:.2}ms ({:.2}ms/op) last_crash_clean={no_crash_ms:.2}ms ({:.2}ms/op) last_crash_hit={with_crash_ms:.2}ms ({:.2}ms/op)",
            backup_ms / iters as f64,
            restore_ms / iters as f64,
            no_crash_ms / crash_iters as f64,
            with_crash_ms / crash_iters as f64,
        );
    }
}
