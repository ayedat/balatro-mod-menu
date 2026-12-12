//! Full setup snapshots (`.bmmbackup` zip archives) for exporting and restoring
//! mods, configs, modpacks, profiles, portable settings, and optional saves.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use serde::{Deserialize, Serialize};

use crate::config::{DEFAULT_BMI_REPO, DEFAULT_INDEX_URL, Settings};
use crate::install::{self, InstalledMod};
use crate::manifest;
use crate::model::{ModEntry, ModIndex, Source, now_unix};
use crate::modpack::Modpack;
use crate::saves::{self, Profile, Profiles};
use crate::{Error, Result};

pub const FORMAT: &str = "balatro-mod-menu/setup-backup@1";

const SLOTS: &[&str] = &["1", "2", "3"];
const MAX_ARCHIVE_ENTRIES: usize = 10_000;
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

/// Directories involved in creating and restoring a setup snapshot.
/// Passing these explicitly makes every operation 100% testable in temp dirs.
#[derive(Clone, Debug)]
pub struct SnapshotDirs {
    pub mods_dir: PathBuf,
    pub modpacks_dir: PathBuf,
    pub profiles_dir: PathBuf,
    pub backups_dir: PathBuf,
}

impl SnapshotDirs {
    pub fn for_app(mods_dir: PathBuf) -> Self {
        let base = crate::config::settings_path();
        Self {
            mods_dir,
            modpacks_dir: crate::modpack::packs_dir(),
            profiles_dir: base.with_file_name("profiles"),
            backups_dir: base.with_file_name("backups"),
        }
    }
}

/// Settings safe to carry across machines (excludes machine-specific `game_dir`
/// and `mods_dir` paths).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PortableSettings {
    pub index_url: String,
    pub bmi_repo: String,
    pub use_thunderstore: bool,
    pub auto_update_mods: bool,
    pub favorites: Vec<String>,
}

impl Default for PortableSettings {
    fn default() -> Self {
        Self {
            index_url: DEFAULT_INDEX_URL.into(),
            bmi_repo: DEFAULT_BMI_REPO.into(),
            use_thunderstore: true,
            auto_update_mods: false,
            favorites: vec![],
        }
    }
}

impl PortableSettings {
    pub fn from_settings(s: &Settings) -> Self {
        Self {
            index_url: s.index_url.clone(),
            bmi_repo: s.bmi_repo.clone(),
            use_thunderstore: s.use_thunderstore,
            auto_update_mods: s.auto_update_mods,
            favorites: s.favorites.clone(),
        }
    }

    /// Merge portable settings onto `existing`, always keeping `existing`'s
    /// machine-specific `game_dir` and `mods_dir`.
    pub fn apply_to(&self, existing: &Settings) -> Settings {
        Settings {
            game_dir: existing.game_dir.clone(),
            mods_dir: existing.mods_dir.clone(),
            index_url: if self.index_url.trim().is_empty() {
                existing.index_url.clone()
            } else {
                self.index_url.clone()
            },
            bmi_repo: if self.bmi_repo.trim().is_empty() {
                existing.bmi_repo.clone()
            } else {
                self.bmi_repo.clone()
            },
            use_thunderstore: self.use_thunderstore,
            auto_update_mods: self.auto_update_mods,
            favorites: self.favorites.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapshotMod {
    pub folder: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapshotManifest {
    pub format: String,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_profile: Option<String>,
    #[serde(default)]
    pub portable_settings: PortableSettings,
    #[serde(default)]
    pub mods: Vec<SnapshotMod>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapshotExportResult {
    pub path: String,
    pub filename: String,
    pub created_at: i64,
    pub size_bytes: u64,
    pub mod_count: usize,
    pub config_count: usize,
    pub modpack_count: usize,
    pub profile_count: usize,
    pub includes_saves: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SnapshotPreview {
    pub created_at: i64,
    pub active_profile: Option<String>,
    pub total_mods: usize,
    pub enabled_mods: usize,
    pub already_installed_mods: usize,
    pub missing_installable_mods: Vec<String>,
    pub unlisted_mods: Vec<String>,
    pub config_count: usize,
    pub modpack_count: usize,
    pub profile_count: usize,
    pub favorites_count: usize,
    pub has_saves: bool,
    pub archive_bytes: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct RestoreOptions {
    pub restore_settings: bool,
    pub restore_configs: bool,
    pub restore_modpacks: bool,
    pub restore_profiles: bool,
    pub restore_enabled_states: bool,
    pub install_missing_mods: bool,
    pub restore_saves: bool,
}

impl Default for RestoreOptions {
    fn default() -> Self {
        Self {
            restore_settings: true,
            restore_configs: true,
            restore_modpacks: true,
            restore_profiles: true,
            restore_enabled_states: true,
            install_missing_mods: true,
            restore_saves: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct RestoreReport {
    pub mods_installed: Vec<String>,
    pub mods_failed: Vec<String>,
    pub states_applied: usize,
    pub configs_restored: usize,
    pub modpacks_restored: usize,
    pub profiles_restored: usize,
    pub saves_restored: bool,
    pub settings_restored: bool,
    pub safety_backup_created: bool,
    pub warnings: Vec<String>,
}

/// Decode a base64-encoded `.bmmbackup` payload (tolerating whitespace/newlines).
pub fn decode_base64(data_b64: &str) -> Result<Vec<u8>> {
    let clean: String = data_b64.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() {
        return Err(Error::msg("backup file is empty"));
    }
    BASE64_STANDARD
        .decode(clean)
        .map_err(|_| Error::msg("could not decode backup file"))
}

/// Default folder to save exported `.bmmbackup` files (Downloads, falling back to Home).
pub fn default_export_dir() -> Result<PathBuf> {
    dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| Error::msg("can't find your downloads folder"))
}

/// Format a Unix timestamp (seconds) as UTC `YYYYMMDD-HHMMSS` without external date crates.
pub fn format_utc_timestamp(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let secs_of_day = unix.rem_euclid(86_400);
    let hour = secs_of_day / 3_600;
    let minute = (secs_of_day % 3_600) / 60;
    let second = secs_of_day % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}

/// Howard Hinnant's civil-from-days conversion (proleptic Gregorian calendar).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32)
}

// ---------------------------------------------------------------------------
// Creating & exporting snapshots
// ---------------------------------------------------------------------------

struct BuildStats {
    created_at: i64,
    mod_count: usize,
    config_count: usize,
    modpack_count: usize,
    profile_count: usize,
    includes_saves: bool,
}

fn snapshot_mod_from_installed(m: &InstalledMod, index: &ModIndex) -> SnapshotMod {
    if let Some(mk) = &m.marker {
        let download_url = index
            .get(&mk.id)
            .map(|e| e.download_url.clone())
            .or_else(|| {
                let raw = mk.id.strip_prefix("url:")?;
                let url = if raw.starts_with("https://") {
                    raw.to_string()
                } else {
                    format!("https://{raw}")
                };
                install::entry_from_url(&url)
                    .ok()
                    .map(|e| e.download_url)
                    .or_else(|| url.starts_with("https://").then_some(url))
            });
        SnapshotMod {
            folder: m.folder.clone(),
            id: Some(mk.id.clone()),
            title: mk.title.clone(),
            version: Some(mk.version.clone()),
            enabled: m.enabled,
            download_url,
            source: Some(mk.source),
        }
    } else {
        let man = manifest::find_manifest(&m.path);
        let title = man
            .as_ref()
            .map(|x| x.name.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(&m.folder)
            .to_string();
        let version = man
            .as_ref()
            .map(|x| x.version.trim())
            .filter(|s| !s.is_empty())
            .map(String::from);
        SnapshotMod {
            folder: m.folder.clone(),
            id: None,
            title,
            version,
            enabled: m.enabled,
            download_url: None,
            source: None,
        }
    }
}

fn collect_files_recursive(
    base: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<()> {
    let Ok(rd) = std::fs::read_dir(base) else {
        return Ok(());
    };
    let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_string();
        if !is_safe_segment(&name) {
            continue;
        }
        let Ok(ft) = e.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if ft.is_dir() {
            collect_files_recursive(&e.path(), &rel, out)?;
        } else if ft.is_file() {
            out.push((rel, e.path()));
        }
    }
    Ok(())
}

fn build_snapshot(
    dirs: &SnapshotDirs,
    settings: &Settings,
    index: &ModIndex,
    include_saves: bool,
) -> Result<(Vec<u8>, BuildStats)> {
    let created_at = now_unix();
    let installed = install::list_installed(&dirs.mods_dir)?;
    let mods: Vec<SnapshotMod> = installed
        .iter()
        .map(|m| snapshot_mod_from_installed(m, index))
        .collect();
    let profiles_store = Profiles::at(dirs.profiles_dir.clone());
    let active_profile = profiles_store.active();

    let manifest = SnapshotManifest {
        format: FORMAT.into(),
        created_at,
        active_profile,
        portable_settings: PortableSettings::from_settings(settings),
        mods,
    };

    let save_root = saves::save_root(&dirs.mods_dir)?;
    let mut config_count = 0usize;
    let mut modpack_count = 0usize;
    let mut profile_count = 0usize;
    let mut wrote_any_save = false;

    let mut buf = Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let mut write_entry = |name: &str, data: &[u8]| -> Result<()> {
            z.start_file(name, opts)?;
            z.write_all(data)?;
            Ok(())
        };

        // 1. snapshot.json
        write_entry("snapshot.json", &serde_json::to_vec_pretty(&manifest)?)?;

        // 2. configs/<filename>.jkr
        let config_dir = save_root.join("config");
        if let Ok(rd) = std::fs::read_dir(&config_dir) {
            let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = e.file_name().to_string_lossy().to_string();
                let Ok(ft) = e.file_type() else { continue };
                if !ft.is_file()
                    || !is_safe_segment(&name)
                    || !name.to_ascii_lowercase().ends_with(".jkr")
                {
                    continue;
                }
                let data = std::fs::read(e.path())?;
                write_entry(&format!("configs/{name}"), &data)?;
                config_count += 1;
            }
        }

        // 3. modpacks/<filename>.json
        if let Ok(rd) = std::fs::read_dir(&dirs.modpacks_dir) {
            let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = e.file_name().to_string_lossy().to_string();
                let Ok(ft) = e.file_type() else { continue };
                if !ft.is_file()
                    || !is_safe_segment(&name)
                    || !name.to_ascii_lowercase().ends_with(".json")
                {
                    continue;
                }
                let data = std::fs::read(e.path())?;
                write_entry(&format!("modpacks/{name}"), &data)?;
                modpack_count += 1;
            }
        }

        // 4. profiles/<name>/profile.json (+ optional saves/)
        if let Ok(rd) = std::fs::read_dir(&dirs.profiles_dir) {
            let mut entries: Vec<_> = rd.filter_map(|e| e.ok()).collect();
            entries.sort_by_key(|e| e.file_name());
            for e in entries {
                let name = e.file_name().to_string_lossy().to_string();
                let Ok(ft) = e.file_type() else { continue };
                if !ft.is_dir()
                    || name == "_backups"
                    || name.starts_with('.')
                    || !is_safe_segment(&name)
                {
                    continue;
                }
                let profile_json = e.path().join("profile.json");
                if !profile_json.is_file() {
                    continue;
                }
                write_entry(
                    &format!("profiles/{name}/profile.json"),
                    &std::fs::read(&profile_json)?,
                )?;
                profile_count += 1;

                if include_saves {
                    for slot in SLOTS {
                        let slot_dir = e.path().join("saves").join(slot);
                        if !slot_dir.is_dir() {
                            continue;
                        }
                        let mut files = Vec::new();
                        collect_files_recursive(&slot_dir, "", &mut files)?;
                        for (rel, path) in files {
                            write_entry(
                                &format!("profiles/{name}/saves/{slot}/{rel}"),
                                &std::fs::read(path)?,
                            )?;
                            wrote_any_save = true;
                        }
                    }
                }
            }
        }

        // 5. Active Balatro saves (if include_saves)
        if include_saves {
            let settings_jkr = save_root.join("settings.jkr");
            if settings_jkr.is_file() {
                write_entry("saves/settings.jkr", &std::fs::read(&settings_jkr)?)?;
                wrote_any_save = true;
            }
            for slot in SLOTS {
                let slot_dir = save_root.join(slot);
                if !slot_dir.is_dir() {
                    continue;
                }
                let mut files = Vec::new();
                collect_files_recursive(&slot_dir, "", &mut files)?;
                for (rel, path) in files {
                    write_entry(&format!("saves/{slot}/{rel}"), &std::fs::read(path)?)?;
                    wrote_any_save = true;
                }
            }
        }

        z.finish()?;
    }

    let bytes = buf.into_inner();
    let stats = BuildStats {
        created_at,
        mod_count: manifest.mods.len(),
        config_count,
        modpack_count,
        profile_count,
        includes_saves: wrote_any_save,
    };
    Ok((bytes, stats))
}

/// Create a `.bmmbackup` zip archive in memory.
pub fn create_snapshot_bytes(
    dirs: &SnapshotDirs,
    settings: &Settings,
    index: &ModIndex,
    include_saves: bool,
) -> Result<Vec<u8>> {
    build_snapshot(dirs, settings, index, include_saves).map(|(bytes, _)| bytes)
}

/// Export a `.bmmbackup` snapshot archive to `dest_dir` with a UTC timestamped filename.
pub fn export_snapshot_to_file(
    dirs: &SnapshotDirs,
    settings: &Settings,
    index: &ModIndex,
    include_saves: bool,
    dest_dir: &Path,
) -> Result<SnapshotExportResult> {
    let (bytes, stats) = build_snapshot(dirs, settings, index, include_saves)?;
    std::fs::create_dir_all(dest_dir)?;
    let ts = format_utc_timestamp(stats.created_at);
    let mut filename = format!("balatro-setup-{ts}.bmmbackup");
    let mut n = 1usize;
    while dest_dir.join(&filename).exists() {
        n += 1;
        filename = format!("balatro-setup-{ts}-{n}.bmmbackup");
    }
    let path = dest_dir.join(&filename);
    std::fs::write(&path, &bytes)?;
    Ok(SnapshotExportResult {
        path: path.to_string_lossy().into_owned(),
        filename,
        created_at: stats.created_at,
        size_bytes: bytes.len() as u64,
        mod_count: stats.mod_count,
        config_count: stats.config_count,
        modpack_count: stats.modpack_count,
        profile_count: stats.profile_count,
        includes_saves: stats.includes_saves,
    })
}

// ---------------------------------------------------------------------------
// Strict validation & archive parsing
// ---------------------------------------------------------------------------

fn is_safe_segment(seg: &str) -> bool {
    if seg.is_empty() || seg == "." || seg == ".." {
        return false;
    }
    if seg.ends_with('.') || seg.ends_with(' ') {
        return false;
    }
    !seg.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0'
            )
    })
}

/// Validate and split a zip entry name into normalized path segments.
/// Rejects path traversal (`..`), absolute paths, drive prefixes, NUL bytes,
/// and invalid filename characters. Backslashes are normalized cleanly to `/`.
fn validate_entry_path(raw: &str, is_dir: bool) -> Result<Vec<String>> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(Error::msg("backup archive contains an invalid entry path"));
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(Error::msg(format!(
            "backup archive contains an unsafe absolute path: {raw}"
        )));
    }
    // Reject Windows drive prefixes (e.g. C:\foo or C:/foo) or colon streams
    if raw.contains(':') {
        return Err(Error::msg(format!(
            "backup archive contains an unsafe path: {raw}"
        )));
    }
    let normalized = raw.replace('\\', "/");
    let trimmed = if is_dir {
        normalized.trim_end_matches('/')
    } else {
        if normalized.ends_with('/') {
            return Err(Error::msg(format!(
                "backup archive contains a malformed file path: {raw}"
            )));
        }
        normalized.as_str()
    };
    if trimmed.is_empty() {
        return Err(Error::msg("backup archive contains an empty entry path"));
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if !is_safe_segment(seg) {
            return Err(Error::msg(format!(
                "backup archive contains an unsafe path: {raw}"
            )));
        }
        parts.push(seg.to_string());
    }
    Ok(parts)
}

fn read_bounded(reader: &mut impl Read, limit: u64, total: &mut u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut data)?;
    if (data.len() as u64) > limit {
        return Err(Error::msg("backup archive entry exceeds size limit"));
    }
    *total = total.saturating_add(data.len() as u64);
    if *total > MAX_TOTAL_BYTES {
        return Err(Error::msg("backup archive uncompressed size exceeds limit"));
    }
    Ok(data)
}

struct ParsedProfile {
    profile_json: Option<Vec<u8>>,
    save_files: Vec<(Vec<String>, Vec<u8>)>,
}

struct ParsedSnapshot {
    manifest: SnapshotManifest,
    configs: Vec<(String, Vec<u8>)>,
    modpacks: Vec<(String, Vec<u8>)>,
    profiles: BTreeMap<String, ParsedProfile>,
    active_saves: Vec<(Vec<String>, Vec<u8>)>,
    archive_bytes: u64,
}

impl ParsedSnapshot {
    fn has_saves(&self) -> bool {
        !self.active_saves.is_empty() || self.profiles.values().any(|p| !p.save_files.is_empty())
    }
}

fn parse_snapshot_archive(bytes: &[u8]) -> Result<ParsedSnapshot> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|_| Error::msg("that file isn't a valid .bmmbackup archive"))?;

    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(Error::msg("backup archive has too many entries"));
    }

    let mut manifest: Option<SnapshotManifest> = None;
    let mut configs: Vec<(String, Vec<u8>)> = Vec::new();
    let mut modpacks: Vec<(String, Vec<u8>)> = Vec::new();
    let mut profiles: BTreeMap<String, ParsedProfile> = BTreeMap::new();
    let mut active_saves: Vec<(Vec<String>, Vec<u8>)> = Vec::new();
    let mut total_uncompressed = 0u64;

    for i in 0..archive.len() {
        let mut f = archive.by_index(i)?;
        let raw_name = f.name()?.to_string();
        let is_dir = f.is_dir() || raw_name.ends_with('/') || raw_name.ends_with('\\');
        let parts = validate_entry_path(&raw_name, is_dir)?;

        // Also enforce zip's own enclosed_name check when not backslash-normalized
        if !raw_name.contains('\\') && f.enclosed_name().is_none() {
            return Err(Error::msg(format!(
                "backup archive contains an unsafe path: {raw_name}"
            )));
        }

        if is_dir {
            // Directory markers are validated above; ensure their top-level root is valid.
            if !matches!(
                parts[0].as_str(),
                "configs" | "modpacks" | "profiles" | "saves"
            ) {
                return Err(Error::msg(format!(
                    "backup archive contains unexpected directory: {raw_name}"
                )));
            }
            continue;
        }

        if f.size() > MAX_ENTRY_BYTES {
            return Err(Error::msg("backup archive entry exceeds size limit"));
        }

        let slices: Vec<&str> = parts.iter().map(String::as_str).collect();
        match slices.as_slice() {
            ["snapshot.json"] => {
                if manifest.is_some() {
                    return Err(Error::msg("backup archive has duplicate snapshot.json"));
                }
                let data = read_bounded(&mut f, MAX_MANIFEST_BYTES, &mut total_uncompressed)?;
                let m: SnapshotManifest = serde_json::from_slice(&data)
                    .map_err(|_| Error::msg("snapshot.json in backup archive is malformed"))?;
                if m.format != FORMAT {
                    return Err(Error::msg(format!(
                        "unsupported setup backup format: {}",
                        m.format
                    )));
                }
                manifest = Some(m);
            }
            ["configs", file] => {
                if !file.to_ascii_lowercase().ends_with(".jkr") {
                    return Err(Error::msg(format!(
                        "backup archive contains non-.jkr config file: {raw_name}"
                    )));
                }
                let data = read_bounded(&mut f, MAX_ENTRY_BYTES, &mut total_uncompressed)?;
                configs.push(((*file).to_string(), data));
            }
            ["modpacks", file] => {
                if !file.to_ascii_lowercase().ends_with(".json") {
                    return Err(Error::msg(format!(
                        "backup archive contains non-.json modpack file: {raw_name}"
                    )));
                }
                let data = read_bounded(&mut f, MAX_ENTRY_BYTES, &mut total_uncompressed)?;
                modpacks.push(((*file).to_string(), data));
            }
            ["profiles", dir_name, "profile.json"] => {
                if *dir_name == "_backups" {
                    return Err(Error::msg("backup archive contains invalid profile name"));
                }
                let data = read_bounded(&mut f, MAX_ENTRY_BYTES, &mut total_uncompressed)?;
                profiles
                    .entry((*dir_name).to_string())
                    .or_insert_with(|| ParsedProfile {
                        profile_json: None,
                        save_files: Vec::new(),
                    })
                    .profile_json = Some(data);
            }
            ["profiles", dir_name, "saves", slot, rest @ ..]
                if *dir_name != "_backups" && SLOTS.contains(slot) && !rest.is_empty() =>
            {
                let data = read_bounded(&mut f, MAX_ENTRY_BYTES, &mut total_uncompressed)?;
                let mut rel = Vec::with_capacity(1 + rest.len());
                rel.push((*slot).to_string());
                rel.extend(rest.iter().map(|s| (*s).to_string()));
                profiles
                    .entry((*dir_name).to_string())
                    .or_insert_with(|| ParsedProfile {
                        profile_json: None,
                        save_files: Vec::new(),
                    })
                    .save_files
                    .push((rel, data));
            }
            ["saves", "settings.jkr"] => {
                let data = read_bounded(&mut f, MAX_ENTRY_BYTES, &mut total_uncompressed)?;
                active_saves.push((vec!["settings.jkr".to_string()], data));
            }
            ["saves", slot, rest @ ..] if SLOTS.contains(slot) && !rest.is_empty() => {
                let data = read_bounded(&mut f, MAX_ENTRY_BYTES, &mut total_uncompressed)?;
                let mut rel = Vec::with_capacity(1 + rest.len());
                rel.push((*slot).to_string());
                rel.extend(rest.iter().map(|s| (*s).to_string()));
                active_saves.push((rel, data));
            }
            _ => {
                return Err(Error::msg(format!(
                    "backup archive contains unexpected entry: {raw_name}"
                )));
            }
        }
    }

    let manifest = manifest
        .ok_or_else(|| Error::msg("this archive isn't a setup backup (missing snapshot.json)"))?;

    Ok(ParsedSnapshot {
        manifest,
        configs,
        modpacks,
        profiles,
        active_saves,
        archive_bytes: bytes.len() as u64,
    })
}

// ---------------------------------------------------------------------------
// Inspecting snapshots
// ---------------------------------------------------------------------------

fn find_matching_installed<'a>(
    sm: &SnapshotMod,
    installed: &'a [InstalledMod],
) -> Option<&'a InstalledMod> {
    if let Some(id) = sm.id.as_deref()
        && let Some(found) = installed.iter().find(|m| m.id() == Some(id))
    {
        return Some(found);
    }
    installed
        .iter()
        .find(|m| m.folder == sm.folder)
        .or_else(|| {
            installed
                .iter()
                .find(|m| m.folder.eq_ignore_ascii_case(&sm.folder))
        })
}

fn resolve_snapshot_mod<'a>(sm: &SnapshotMod, index: &'a ModIndex) -> Option<Cow<'a, ModEntry>> {
    if let Some(id) = sm.id.as_deref() {
        if let Some(entry) = index.get(id) {
            return Some(Cow::Borrowed(entry));
        }
        if let Some(raw_url) = id.strip_prefix("url:") {
            let url = if raw_url.starts_with("https://") {
                raw_url.to_string()
            } else {
                format!("https://{raw_url}")
            };
            if let Ok(entry) = install::entry_from_url(&url) {
                return Some(Cow::Owned(entry));
            }
        }
    }
    if let Some(url) = sm.download_url.as_deref() {
        let url = url.trim();
        if url.starts_with("https://") {
            if let Ok(mut entry) = install::entry_from_url(url) {
                if !sm.title.trim().is_empty() {
                    entry.title = sm.title.clone();
                }
                if let Some(id) = &sm.id {
                    entry.id = id.clone();
                }
                if let Some(src) = sm.source {
                    entry.source = src;
                }
                if is_safe_segment(&sm.folder) {
                    entry.folder_name = Some(sm.folder.clone());
                }
                return Some(Cow::Owned(entry));
            }
            return Some(Cow::Owned(ModEntry {
                id: sm.id.clone().unwrap_or_else(|| format!("url:{url}")),
                source: sm.source.unwrap_or(Source::Url),
                title: if sm.title.trim().is_empty() {
                    sm.folder.clone()
                } else {
                    sm.title.clone()
                },
                version: sm.version.clone().unwrap_or_else(|| "backup".into()),
                download_url: url.to_string(),
                folder_name: is_safe_segment(&sm.folder).then(|| sm.folder.clone()),
                ..Default::default()
            }));
        }
    }
    None
}

/// Inspect a `.bmmbackup` archive without modifying anything on disk.
pub fn inspect_snapshot(
    bytes: &[u8],
    index: &ModIndex,
    installed: &[InstalledMod],
) -> Result<SnapshotPreview> {
    let parsed = parse_snapshot_archive(bytes)?;
    let mut already_installed_mods = 0usize;
    let mut missing_installable_mods = Vec::new();
    let mut unlisted_mods = Vec::new();

    for sm in &parsed.manifest.mods {
        let label = if sm.title.trim().is_empty() {
            sm.folder.clone()
        } else {
            sm.title.clone()
        };
        if find_matching_installed(sm, installed).is_some() {
            already_installed_mods += 1;
        } else if resolve_snapshot_mod(sm, index).is_some() {
            missing_installable_mods.push(label);
        } else {
            unlisted_mods.push(label);
        }
    }

    let profile_count = parsed
        .profiles
        .values()
        .filter(|p| p.profile_json.is_some())
        .count();

    Ok(SnapshotPreview {
        created_at: parsed.manifest.created_at,
        active_profile: parsed.manifest.active_profile.clone(),
        total_mods: parsed.manifest.mods.len(),
        enabled_mods: parsed.manifest.mods.iter().filter(|m| m.enabled).count(),
        already_installed_mods,
        missing_installable_mods,
        unlisted_mods,
        config_count: parsed.configs.len(),
        modpack_count: parsed.modpacks.len(),
        profile_count,
        favorites_count: parsed.manifest.portable_settings.favorites.len(),
        has_saves: parsed.has_saves(),
        archive_bytes: parsed.archive_bytes,
    })
}

// ---------------------------------------------------------------------------
// Restoring snapshots
// ---------------------------------------------------------------------------

fn write_rel_file(root: &Path, segments: &[String], data: &[u8]) -> Result<()> {
    let mut target = root.to_path_buf();
    for seg in segments {
        target.push(seg);
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(target, data)?;
    Ok(())
}

async fn block_on_fs<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| Error::msg(format!("background task failed: {e}")))?
}

/// Parse the archive and write configs, modpacks, and profiles. No network.
fn apply_snapshot_files(
    bytes: Vec<u8>,
    dirs: SnapshotDirs,
    current_settings: Settings,
    options: RestoreOptions,
) -> Result<(ParsedSnapshot, RestoreReport, Settings, bool)> {
    let parsed = parse_snapshot_archive(&bytes)?;
    let mut report = RestoreReport::default();

    // 1. Portable settings (preserve machine-specific game_dir & mods_dir)
    let updated_settings = if options.restore_settings {
        report.settings_restored = true;
        parsed
            .manifest
            .portable_settings
            .apply_to(&current_settings)
    } else {
        current_settings
    };

    // 2. Mod configs (Balatro/config/*.jkr)
    if options.restore_configs && !parsed.configs.is_empty() {
        let save_root = saves::save_root(&dirs.mods_dir)?;
        let config_dir = save_root.join("config");
        std::fs::create_dir_all(&config_dir)?;
        for (filename, data) in &parsed.configs {
            std::fs::write(config_dir.join(filename), data)?;
            report.configs_restored += 1;
        }
    }

    // 3. Saved modpacks
    if options.restore_modpacks && !parsed.modpacks.is_empty() {
        std::fs::create_dir_all(&dirs.modpacks_dir)?;
        for (filename, data) in &parsed.modpacks {
            if serde_json::from_slice::<Modpack>(data).is_err() {
                report.warnings.push(format!(
                    "skipped invalid modpack file '{filename}' in backup"
                ));
                continue;
            }
            std::fs::write(dirs.modpacks_dir.join(filename), data)?;
            report.modpacks_restored += 1;
        }
    }

    // 4. Profiles (and per-profile saves if restore_saves is enabled)
    let mut restored_profile_saves = false;
    if options.restore_profiles && !parsed.profiles.is_empty() {
        std::fs::create_dir_all(&dirs.profiles_dir)?;
        let mut restored_profile_names: HashSet<String> = HashSet::new();
        for (dir_name, prof) in &parsed.profiles {
            let Some(json_bytes) = &prof.profile_json else {
                report.warnings.push(format!(
                    "skipped incomplete profile '{dir_name}' (missing profile.json)"
                ));
                continue;
            };
            let parsed_profile: Profile = match serde_json::from_slice(json_bytes) {
                Ok(p) => p,
                Err(_) => {
                    report
                        .warnings
                        .push(format!("skipped malformed profile '{dir_name}' in backup"));
                    continue;
                }
            };
            let profile_dir = dirs.profiles_dir.join(dir_name);
            std::fs::create_dir_all(&profile_dir)?;
            std::fs::write(profile_dir.join("profile.json"), json_bytes)?;
            restored_profile_names.insert(parsed_profile.name);
            report.profiles_restored += 1;

            if options.restore_saves && !prof.save_files.is_empty() {
                let saves_dir = profile_dir.join("saves");
                if saves_dir.exists() {
                    std::fs::remove_dir_all(&saves_dir)?;
                }
                for (rel, data) in &prof.save_files {
                    write_rel_file(&saves_dir, rel, data)?;
                }
                restored_profile_saves = true;
            }
        }

        if let Some(active) = &parsed.manifest.active_profile
            && restored_profile_names.contains(active)
        {
            let state_json = serde_json::json!({ "active": active });
            std::fs::write(
                dirs.profiles_dir.join("state.json"),
                serde_json::to_vec(&state_json)?,
            )?;
        }
    }

    Ok((parsed, report, updated_settings, restored_profile_saves))
}

/// Enabled states and live save slots. No network.
fn finish_snapshot_restore(
    parsed: &ParsedSnapshot,
    dirs: &SnapshotDirs,
    options: &RestoreOptions,
    mut report: RestoreReport,
    restored_profile_saves: bool,
) -> Result<RestoreReport> {
    if options.restore_enabled_states && !parsed.manifest.mods.is_empty() {
        let installed = install::list_installed(&dirs.mods_dir)?;
        for sm in &parsed.manifest.mods {
            let Some(inst) = find_matching_installed(sm, &installed) else {
                continue;
            };
            if inst.enabled != sm.enabled {
                match install::set_enabled(&dirs.mods_dir, &inst.folder, sm.enabled) {
                    Ok(()) => report.states_applied += 1,
                    Err(e) => report.warnings.push(format!(
                        "couldn't update enabled state for '{}': {e}",
                        inst.folder
                    )),
                }
            } else {
                report.states_applied += 1;
            }
        }
    }

    if options.restore_saves && !parsed.active_saves.is_empty() {
        saves::backup_to(
            &dirs.backups_dir,
            &dirs.mods_dir,
            "before restoring setup backup",
        )?;
        report.safety_backup_created = true;

        let save_root = saves::save_root(&dirs.mods_dir)?;
        for slot in SLOTS {
            let slot_dir = save_root.join(slot);
            if slot_dir.exists() {
                std::fs::remove_dir_all(&slot_dir)?;
            }
        }
        for (rel, data) in &parsed.active_saves {
            write_rel_file(&save_root, rel, data)?;
        }
        report.saves_restored = true;
    } else if restored_profile_saves {
        report.saves_restored = true;
    }

    Ok(report)
}

/// Restore selected items from a `.bmmbackup` archive.
/// Returns the detailed report plus the updated `Settings` (preserving existing
/// machine-specific `game_dir` and `mods_dir`).
/// Blocking filesystem work runs on the blocking pool; downloads stay async.
pub async fn restore_snapshot(
    client: &reqwest::Client,
    bytes: &[u8],
    dirs: &SnapshotDirs,
    index: &ModIndex,
    current_settings: &Settings,
    options: &RestoreOptions,
) -> Result<(RestoreReport, Settings)> {
    let bytes = bytes.to_vec();
    let dirs_files = dirs.clone();
    let settings_in = current_settings.clone();
    let options_files = options.clone();
    let (parsed, mut report, updated_settings, restored_profile_saves) =
        block_on_fs(move || apply_snapshot_files(bytes, dirs_files, settings_in, options_files))
            .await?;

    if options.install_missing_mods && !parsed.manifest.mods.is_empty() {
        let mods_dir = dirs.mods_dir.clone();
        block_on_fs(move || {
            std::fs::create_dir_all(&mods_dir)?;
            Ok(())
        })
        .await?;
        for sm in &parsed.manifest.mods {
            let mods_dir = dirs.mods_dir.clone();
            let installed = block_on_fs(move || install::list_installed(&mods_dir)).await?;
            if find_matching_installed(sm, &installed).is_some() {
                continue;
            }
            let label = if sm.title.trim().is_empty() {
                sm.folder.clone()
            } else {
                sm.title.clone()
            };
            let Some(entry) = resolve_snapshot_mod(sm, index) else {
                report.warnings.push(format!(
                    "skipped unlisted mod '{label}' (not in mod index; install manually)"
                ));
                continue;
            };
            match install::install_with_deps(client, &dirs.mods_dir, index, &entry).await {
                Ok(ir) => {
                    for title in ir.installed {
                        if !report.mods_installed.contains(&title) {
                            report.mods_installed.push(title);
                        }
                    }
                    for missing in ir.missing {
                        report
                            .warnings
                            .push(format!("missing dependency '{missing}' for '{label}'"));
                    }
                }
                Err(e) => {
                    report.mods_failed.push(label.clone());
                    report
                        .warnings
                        .push(format!("couldn't install '{label}': {e}"));
                }
            }
        }
    }

    let dirs_tail = dirs.clone();
    let options_tail = options.clone();
    let report = block_on_fs(move || {
        finish_snapshot_restore(
            &parsed,
            &dirs_tail,
            &options_tail,
            report,
            restored_profile_saves,
        )
    })
    .await?;

    Ok((report, updated_settings))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::Marker;
    use crate::modpack::{self, PackMod};

    struct TestEnv {
        _tmp: tempfile::TempDir,
        dirs: SnapshotDirs,
        save_root: PathBuf,
    }

    impl TestEnv {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let save_root = tmp.path().join("Balatro");
            let mods_dir = save_root.join("Mods");
            std::fs::create_dir_all(&mods_dir).unwrap();
            let dirs = SnapshotDirs {
                mods_dir,
                modpacks_dir: tmp.path().join("modpacks"),
                profiles_dir: tmp.path().join("profiles"),
                backups_dir: tmp.path().join("backups"),
            };
            Self {
                _tmp: tmp,
                dirs,
                save_root,
            }
        }
    }

    fn sample_index() -> ModIndex {
        ModIndex {
            generated_at: 100,
            mods: vec![
                ModEntry {
                    id: "bmi:MathIsFun@Cryptid".into(),
                    source: Source::Bmi,
                    title: "Cryptid".into(),
                    version: "0.5.0".into(),
                    download_url: "https://github.com/MathIsFun0/Cryptid/archive/HEAD.zip".into(),
                    folder_name: Some("Cryptid".into()),
                    ..Default::default()
                },
                ModEntry {
                    id: "ts:Owner-Handy".into(),
                    source: Source::Thunderstore,
                    title: "Handy".into(),
                    version: "1.2.3".into(),
                    download_url: "https://thunderstore.io/package/download/Owner/Handy/1.2.3/"
                        .into(),
                    folder_name: Some("Handy".into()),
                    ..Default::default()
                },
            ],
        }
    }

    fn populate_setup(env: &TestEnv) -> Settings {
        // Indexed enabled mod
        let cryptid_dir = env.dirs.mods_dir.join("Cryptid");
        std::fs::create_dir_all(&cryptid_dir).unwrap();
        std::fs::write(
            cryptid_dir.join(install::MARKER),
            serde_json::to_vec(&Marker {
                id: "bmi:MathIsFun@Cryptid".into(),
                title: "Cryptid".into(),
                version: "0.5.0".into(),
                source: Source::Bmi,
                installed_at: 50,
            })
            .unwrap(),
        )
        .unwrap();

        // Indexed disabled mod
        let handy_dir = env.dirs.mods_dir.join("Handy");
        std::fs::create_dir_all(&handy_dir).unwrap();
        std::fs::write(
            handy_dir.join(install::MARKER),
            serde_json::to_vec(&Marker {
                id: "ts:Owner-Handy".into(),
                title: "Handy".into(),
                version: "1.2.3".into(),
                source: Source::Thunderstore,
                installed_at: 60,
            })
            .unwrap(),
        )
        .unwrap();
        install::set_enabled(&env.dirs.mods_dir, "Handy", false).unwrap();

        // Hand-installed mod (no marker, has manifest)
        let custom_dir = env.dirs.mods_dir.join("MyCustomMod");
        std::fs::create_dir_all(&custom_dir).unwrap();
        std::fs::write(
            custom_dir.join("mod.json"),
            r#"{"id":"MyCustom","name":"My Custom Mod","version":"0.1.0","main_file":"main.lua"}"#,
        )
        .unwrap();

        // Mod config .jkr (with arbitrary bytes to check lossless round-trip)
        let cfg_dir = env.save_root.join("config");
        std::fs::create_dir_all(&cfg_dir).unwrap();
        std::fs::write(
            cfg_dir.join("Cryptid.jkr"),
            b"return {[\"chaos\"] = true}\n",
        )
        .unwrap();

        // Modpacks
        let pack = Modpack::new(
            "Chill Run",
            vec![PackMod {
                id: "bmi:MathIsFun@Cryptid".into(),
                title: "Cryptid".into(),
                version: Some("0.5.0".into()),
            }],
        );
        modpack::save_in(&env.dirs.modpacks_dir, &pack).unwrap();

        // Saves
        std::fs::create_dir_all(env.save_root.join("1")).unwrap();
        std::fs::write(env.save_root.join("1/profile.jkr"), b"slot1-data").unwrap();
        std::fs::write(env.save_root.join("settings.jkr"), b"game-settings-bytes").unwrap();

        // Profiles
        let profiles = Profiles::at(env.dirs.profiles_dir.clone());
        profiles.create(&env.dirs.mods_dir, "main").unwrap();

        Settings {
            game_dir: Some(PathBuf::from("C:/OldPC/Steam/Balatro")),
            mods_dir: Some(PathBuf::from("C:/OldPC/Balatro/Mods")),
            index_url: "https://example.com/index.json".into(),
            bmi_repo: "custom/bmi".into(),
            use_thunderstore: false,
            auto_update_mods: true,
            favorites: vec!["bmi:MathIsFun@Cryptid".into(), "ts:Owner-Handy".into()],
        }
    }

    fn make_raw_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in entries {
                z.start_file(*name, opts).unwrap();
                z.write_all(body).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn utc_timestamp_formatting() {
        assert_eq!(format_utc_timestamp(0), "19700101-000000");
        assert_eq!(format_utc_timestamp(1_709_251_199), "20240229-235959");
        assert_eq!(format_utc_timestamp(1_709_251_200), "20240301-000000");
        assert_eq!(format_utc_timestamp(1_735_689_599), "20241231-235959");
        assert_eq!(format_utc_timestamp(1_735_689_600), "20250101-000000");
        // 2000 was a leap year (divisible by 400)
        assert_eq!(format_utc_timestamp(951_782_400), "20000229-000000");
    }

    #[tokio::test]
    async fn full_round_trip_with_and_without_saves() {
        let src = TestEnv::new();
        let index = sample_index();
        let src_settings = populate_setup(&src);

        // Export WITH saves to file
        let export_dir = src._tmp.path().join("downloads");
        let export_res =
            export_snapshot_to_file(&src.dirs, &src_settings, &index, true, &export_dir).unwrap();
        assert!(export_res.filename.starts_with("balatro-setup-"));
        assert!(export_res.filename.ends_with(".bmmbackup"));
        assert_eq!(export_res.mod_count, 3);
        assert_eq!(export_res.config_count, 1);
        assert_eq!(export_res.modpack_count, 1);
        assert_eq!(export_res.profile_count, 1);
        assert!(export_res.includes_saves);

        let bytes = std::fs::read(&export_res.path).unwrap();
        assert_eq!(bytes.len() as u64, export_res.size_bytes);

        // Inspect on an empty target machine (nothing installed)
        let preview_empty = inspect_snapshot(&bytes, &index, &[]).unwrap();
        assert_eq!(preview_empty.total_mods, 3);
        assert_eq!(preview_empty.enabled_mods, 2);
        assert_eq!(preview_empty.already_installed_mods, 0);
        assert_eq!(
            preview_empty.missing_installable_mods,
            vec!["Cryptid", "Handy"]
        );
        assert_eq!(preview_empty.unlisted_mods, vec!["My Custom Mod"]);
        assert_eq!(preview_empty.config_count, 1);
        assert_eq!(preview_empty.modpack_count, 1);
        assert_eq!(preview_empty.profile_count, 1);
        assert_eq!(preview_empty.favorites_count, 2);
        assert_eq!(preview_empty.active_profile.as_deref(), Some("main"));
        assert!(preview_empty.has_saves);

        // Restore into a destination environment that already has the mods (with inverted enabled states)
        // and existing saves that must be safety-backed-up first.
        let dst = TestEnv::new();
        std::fs::create_dir_all(dst.dirs.mods_dir.join("Cryptid")).unwrap();
        install::set_enabled(&dst.dirs.mods_dir, "Cryptid", false).unwrap();
        std::fs::create_dir_all(dst.dirs.mods_dir.join("Handy")).unwrap();
        std::fs::create_dir_all(dst.save_root.join("1")).unwrap();
        std::fs::write(dst.save_root.join("1/profile.jkr"), b"old-dst-save").unwrap();
        std::fs::create_dir_all(dst.save_root.join("2")).unwrap();
        std::fs::write(dst.save_root.join("2/extra.jkr"), b"stale-slot2").unwrap();

        let dst_settings = Settings {
            game_dir: Some(PathBuf::from("/home/deck/Steam/Balatro")),
            mods_dir: Some(PathBuf::from("/home/deck/Balatro/Mods")),
            ..Default::default()
        };

        let opts = RestoreOptions {
            install_missing_mods: false,
            ..Default::default()
        };
        let client = crate::http_client();
        let (report, updated_settings) =
            restore_snapshot(&client, &bytes, &dst.dirs, &index, &dst_settings, &opts)
                .await
                .unwrap();

        assert!(report.settings_restored);
        assert_eq!(report.configs_restored, 1);
        assert_eq!(report.modpacks_restored, 1);
        assert_eq!(report.profiles_restored, 1);
        assert_eq!(report.states_applied, 2);
        assert!(report.saves_restored);
        assert!(report.safety_backup_created);

        // Machine-specific paths MUST be preserved, portable settings restored
        assert_eq!(
            updated_settings.game_dir,
            Some(PathBuf::from("/home/deck/Steam/Balatro"))
        );
        assert_eq!(
            updated_settings.mods_dir,
            Some(PathBuf::from("/home/deck/Balatro/Mods"))
        );
        assert_eq!(updated_settings.favorites, src_settings.favorites);
        assert!(!updated_settings.use_thunderstore);
        assert!(updated_settings.auto_update_mods);
        assert_eq!(updated_settings.index_url, src_settings.index_url);
        assert_eq!(updated_settings.bmi_repo, src_settings.bmi_repo);

        // Configs restored losslessly
        assert_eq!(
            std::fs::read(dst.save_root.join("config/Cryptid.jkr")).unwrap(),
            b"return {[\"chaos\"] = true}\n"
        );

        // Modpacks restored
        let restored_packs = modpack::list_in(&dst.dirs.modpacks_dir);
        assert_eq!(restored_packs.len(), 1);
        assert_eq!(restored_packs[0].name, "Chill Run");

        // Profiles & active profile restored
        let dst_profiles = Profiles::at(dst.dirs.profiles_dir.clone());
        assert_eq!(dst_profiles.list().len(), 1);
        assert_eq!(dst_profiles.active().as_deref(), Some("main"));
        assert_eq!(
            std::fs::read(dst.dirs.profiles_dir.join("main/saves/1/profile.jkr")).unwrap(),
            b"slot1-data"
        );

        // Enabled states applied
        let dst_installed = install::list_installed(&dst.dirs.mods_dir).unwrap();
        let cryptid = dst_installed
            .iter()
            .find(|m| m.folder == "Cryptid")
            .unwrap();
        let handy = dst_installed.iter().find(|m| m.folder == "Handy").unwrap();
        assert!(cryptid.enabled);
        assert!(!handy.enabled);

        // Active saves restored and stale slot 2 cleared
        assert_eq!(
            std::fs::read(dst.save_root.join("1/profile.jkr")).unwrap(),
            b"slot1-data"
        );
        assert_eq!(
            std::fs::read(dst.save_root.join("settings.jkr")).unwrap(),
            b"game-settings-bytes"
        );
        assert!(!dst.save_root.join("2").exists());

        // Safety backup was written into backups_dir before overwriting saves
        let safety_files: Vec<_> = std::fs::read_dir(&dst.dirs.backups_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".zip"))
            .collect();
        assert_eq!(safety_files.len(), 1);

        // Export WITHOUT saves
        let bytes_no_saves =
            create_snapshot_bytes(&src.dirs, &src_settings, &index, false).unwrap();
        let preview_no_saves = inspect_snapshot(&bytes_no_saves, &index, &[]).unwrap();
        assert!(!preview_no_saves.has_saves);
        assert_eq!(preview_no_saves.config_count, 1);
        assert_eq!(preview_no_saves.profile_count, 1);
    }

    #[tokio::test]
    async fn selective_restore_only_touches_chosen_items() {
        let src = TestEnv::new();
        let index = sample_index();
        let src_settings = populate_setup(&src);
        let bytes = create_snapshot_bytes(&src.dirs, &src_settings, &index, true).unwrap();

        let dst = TestEnv::new();
        std::fs::create_dir_all(dst.save_root.join("1")).unwrap();
        std::fs::write(dst.save_root.join("1/profile.jkr"), b"keep-my-save").unwrap();
        let dst_settings = Settings {
            game_dir: Some(PathBuf::from("/local/game")),
            mods_dir: Some(PathBuf::from("/local/mods")),
            favorites: vec!["local:fav".into()],
            ..Default::default()
        };

        // Configs-only restore
        let configs_only = RestoreOptions {
            restore_settings: false,
            restore_configs: true,
            restore_modpacks: false,
            restore_profiles: false,
            restore_enabled_states: false,
            install_missing_mods: false,
            restore_saves: false,
        };
        let client = crate::http_client();
        let (report, updated) = restore_snapshot(
            &client,
            &bytes,
            &dst.dirs,
            &index,
            &dst_settings,
            &configs_only,
        )
        .await
        .unwrap();

        assert_eq!(report.configs_restored, 1);
        assert!(!report.settings_restored);
        assert_eq!(report.modpacks_restored, 0);
        assert_eq!(report.profiles_restored, 0);
        assert!(!report.saves_restored);
        assert!(!report.safety_backup_created);
        assert_eq!(updated.favorites, vec!["local:fav"]);
        assert!(dst.save_root.join("config/Cryptid.jkr").is_file());
        assert!(!dst.dirs.modpacks_dir.exists());
        assert!(!dst.dirs.profiles_dir.exists());
        assert_eq!(
            std::fs::read(dst.save_root.join("1/profile.jkr")).unwrap(),
            b"keep-my-save"
        );
    }

    #[tokio::test]
    async fn rejects_zip_slip_and_traversal_archives() {
        let valid_manifest = serde_json::to_vec(&SnapshotManifest {
            format: FORMAT.into(),
            created_at: 100,
            active_profile: None,
            portable_settings: PortableSettings::default(),
            mods: vec![],
        })
        .unwrap();

        let bad_paths = [
            "../evil.jkr",
            "configs/../../evil.jkr",
            "..\\evil.jkr",
            "configs\\..\\..\\evil.jkr",
            "/etc/passwd",
            "\\Windows\\System32\\cmd.exe",
            "C:\\evil.jkr",
            "C:/evil.jkr",
            "configs/sub/nested.jkr",
            "unexpected.exe",
        ];

        let index = ModIndex::default();
        let client = crate::http_client();

        for bad in bad_paths {
            let zip_bytes =
                make_raw_zip(&[("snapshot.json", &valid_manifest), (bad, b"malicious")]);
            assert!(
                inspect_snapshot(&zip_bytes, &index, &[]).is_err(),
                "inspect should reject unsafe path: {bad}"
            );

            let dst = TestEnv::new();
            assert!(
                restore_snapshot(
                    &client,
                    &zip_bytes,
                    &dst.dirs,
                    &index,
                    &Settings::default(),
                    &RestoreOptions::default()
                )
                .await
                .is_err(),
                "restore should reject unsafe path: {bad}"
            );
            assert!(!dst._tmp.path().join("evil.jkr").exists());
        }

        // Valid Windows-style backslash path inside allowed folder should normalize cleanly
        let ok_backslash = make_raw_zip(&[
            ("snapshot.json", &valid_manifest),
            ("configs\\Cryptid.jkr", b"return {}"),
        ]);
        let preview = inspect_snapshot(&ok_backslash, &index, &[]).unwrap();
        assert_eq!(preview.config_count, 1);
    }

    #[test]
    fn rejects_corrupt_or_non_snapshot_archives() {
        let index = ModIndex::default();
        // Not a zip at all
        assert!(inspect_snapshot(b"not a zip file", &index, &[]).is_err());

        // Valid zip without snapshot.json
        let no_manifest = make_raw_zip(&[("configs/a.jkr", b"return {}")]);
        assert!(inspect_snapshot(&no_manifest, &index, &[]).is_err());

        // Wrong format string
        let wrong_format = make_raw_zip(&[(
            "snapshot.json",
            br#"{"format":"something-else@9","created_at":1,"mods":[]}"#,
        )]);
        assert!(inspect_snapshot(&wrong_format, &index, &[]).is_err());

        // Invalid base64
        assert!(decode_base64("!!!not-base64!!!").is_err());
        assert!(decode_base64("   ").is_err());
    }
}
