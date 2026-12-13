//! Save backups, profiles, mod settings and crash logs: everything that lives
//! in Balatro's own folder (the parent of the Mods folder).

use std::collections::{HashMap, HashSet};
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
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
const MAX_BACKUP_BYTES: u64 = 128 * 1024 * 1024;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn unique_temp_path(parent: &Path, prefix: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".{prefix}-{}-{seq}", std::process::id()))
}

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
        let ft = e.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let target = to.join(e.file_name());
        if ft.is_dir() {
            copy_dir(&e.path(), &target)?;
        } else if ft.is_file() {
            std::fs::copy(e.path(), target)?;
        }
    }
    Ok(())
}

fn copy_buffered(src: &mut impl Read, dst: &mut impl Write, buf: &mut [u8]) -> std::io::Result<u64> {
    let mut total = 0u64;
    loop {
        let n = src.read(buf)?;
        if n == 0 {
            return Ok(total);
        }
        dst.write_all(&buf[..n])?;
        total += n as u64;
    }
}

/// Copy at most `max` bytes. Returns `Ok(max + 1)` when the source is longer,
/// without writing the overflowing chunk.
fn copy_capped(
    src: &mut impl Read,
    dst: &mut impl Write,
    buf: &mut [u8],
    max: u64,
) -> std::io::Result<u64> {
    let mut total = 0u64;
    loop {
        let room = max.saturating_add(1).saturating_sub(total);
        if room == 0 {
            return Ok(total);
        }
        let want = room.min(buf.len() as u64) as usize;
        let n = src.read(&mut buf[..want])?;
        if n == 0 {
            return Ok(total);
        }
        let n64 = n as u64;
        if total.saturating_add(n64) > max {
            return Ok(max.saturating_add(1));
        }
        dst.write_all(&buf[..n])?;
        total += n64;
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

fn add_file_to_zip<W: Write + Seek>(
    z: &mut zip::ZipWriter<W>,
    opts: zip::write::SimpleFileOptions,
    rel: &str,
    path: &Path,
    buf: &mut [u8],
) -> Result<()> {
    z.start_file(rel, opts)?;
    let mut src = std::fs::File::open(path)?;
    copy_buffered(&mut src, z, buf)?;
    Ok(())
}

fn add_dir_to_zip<W: Write + Seek>(
    z: &mut zip::ZipWriter<W>,
    opts: zip::write::SimpleFileOptions,
    dir: &Path,
    prefix: &str,
    buf: &mut [u8],
) -> Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let ft = e.file_type()?;
        if ft.is_symlink() {
            continue;
        }
        let rel = format!("{prefix}/{}", e.file_name().to_string_lossy());
        if ft.is_dir() {
            add_dir_to_zip(z, opts, &e.path(), &rel, buf)?;
        } else if ft.is_file() {
            add_file_to_zip(z, opts, &rel, &e.path(), buf)?;
        }
    }
    Ok(())
}

/// Stream save slots into `dest`. Memory stays at the 64 KiB copy buffer.
fn zip_saves_to_file(root: &Path, dest: &Path) -> Result<u64> {
    let file = std::fs::File::create(dest)?;
    let writer = BufWriter::with_capacity(IO_BUF_SIZE, file);
    let mut z = zip::ZipWriter::new(writer);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut copy_buf = vec![0u8; IO_BUF_SIZE];

    let settings = root.join("settings.jkr");
    if settings.is_file() {
        add_file_to_zip(&mut z, opts, "settings.jkr", &settings, &mut copy_buf)?;
    }
    for slot in SLOTS {
        let dir = root.join(slot);
        if dir.is_dir() {
            add_dir_to_zip(&mut z, opts, &dir, slot, &mut copy_buf)?;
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

/// Parse `(created_at, collision_seq)` from `{ts}_{slug}.zip` (seq = 1) or
/// `{ts}-{seq}_{slug}.zip` (seq = n).
fn parse_backup_ts_seq(file: &str) -> Option<(i64, u64)> {
    if !file.ends_with(".zip") {
        return None;
    }
    let prefix = file.split('_').next()?;
    if let Some((ts_s, seq_s)) = prefix.split_once('-') {
        Some((ts_s.parse().ok()?, seq_s.parse().ok()?))
    } else {
        Some((prefix.parse().ok()?, 1))
    }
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
    let max_seq = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| parse_backup_ts_seq(&e.file_name().to_string_lossy()))
        .filter(|(t, _)| *t == ts)
        .map(|(_, s)| s)
        .max()
        .unwrap_or(0);
    let mut seq = max_seq + 1;
    let mut name = if seq == 1 {
        format!("{ts}_{slug}.zip")
    } else {
        format!("{ts}-{seq}_{slug}.zip")
    };
    while dir.join(&name).exists() {
        seq += 1;
        name = format!("{ts}-{seq}_{slug}.zip");
    }

    let tmp_zip = unique_temp_path(dir, "backup");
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
    if let Err(e) = crate::write_atomic(&dir.join(format!("{name}.label")), label.as_bytes()) {
        let _ = std::fs::remove_file(&final_zip);
        return Err(e);
    }
    prune(dir);
    Ok(Backup {
        file: name,
        created_at: ts,
        label: label.into(),
        size,
    })
}

/// Drop the oldest backups past [`KEEP_BACKUPS`]. Ordering uses the numeric
/// same-second sequence, and label files are not read.
fn prune(dir: &Path) {
    let mut entries: Vec<(i64, u64, String)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let (created_at, seq) = parse_backup_ts_seq(&file)?;
            Some((created_at, seq, file))
        })
        .collect();
    if entries.len() <= KEEP_BACKUPS {
        return;
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)).then(b.2.cmp(&a.2)));
    for (_, _, file) in entries.into_iter().skip(KEEP_BACKUPS) {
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
    let mut zips: Vec<(String, i64, u64, u64)> = Vec::new();
    let mut labels: HashSet<String> = HashSet::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        if let Some(base) = file.strip_suffix(".label") {
            labels.insert(base.to_owned());
            continue;
        }
        if let Some((created_at, seq)) = parse_backup_ts_seq(&file) {
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            zips.push((file, created_at, seq, size));
        }
    }
    let mut out: Vec<(u64, Backup)> = zips
        .into_iter()
        .map(|(file, created_at, seq, size)| {
            let label = if labels.contains(&file) {
                std::fs::read_to_string(dir.join(format!("{file}.label"))).unwrap_or_default()
            } else {
                String::new()
            };
            (
                seq,
                Backup {
                    file,
                    created_at,
                    label,
                    size,
                },
            )
        })
        .collect();
    out.sort_by(|(sa, a), (sb, b)| {
        b.created_at
            .cmp(&a.created_at)
            .then(sb.cmp(sa))
            .then(b.file.cmp(&a.file))
    });
    out.into_iter().map(|(_, b)| b).collect()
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

fn validate_backup_name(file: &str) -> Result<()> {
    if file.is_empty()
        || !file.ends_with(".zip")
        || file.contains(['/', '\\', ':', '\0'])
        || file == ".zip"
    {
        return Err(Error::msg("bad backup name"));
    }
    let mut comps = Path::new(file).components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(()),
        _ => Err(Error::msg("bad backup name")),
    }
}

fn is_allowed_save_entry(rel: &Path) -> bool {
    let comps: Vec<_> = rel.components().collect();
    if comps.is_empty() || !comps.iter().all(|c| matches!(c, Component::Normal(_))) {
        return false;
    }
    if comps.len() == 1 {
        return comps[0].as_os_str() == "settings.jkr";
    }
    comps[0]
        .as_os_str()
        .to_str()
        .is_some_and(|s| SLOTS.contains(&s))
}

/// Stream allowed entries into `stage`, enforcing the allowlist and the 128 MiB
/// cap. Nothing under the live save root is modified. `Ok(true)` means the
/// archive contains `settings.jkr`.
fn stage_backup_zip(zip_file: std::fs::File, stage: &Path) -> Result<bool> {
    let mut z = zip::ZipArchive::new(BufReader::with_capacity(IO_BUF_SIZE, zip_file))?;
    std::fs::create_dir_all(stage)?;
    let mut total: u64 = 0;
    let mut has_settings = false;
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();
    created_dirs.insert(stage.to_path_buf());
    let mut copy_buf = vec![0u8; IO_BUF_SIZE];

    for i in 0..z.len() {
        let mut f = z.by_index(i)?;
        if f.is_symlink() || f.unix_mode().is_some_and(|m| (m & 0o170000) == 0o120000) {
            return Err(Error::msg("that backup contains an unsafe path"));
        }
        if f.is_dir() {
            continue;
        }
        let rel = {
            let name = f
                .name()
                .map_err(|_| Error::msg("that backup contains an unsafe path"))?;
            if name.contains(':') || name.contains('\0') {
                return Err(Error::msg("that backup contains an unsafe path"));
            }
            let Some(enclosed) = f.enclosed_name() else {
                return Err(Error::msg("that backup contains an unsafe path"));
            };
            if !is_allowed_save_entry(&enclosed) {
                return Err(Error::msg("that backup contains unexpected files"));
            }
            enclosed
        };
        if rel.as_os_str() == "settings.jkr" {
            has_settings = true;
        }
        let out = stage.join(&rel);
        if !out.starts_with(stage) {
            return Err(Error::msg("that backup contains an unsafe path"));
        }
        if let Some(parent) = out.parent()
            && created_dirs.insert(parent.to_path_buf())
        {
            std::fs::create_dir_all(parent)?;
        }
        let remaining = MAX_BACKUP_BYTES.saturating_sub(total);
        let mut dst = BufWriter::with_capacity(IO_BUF_SIZE, std::fs::File::create(&out)?);
        let written = copy_capped(&mut f, &mut dst, &mut copy_buf, remaining)?;
        dst.flush()?;
        if written > remaining {
            return Err(Error::msg("that backup is too large"));
        }
        total += written;
    }
    Ok(has_settings)
}

/// Move live save slots (and optionally `settings.jkr`) into a rollback dir
/// inside `root`, run `apply`, and restore everything on error.
fn replace_saves_with_rollback<T>(
    root: &Path,
    include_settings: bool,
    apply: impl FnOnce() -> Result<T>,
) -> Result<T> {
    std::fs::create_dir_all(root)?;
    let rollback = unique_temp_path(root, "mm-save-rollback");
    std::fs::create_dir_all(&rollback)?;
    let mut moved_slots: Vec<&str> = Vec::new();
    let mut had_settings = false;

    let stash = (|| -> Result<()> {
        for &slot in SLOTS {
            let src = root.join(slot);
            if src.exists() {
                std::fs::rename(&src, rollback.join(slot))?;
                moved_slots.push(slot);
            }
        }
        if include_settings {
            let settings = root.join("settings.jkr");
            if settings.is_file() {
                std::fs::copy(&settings, rollback.join("settings.jkr"))?;
                had_settings = true;
            }
        }
        Ok(())
    })();

    if let Err(err) = stash {
        for slot in moved_slots {
            let _ = std::fs::rename(rollback.join(slot), root.join(slot));
        }
        let _ = std::fs::remove_dir_all(&rollback);
        return Err(err);
    }

    match apply() {
        Ok(v) => {
            let _ = std::fs::remove_dir_all(&rollback);
            Ok(v)
        }
        Err(err) => {
            let _ = clear_slots(root);
            for slot in moved_slots {
                let _ = std::fs::rename(rollback.join(slot), root.join(slot));
            }
            if had_settings {
                let _ = std::fs::copy(rollback.join("settings.jkr"), root.join("settings.jkr"));
            }
            let _ = std::fs::remove_dir_all(&rollback);
            Err(err)
        }
    }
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
    validate_backup_name(file)?;
    let root = save_root(mods_dir)?;
    std::fs::create_dir_all(&root)?;
    // Stage and fully validate before backup_to or any change to live slots.
    let stage = unique_temp_path(&root, "mm-restore-stage");
    let staged = (|| -> Result<bool> {
        let zip_file = std::fs::File::open(dir.join(file))
            .map_err(|_| Error::msg("that backup is gone"))?;
        stage_backup_zip(zip_file, &stage)
    })();
    let has_settings = match staged {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(e);
        }
    };
    if let Err(e) = backup_to(dir, mods_dir, "before restoring a backup") {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(e);
    }
    let result = replace_saves_with_rollback(&root, has_settings, || {
        for slot in SLOTS {
            let from = stage.join(slot);
            if from.exists() {
                std::fs::rename(&from, root.join(slot))?;
            }
        }
        let settings = stage.join("settings.jkr");
        if settings.is_file() {
            let dest = root.join("settings.jkr");
            let mut src = std::fs::File::open(&settings)?;
            let mut dst = BufWriter::with_capacity(IO_BUF_SIZE, std::fs::File::create(&dest)?);
            let mut buf = vec![0u8; IO_BUF_SIZE];
            copy_buffered(&mut src, &mut dst, &mut buf)?;
            dst.flush()?;
        }
        Ok(())
    });
    let _ = std::fs::remove_dir_all(&stage);
    result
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
        .take(100)
        .collect();
    let clean = clean.trim();
    if clean.is_empty() {
        return Err(Error::msg("give the profile a name"));
    }
    if clean.eq_ignore_ascii_case("_backups") || crate::is_windows_reserved_name(clean) {
        Ok(format!("profile_{clean}"))
    } else {
        Ok(clean.to_string())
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
        let st = ProfileState {
            active: name.map(String::from),
        };
        crate::write_atomic(&self.dir.join("state.json"), &serde_json::to_vec(&st)?)
    }

    pub fn active(&self) -> Option<String> {
        self.state().active
    }

    fn is_same_profile(a: &str, b: &str) -> bool {
        a.trim() == b.trim()
            || safe_name(a)
                .ok()
                .is_some_and(|sa| safe_name(b).ok().as_deref() == Some(sa.as_str()))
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
        let existed = p.exists();
        let res = (|| -> Result<Profile> {
            std::fs::create_dir_all(&p)?;
            self.store_saves(mods_dir, &p)?;
            crate::write_atomic(
                &p.join("profile.json"),
                &serde_json::to_vec_pretty(&profile)?,
            )?;
            self.set_active(Some(&profile.name))?;
            Ok(profile)
        })();
        if res.is_err() && !existed {
            let _ = std::fs::remove_dir_all(&p);
        }
        res
    }

    fn store_saves(&self, mods_dir: &Path, profile_dir: &Path) -> Result<()> {
        let root = save_root(mods_dir)?;
        let saves = profile_dir.join("saves");
        let tmp = unique_temp_path(profile_dir, "saves-tmp");
        let old = unique_temp_path(profile_dir, "saves-old");
        let stage = (|| -> Result<()> {
            std::fs::create_dir_all(&tmp)?;
            for slot in SLOTS {
                if root.join(slot).is_dir() {
                    copy_dir(&root.join(slot), &tmp.join(slot))?;
                }
            }
            Ok(())
        })();
        if let Err(err) = stage {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(err);
        }
        let had_old = saves.exists();
        if had_old && let Err(err) = std::fs::rename(&saves, &old) {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(err.into());
        }
        if let Err(err) = std::fs::rename(&tmp, &saves) {
            if had_old {
                let _ = std::fs::rename(&old, &saves);
            }
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(err.into());
        }
        if had_old {
            let _ = std::fs::remove_dir_all(&old);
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
        crate::write_atomic(
            &p.join("profile.json"),
            &serde_json::to_vec_pretty(&profile)?,
        )?;
        Ok(())
    }

    /// Switch: stash the current profile, back up, then load the other one's mods and saves.
    pub fn switch(&self, mods_dir: &Path, name: &str) -> Result<Vec<String>> {
        let p = self.path(name)?;
        let profile: Profile = serde_json::from_slice(
            &std::fs::read(p.join("profile.json"))
                .map_err(|_| Error::msg("that profile is gone"))?,
        )?;
        if self
            .active()
            .as_deref()
            .is_some_and(|a| Self::is_same_profile(a, &profile.name))
        {
            return Ok(vec![]);
        }
        self.save_current(mods_dir)?;
        backup_to(
            &self.backups,
            mods_dir,
            &format!("before switching to {}", profile.name),
        )?;
        let root = save_root(mods_dir)?;
        let keep: HashSet<String> = profile.enabled.iter().cloned().collect();
        let off = replace_saves_with_rollback(&root, false, || {
            for slot in SLOTS {
                let from = p.join("saves").join(slot);
                if from.is_dir() {
                    copy_dir(&from, &root.join(slot))?;
                }
            }
            install::enable_only(mods_dir, &keep)
        })?;
        self.set_active(Some(&profile.name))?;
        Ok(off)
    }

    pub fn delete(&self, name: &str) -> Result<()> {
        let p = self.path(name)?;
        if p.exists() {
            std::fs::remove_dir_all(p)?;
        }
        if self
            .active()
            .as_deref()
            .is_some_and(|a| Self::is_same_profile(a, name))
        {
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
    if mod_id.is_empty()
        || mod_id.trim() != mod_id
        || mod_id == "."
        || mod_id == ".."
        || mod_id.starts_with('.')
        || mod_id.ends_with('.')
        || mod_id.contains("..")
        || mod_id.contains(['/', '\\', ':', '\0'])
        || crate::is_windows_reserved_name(mod_id)
    {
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
    crate::luatable::validate_serializable(value)?;
    let p = config_path(mods_dir, mod_id)?;
    crate::write_atomic(&p, crate::luatable::to_source(value).as_bytes())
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
    /// What went wrong, who to blame and what to do about it.
    #[serde(flatten)]
    pub info: crate::crash::CrashInfo,
}

const CRASH_MARKERS: &[&str] = &[
    "Oops! The game crashed",
    "stack traceback",
    "[ERROR]",
    "ERROR -",
];

pub(crate) fn norm_name(s: &str) -> String {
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

pub(crate) fn folder_is_framework(folder: &str) -> bool {
    let b = folder.as_bytes();
    let starts = |prefix: &[u8]| {
        b.len() >= prefix.len()
            && b[..prefix.len()]
                .iter()
                .zip(prefix)
                .all(|(a, p)| a.to_ascii_lowercase() == *p)
    };
    folder.eq_ignore_ascii_case("lovely") || starts(b"smods") || starts(b"steamodded")
}

/// Extract up to 60 lines starting at the latest highest-priority crash marker.
/// Scans with `str::rfind` so a clean log never gets split into a line vector.
fn find_crash_excerpt(text: &str) -> Option<String> {
    let line_start = crash_start(text)?;
    let mut excerpt = String::new();
    for (idx, line) in text[line_start..].lines().take(60).enumerate() {
        if idx > 0 {
            excerpt.push('\n');
        }
        excerpt.push_str(line);
    }
    Some(excerpt)
}

/// Byte offset of the start of the line holding the latest crash marker.
pub(crate) fn crash_start(text: &str) -> Option<usize> {
    // Only count a marker at the start of a log line. Steamodded's stack dump
    // prints locals like `(*temporary) = string: "Oops! The game crashed\`,
    // and starting there skips the real error line and blames the wrong mod.
    let mut last = [None::<usize>; 3];
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len();
        let raw = line.trim_start();
        let clean = crate::crash::strip_log_prefix(raw);
        if clean.starts_with(CRASH_MARKERS[0]) {
            last[0] = Some(start);
        } else if clean.starts_with(CRASH_MARKERS[1]) {
            last[1] = Some(start);
        } else if raw.starts_with(CRASH_MARKERS[2]) || raw.starts_with(CRASH_MARKERS[3]) {
            last[2] = Some(start);
        }
    }
    last[0].or(last[1]).or(last[2])
}

pub(crate) fn extract_suspect_tokens(excerpt: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for line in excerpt.lines() {
        // Steamodded's stack dump: "... at file 'items/joker.lua:12' (from mod with id Cryptid)"
        for part in line.split("(from mod with id ").skip(1) {
            if let Some(id) = part.split([')', ' ']).next() {
                let n = norm_name(id);
                if !n.is_empty() && !matches!(n.as_str(), "lovely" | "steamodded" | "smods") {
                    tokens.push(n);
                }
            }
        }
        // [SMODS Cryptid "items/joker.lua"]:12:
        for part in line.split("[SMODS ").skip(1) {
            if let Some(id) = part.split([' ', '"', ']']).next() {
                let n = norm_name(id);
                if !n.is_empty() && !matches!(n.as_str(), "lovely" | "steamodded" | "smods") {
                    tokens.push(n);
                }
            }
        }
        // .../Mods/Cryptid/items/joker.lua:12: (or lowercase mods/)
        for sep in ["Mods/", "Mods\\", "mods/", "mods\\"] {
            for part in line.split(sep).skip(1) {
                if let Some(f) = part.split(['/', '\\', '"', '\'', ':', ']', ')']).next() {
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

pub(crate) fn resolve_suspects(tokens: &[String], installed: &[InstalledMod]) -> Vec<String> {
    if tokens.is_empty() || installed.is_empty() {
        return Vec::new();
    }
    struct Hit {
        idx: usize,
        framework: bool,
    }
    let mut name_to: HashMap<String, Hit> = HashMap::with_capacity(installed.len() * 2);
    for (idx, m) in installed.iter().enumerate() {
        let id = crate::manifest::find_manifest(&m.path).map(|man| man.id);
        let framework = folder_is_framework(&m.folder)
            || norm_name(&m.folder) == "steamodded"
            || norm_name(&m.folder) == "smods"
            || id.as_deref().is_some_and(|i| {
                let n = norm_name(i);
                n == "steamodded" || n == "smods"
            });
        let mut insert = |key: String| {
            if key.is_empty() {
                return;
            }
            name_to.entry(key).or_insert(Hit { idx, framework });
        };
        insert(norm_name(&m.folder));
        if let Some(id) = id {
            insert(norm_name(&id));
        }
    }
    let mut seen: HashSet<usize> = HashSet::new();
    let mut suspects: Vec<String> = Vec::new();
    for tok in tokens {
        if let Some(hit) = name_to.get(tok)
            && !hit.framework
            && seen.insert(hit.idx)
        {
            suspects.push(installed[hit.idx].folder.clone());
        }
    }
    suspects
}

/// Look at the newest lovely log and report a crash if there is one.
pub fn last_crash(mods_dir: &Path) -> Result<Option<Crash>> {
    let dir = mods_dir.join("lovely").join("log");
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let mut newest: Option<(PathBuf, Option<std::time::SystemTime>, std::ffi::OsString)> = None;
    for e in rd.flatten() {
        let name = e.file_name();
        let is_log = Path::new(&name)
            .extension()
            .and_then(|x| x.to_str())
            .is_some_and(|x| x.eq_ignore_ascii_case("log"));
        if !is_log {
            continue;
        }
        let Ok(ft) = e.file_type() else {
            continue;
        };
        let is_file = if ft.is_symlink() {
            e.path().is_file()
        } else {
            ft.is_file()
        };
        if !is_file {
            continue;
        }
        let modified = e.metadata().and_then(|m| m.modified()).ok();
        let replace = match &newest {
            None => true,
            Some((_, prev_m, prev_name)) => (&modified, &name) > (prev_m, prev_name),
        };
        if replace {
            newest = Some((e.path(), modified, name));
        }
    }
    let Some((log_path, modified, _)) = newest else {
        return Ok(None);
    };
    let bytes = std::fs::read(&log_path)?;
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
    let Some(excerpt) = find_crash_excerpt(&text) else {
        return Ok(None);
    };
    let installed = install::list_installed(mods_dir).unwrap_or_default();
    let info = crate::crash::explain(&text, &installed);
    let suspects = info.culprits.iter().map(|c| c.folder.clone()).collect();
    let time = modified
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Ok(Some(Crash {
        log_file: log_path.to_string_lossy().into_owned(),
        time,
        excerpt,
        suspects,
        info,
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
    use std::io::{Cursor, Write};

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
    fn corrupt_and_malicious_backups_preserve_live_saves_and_dirs_restore_ok() {
        let (tmp, mods) = setup();
        let root = mods.parent().unwrap();
        let bdir = tmp.path().join("backups");
        std::fs::create_dir_all(&bdir).unwrap();

        // Corrupt zip must fail WITHOUT wiping live saves or creating a safety backup
        std::fs::write(bdir.join("1000_corrupt.zip"), b"not a zip").unwrap();
        assert!(restore_from(&bdir, &mods, "1000_corrupt.zip").is_err());
        assert_eq!(
            std::fs::read_to_string(root.join("1/save.jkr")).unwrap(),
            "run one"
        );
        assert_eq!(list_in(&bdir).len(), 1);

        // Zip with unexpected file outside save slots/settings must be rejected
        let mut evil = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut evil);
            let opts = zip::write::SimpleFileOptions::default();
            z.start_file("Mods/evil.lua", opts).unwrap();
            z.write_all(b"pwn").unwrap();
            z.finish().unwrap();
        }
        std::fs::write(bdir.join("1001_evil.zip"), evil.into_inner()).unwrap();
        assert!(restore_from(&bdir, &mods, "1001_evil.zip").is_err());
        assert!(!mods.join("evil.lua").exists());
        assert_eq!(
            std::fs::read_to_string(root.join("1/save.jkr")).unwrap(),
            "run one"
        );

        // Windows drive/ADS-like backup names must be rejected
        assert!(restore_from(&bdir, &mods, "C:foo.zip").is_err());
        assert!(restore_from(&bdir, &mods, "foo.zip:bar").is_err());

        // Zip containing an explicit directory entry `1/` must restore cleanly
        let mut with_dir = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut with_dir);
            let opts = zip::write::SimpleFileOptions::default();
            z.add_directory("1/", opts).unwrap();
            z.start_file("1/save.jkr", opts).unwrap();
            z.write_all(b"restored").unwrap();
            z.finish().unwrap();
        }
        std::fs::write(bdir.join("1002_withdir.zip"), with_dir.into_inner()).unwrap();
        restore_from(&bdir, &mods, "1002_withdir.zip").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("1/save.jkr")).unwrap(),
            "restored"
        );
    }

    #[test]
    fn backup_pruning_keeps_30_newest_on_same_second_collisions() {
        let (tmp, mods) = setup();
        let bdir = tmp.path().join("backups");
        let mut created = Vec::new();
        for i in 1..=35 {
            let label = if i % 2 == 0 {
                format!("apple {i}")
            } else {
                format!("zebra {i}")
            };
            created.push(backup_to(&bdir, &mods, &label).unwrap());
        }
        let kept = list_in(&bdir);
        assert_eq!(kept.len(), KEEP_BACKUPS);
        // Newest (35) must be first; oldest kept must be #6; #1..#5 pruned.
        assert_eq!(kept[0].file, created[34].file);
        assert_eq!(kept[KEEP_BACKUPS - 1].file, created[5].file);
        for old in &created[..5] {
            assert!(
                !bdir.join(&old.file).exists(),
                "old backup {} should have been pruned",
                old.file
            );
        }
    }

    #[test]
    fn backup_and_restore_preserves_nested_slot_subdirs() {
        let (tmp, mods) = setup();
        let root = mods.parent().unwrap();
        let bdir = tmp.path().join("backups");
        std::fs::create_dir_all(root.join("1/nested")).unwrap();
        std::fs::write(root.join("1/nested/data.jkr"), "deep").unwrap();
        let b = backup_to(&bdir, &mods, "nested").unwrap();
        std::fs::remove_dir_all(root.join("1/nested")).unwrap();
        restore_from(&bdir, &mods, &b.file).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("1/nested/data.jkr")).unwrap(),
            "deep"
        );
    }

    #[test]
    fn profiles_handle_reserved_names_self_switch_and_sanitized_delete() {
        let (tmp, mods) = setup();
        let root = mods.parent().unwrap();
        let profiles = Profiles::at(tmp.path().join("profiles"));
        profiles.create(&mods, "CON").unwrap();
        profiles.create(&mods, "_backups").unwrap();
        assert_eq!(profiles.list().len(), 2);

        // Modify live save while `_backups` is active; switching to active profile must be a safe no-op
        std::fs::write(root.join("1/save.jkr"), "in-progress").unwrap();
        assert!(profiles.switch(&mods, "_backups").unwrap().is_empty());
        assert_eq!(
            std::fs::read_to_string(root.join("1/save.jkr")).unwrap(),
            "in-progress"
        );

        // Sanitized name delete clears active
        profiles.create(&mods, "A/B").unwrap();
        assert_eq!(profiles.active().as_deref(), Some("A/B"));
        profiles.delete("A_B").unwrap();
        assert_eq!(profiles.active(), None);
    }

    #[test]
    fn config_validates_mod_id_and_finite_numbers() {
        let (_tmp, mods) = setup();
        let ok = crate::luatable::Lua::Table(vec![crate::luatable::Entry {
            key: Some(crate::luatable::Key::Name("x".into())),
            value: crate::luatable::Lua::Number(1.0),
        }]);
        for bad_id in ["", ".", "..", "a/../b", "C:evil", "CON", ".hidden", "trail."] {
            assert!(
                write_config(&mods, bad_id, &ok).is_err(),
                "should reject {bad_id}"
            );
        }
        write_config(&mods, "author.mod", &ok).unwrap();

        let bad_val = crate::luatable::Lua::Table(vec![crate::luatable::Entry {
            key: Some(crate::luatable::Key::Name("x".into())),
            value: crate::luatable::Lua::Number(f64::NAN),
        }]);
        assert!(write_config(&mods, "author.mod", &bad_val).is_err());
        // Existing config file must remain intact after rejected write
        let raw =
            std::fs::read_to_string(mods.parent().unwrap().join("config/author.mod.jkr")).unwrap();
        assert_eq!(crate::luatable::parse(&raw).unwrap(), ok);
    }

    #[test]
    fn crash_log_ignores_log_dirs_non_utf8_empty_norm_and_versioned_smods() {
        let (_tmp, mods) = setup();
        std::fs::create_dir_all(mods.join("---")).unwrap();
        std::fs::create_dir_all(mods.join("smods-1.0.0-beta")).unwrap();
        std::fs::create_dir_all(mods.join("CryptidMod")).unwrap();
        std::fs::write(
            mods.join("CryptidMod/c.json"),
            r#"{"id":"Cryptid","main_file":"c.lua"}"#,
        )
        .unwrap();
        let log_dir = mods.join("lovely").join("log");
        std::fs::create_dir_all(log_dir.join("dir.log")).unwrap();
        let mut raw = b"INFO - startup\nstack traceback:\n\told recovered warning\n".to_vec();
        raw.extend_from_slice(&[0xff, 0xfe]);
        raw.extend_from_slice(
            b"\nERROR - [G] Oops! The game crashed\n\t[SMODS _ \"src/utils.lua\"]:5\n\t.../Mods/smods-1.0.0-beta/src/a.lua:1\n\t[string \"mods/CryptidMod\"]:9\n",
        );
        std::fs::write(log_dir.join("lovely-2026.LOG"), raw).unwrap();

        let crash = last_crash(&mods).unwrap().unwrap();
        assert!(crash.excerpt.starts_with("ERROR - [G] Oops!"));
        assert_eq!(crash.suspects, vec!["CryptidMod"]);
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
