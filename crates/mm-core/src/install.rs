//! Installing, listing, toggling and removing mods in the Mods folder.
//!
//! Each mod we install gets a small `.mm.json` marker so we know where it came
//! from and which version it is. Mods the user dropped in by hand show up too,
//! just without that info. Disabling uses Steamodded's own `.lovelyignore`
//! file, so it matches what the in-game mod menu does.

use std::collections::HashSet;
use std::io::{Cursor, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::manifest;
use crate::model::{ModEntry, ModIndex, Source, now_unix};
use crate::{Error, Result};

pub const MARKER: &str = ".mm.json";
pub const IGNORE: &str = ".lovelyignore";
/// Folders in Mods that aren't mods.
const NOT_MODS: &[&str] = &["lovely", ".mm-tmp"];
const MAX_ZIP_ENTRIES: usize = 20_000;
const MAX_ZIP_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Marker {
    pub id: String,
    pub title: String,
    pub version: String,
    pub source: Source,
    pub installed_at: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct InstalledMod {
    pub folder: String,
    pub path: PathBuf,
    pub enabled: bool,
    /// Set when this app installed it.
    pub marker: Option<Marker>,
}

impl InstalledMod {
    pub fn id(&self) -> Option<&str> {
        self.marker.as_ref().map(|m| m.id.as_str())
    }
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Validate a mod folder name and resolve it as a direct child of `mods_dir`.
fn validate_mod_folder(mods_dir: &Path, folder: &str) -> Result<PathBuf> {
    let mut comps = Path::new(folder).components();
    let single_normal = matches!(
        (comps.next(), comps.next()),
        (Some(Component::Normal(_)), None)
    );
    let ok = !folder.is_empty()
        && single_normal
        && !folder.contains(['/', '\\', ':', '\0'])
        && !folder.starts_with('.')
        && !NOT_MODS.contains(&folder.to_ascii_lowercase().as_str())
        && !is_windows_reserved(folder);
    if !ok {
        return Err(Error::msg(format!("{folder} isn't a mod folder")));
    }
    let p = mods_dir.join(folder);
    if p.parent() == Some(mods_dir) {
        Ok(p)
    } else {
        Err(Error::msg(format!("{folder} isn't a mod folder")))
    }
}

/// Folder name to install a mod into.
pub fn folder_name_for(m: &ModEntry) -> String {
    let raw = m.folder_name.clone().unwrap_or_else(|| m.title.clone());
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let clean = clean
        .trim_matches(|c: char| c.is_whitespace() || c == '.')
        .to_string();
    if clean.is_empty() {
        "mod".into()
    } else if NOT_MODS.contains(&clean.to_ascii_lowercase().as_str())
        || is_windows_reserved(&clean)
    {
        format!("{clean}_mod")
    } else {
        clean
    }
}

pub async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let r = client.get(url).send().await?.error_for_status()?;
    Ok(r.bytes().await?.to_vec())
}

/// Validate a raw zip entry path across Unix and Windows rules, returning a
/// safe relative path or `None` if the entry should be skipped.
fn safe_zip_path(raw: &str) -> Option<PathBuf> {
    if raw.is_empty()
        || raw.contains('\0')
        || raw.starts_with('/')
        || raw.starts_with('\\')
    {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    let mut rel = PathBuf::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg == "__MACOSX" || seg.contains(':') {
            return None;
        }
        rel.push(seg);
    }
    if rel.as_os_str().is_empty() {
        return None;
    }
    if !rel.components().all(|c| matches!(c, Component::Normal(_))) {
        return None;
    }
    Some(rel)
}

/// Unpack a zip safely into `dest` (no paths escaping it, no symlinks, bounded size).
fn extract_zip(bytes: &[u8], dest: &Path) -> Result<()> {
    extract_zip_with_limits(
        bytes,
        dest,
        MAX_ZIP_ENTRIES,
        MAX_ZIP_FILE_BYTES,
        MAX_ZIP_TOTAL_BYTES,
    )
}

fn extract_zip_with_limits(
    bytes: &[u8],
    dest: &Path,
    max_entries: usize,
    max_file_bytes: u64,
    max_total_bytes: u64,
) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    if zip.len() > max_entries {
        return Err(Error::msg("archive has too many files"));
    }
    let mut total_written: u64 = 0;
    for i in 0..zip.len() {
        let f = zip.by_index(i)?;
        if f.is_symlink() || f.unix_mode().is_some_and(|m| (m & 0o170000) == 0o120000) {
            continue;
        }
        let Ok(name) = f.name() else {
            continue;
        };
        let Some(rel) = safe_zip_path(&name) else {
            continue;
        };
        let out = dest.join(&rel);
        if !out.starts_with(dest) {
            continue;
        }
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if f.size() > max_file_bytes {
                return Err(Error::msg("archive contains an oversized file"));
            }
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let remaining = max_total_bytes.saturating_sub(total_written);
            let limit = max_file_bytes.min(remaining);
            let mut file = std::fs::File::create(&out)?;
            let written = std::io::copy(&mut f.take(limit.saturating_add(1)), &mut file)?;
            if written > limit {
                return Err(Error::msg("archive is too large"));
            }
            total_written = total_written
                .checked_add(written)
                .ok_or_else(|| Error::msg("archive is too large"))?;
        }
    }
    Ok(())
}

/// Github "download zip" archives wrap everything in one folder (`repo-main/`).
/// Walk down through single wrapper folders to the real mod root.
fn mod_root(dir: &Path) -> Result<PathBuf> {
    let mut cur = dir.to_path_buf();
    loop {
        let entries: Vec<_> = std::fs::read_dir(&cur)?
            .filter_map(|e| e.ok())
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        if entries.len() == 1 && entries[0].path().is_dir() {
            let name = entries[0].file_name().to_string_lossy().to_ascii_lowercase();
            // A lovely-only mod legitimately has `lovely/*.toml` as its sole entry.
            if name == "lovely" {
                return Ok(cur);
            }
            cur = entries[0].path();
        } else {
            return Ok(cur);
        }
    }
}

/// Install a downloaded zip as `mods_dir/<folder>`, replacing what's there.
/// Keeps the enabled/disabled state of an existing install and rolls back if
/// swapping the new version into place fails.
pub fn install_zip(
    mods_dir: &Path,
    folder: &str,
    bytes: &[u8],
    marker: &Marker,
) -> Result<PathBuf> {
    let target = validate_mod_folder(mods_dir, folder)?;
    std::fs::create_dir_all(mods_dir)?;
    let tmp_root = mods_dir.join(".mm-tmp");
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tag = format!("{}-{}-{}", now_unix(), std::process::id(), seq);
    let tmp = tmp_root.join(&tag);
    let backup = tmp_root.join(format!("{tag}-bak"));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    std::fs::create_dir_all(&tmp)?;
    let result = (|| {
        extract_zip(bytes, &tmp)?;
        let root = mod_root(&tmp)?;
        if std::fs::read_dir(&root)?.next().is_none() {
            return Err(Error::msg("the download was empty"));
        }
        let was_disabled = target.join(IGNORE).exists();
        // Stage metadata inside the new folder before swapping it into place.
        std::fs::write(root.join(MARKER), serde_json::to_vec_pretty(marker)?)?;
        if was_disabled {
            std::fs::write(root.join(IGNORE), b"")?;
        }
        let moved_old = if target.exists() {
            std::fs::rename(&target, &backup)?;
            true
        } else {
            false
        };
        if let Err(e) = std::fs::rename(&root, &target) {
            if moved_old {
                let _ = std::fs::rename(&backup, &target);
            }
            return Err(e.into());
        }
        Ok(target)
    })();
    if tmp.exists() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
    if backup.exists() {
        let _ = std::fs::remove_dir_all(&backup);
    }
    // Remove `.mm-tmp` only if empty so concurrent installs aren't disturbed.
    let _ = std::fs::remove_dir(&tmp_root);
    result
}

/// Download and install one mod.
pub async fn install_mod(
    client: &reqwest::Client,
    mods_dir: &Path,
    m: &ModEntry,
) -> Result<PathBuf> {
    let bytes = download(client, &m.download_url).await?;
    let marker = Marker {
        id: m.id.clone(),
        title: m.title.clone(),
        version: m.version.clone(),
        source: m.source,
        installed_at: now_unix(),
    };
    let folder = existing_folder(mods_dir, &m.id).unwrap_or_else(|| folder_name_for(m));
    let mods_dir = mods_dir.to_path_buf();
    tokio::task::spawn_blocking(move || install_zip(&mods_dir, &folder, &bytes, &marker))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

/// If this mod id is already installed, its folder (so updates land in place).
fn existing_folder(mods_dir: &Path, id: &str) -> Option<String> {
    list_installed(mods_dir)
        .ok()?
        .into_iter()
        .find(|m| m.id() == Some(id))
        .map(|m| m.folder)
}

pub fn list_installed(mods_dir: &Path) -> Result<Vec<InstalledMod>> {
    if !mods_dir.exists() {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(mods_dir)? {
        let e = e?;
        let folder = e.file_name().to_string_lossy().to_string();
        if !e.path().is_dir()
            || folder.starts_with('.')
            || NOT_MODS.contains(&folder.to_ascii_lowercase().as_str())
        {
            continue;
        }
        let marker = std::fs::read(e.path().join(MARKER))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        out.push(InstalledMod {
            enabled: !e.path().join(IGNORE).exists(),
            path: e.path(),
            folder,
            marker,
        });
    }
    out.sort_by_key(|m| m.folder.to_lowercase());
    Ok(out)
}

/// Make sure `path` is a direct mod child of `mods_dir` before touching it.
fn checked(mods_dir: &Path, folder: &str) -> Result<PathBuf> {
    let p = validate_mod_folder(mods_dir, folder)?;
    if p.is_dir() {
        Ok(p)
    } else {
        Err(Error::msg(format!("{folder} isn't a mod folder")))
    }
}

pub fn set_enabled(mods_dir: &Path, folder: &str, enabled: bool) -> Result<()> {
    let p = checked(mods_dir, folder)?.join(IGNORE);
    if enabled {
        match std::fs::remove_file(&p) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    } else {
        std::fs::write(p, b"")?;
    }
    Ok(())
}

pub fn uninstall(mods_dir: &Path, folder: &str) -> Result<()> {
    std::fs::remove_dir_all(checked(mods_dir, folder)?)?;
    Ok(())
}

/// Is something that satisfies this dependency already there? Handles hand-installed
/// copies too: `have` is [`crate::manifest::installed_names`] of the Mods folder.
pub fn is_satisfied(installed: &[InstalledMod], have: &HashSet<String>, dep: &ModEntry) -> bool {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    // old Talisman is deprecated and mods like Cryptid now need Amulet, its
    // fork, so only Amulet counts for the Talisman entry
    if dep.id == crate::index::TALISMAN_ID {
        return have.contains("amulet");
    }
    installed.iter().any(|m| m.id() == Some(dep.id.as_str()))
        || have.contains(&norm(&folder_name_for(dep)))
        || have.contains(&norm(&dep.title))
        || dep.mod_ids.iter().any(|i| have.contains(&norm(i)))
}

#[derive(Serialize, Debug, Default)]
pub struct InstallReport {
    /// Titles of everything that got installed, in order.
    pub installed: Vec<String>,
    /// Dependencies nobody could find (the user has to get these themselves).
    pub missing: Vec<String>,
    /// "A doesn't work with B" warnings for what's installed now.
    pub conflicts: Vec<String>,
    /// Other copies of a mod we just installed, turned off so they don't clash
    /// (like an old Talisman once Amulet is in).
    #[serde(default)]
    pub replaced: Vec<String>,
}

/// Turn off other installed mods that are the same mod as the one just put in
/// `folder` (same id, or one provides the other's id). Returns their folders.
pub fn disable_duplicates(mods_dir: &Path, folder: &str) -> Result<Vec<String>> {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    let installed = list_installed(mods_dir)?;
    let Some(new) = installed
        .iter()
        .find(|m| m.folder == folder)
        .and_then(|m| manifest::find_manifest(&m.path))
    else {
        return Ok(vec![]);
    };
    let new_id = norm(&new.id);
    let new_ids: HashSet<String> = new.ids().iter().map(|i| norm(i)).collect();
    let mut out = Vec::new();
    for m in installed.iter().filter(|m| m.folder != folder && m.enabled) {
        let Some(other) = manifest::find_manifest(&m.path) else {
            continue;
        };
        let other_ids: HashSet<String> = other.ids().iter().map(|i| norm(i)).collect();
        if new_ids.contains(&norm(&other.id)) || other_ids.contains(&new_id) {
            set_enabled(mods_dir, &m.folder, false)?;
            out.push(m.folder.clone());
        }
    }
    Ok(out)
}

/// Install a mod and everything it needs. Dependencies come from three places:
/// what the index says (`requires`), the manifest info the index builder saved
/// (`deps`), and the manifest inside the downloaded mod itself, which catches
/// anything the index didn't know about.
pub async fn install_with_deps(
    client: &reqwest::Client,
    mods_dir: &Path,
    index: &ModIndex,
    target: &ModEntry,
) -> Result<InstallReport> {
    let mut report = InstallReport::default();
    let mut done: HashSet<String> = HashSet::new();
    let mut expanded: HashSet<String> = HashSet::new();
    let mut stack: Vec<(ModEntry, bool)> = vec![(target.clone(), false)];
    let add_missing = |report: &mut InstallReport, list: Vec<String>| {
        for m in list {
            if !report.missing.contains(&m) {
                report.missing.push(m);
            }
        }
    };

    while let Some((m, ready)) = stack.pop() {
        if done.contains(&m.id) {
            continue;
        }
        let installed = list_installed(mods_dir)?;
        let have = manifest::installed_names(&installed);
        let is_target = m.id == target.id;
        if !is_target && is_satisfied(&installed, &have, &m) {
            done.insert(m.id.clone());
            continue;
        }
        if !ready {
            if !expanded.insert(m.id.clone()) {
                continue; // dependency cycle; it's already queued further down
            }
            let mut need: Vec<String> = m
                .requires
                .iter()
                .filter(|r| index.get(r).is_some())
                .cloned()
                .collect();
            let chk = manifest::check_deps(&m.deps, &have, index);
            need.extend(chk.install);
            add_missing(&mut report, chk.missing);
            stack.push((m.clone(), true));
            for id in need {
                if id != m.id
                    && !done.contains(&id)
                    && let Some(e) = index.get(&id)
                {
                    stack.push((e.clone(), false));
                }
            }
            continue;
        }

        let path = install_mod(client, mods_dir, &m)
            .await
            .map_err(|e| Error::msg(format!("{}: {e}", m.title)))?;
        done.insert(m.id.clone());
        report.installed.push(m.title.clone());
        if let Some(folder) = path.file_name().and_then(|f| f.to_str()) {
            for f in disable_duplicates(mods_dir, folder)? {
                if !report.replaced.contains(&f) {
                    report.replaced.push(f);
                }
            }
        }

        for c in conflicts_for(&list_installed(mods_dir)?, &m.title, &path) {
            if !report.conflicts.contains(&c) {
                report.conflicts.push(c);
            }
        }
        if let Some(man) = manifest::find_manifest(&path) {
            let have = manifest::installed_names(&list_installed(mods_dir)?);
            let chk = manifest::check_deps(&man.dependencies, &have, index);
            add_missing(&mut report, chk.missing);
            for id in chk.install {
                if !done.contains(&id)
                    && let Some(e) = index.get(&id)
                {
                    stack.push((e.clone(), false));
                }
            }
        }
    }
    Ok(report)
}

/// Conflicts between the mod just installed at `path` and the other turned-on mods,
/// in both directions (either side's manifest can declare it).
pub fn conflicts_for(installed: &[InstalledMod], title: &str, path: &Path) -> Vec<String> {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    let Some(me) = installed.iter().find(|m| m.path == path) else {
        return vec![];
    };
    let my_names = names_of(me);
    let my_conflicts: HashSet<String> = manifest::find_manifest(path)
        .map(|m| {
            m.conflicts
                .iter()
                .flat_map(|c| manifest::dep_alternatives(c))
                .map(|c| norm(&c))
                .collect()
        })
        .unwrap_or_default();
    let mut out = Vec::new();
    for other in installed.iter().filter(|m| m.enabled && m.path != path) {
        let their_names = names_of(other);
        let theirs: HashSet<String> = manifest::find_manifest(&other.path)
            .map(|m| {
                m.conflicts
                    .iter()
                    .flat_map(|c| manifest::dep_alternatives(c))
                    .map(|c| norm(&c))
                    .collect()
            })
            .unwrap_or_default();
        if !their_names.is_disjoint(&my_conflicts) || !my_names.is_disjoint(&theirs) {
            let other_title = other
                .marker
                .as_ref()
                .map(|m| m.title.clone())
                .unwrap_or_else(|| other.folder.clone());
            out.push(format!("{title} doesn't work with {other_title}"));
        }
    }
    out
}

/// Normalized names a mod folder answers to: folder, title, manifest ids.
fn names_of(m: &InstalledMod) -> HashSet<String> {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    let mut out: HashSet<String> = [norm(&m.folder)].into();
    if let Some(mk) = &m.marker {
        out.insert(norm(&mk.title));
    }
    if let Some(man) = manifest::find_manifest(&m.path) {
        out.extend(man.ids().iter().map(|i| norm(i)));
    }
    let f = m.folder.to_lowercase();
    if f.starts_with("smods") || f.starts_with("steamodded") {
        out.insert("steamodded".into());
    }
    out
}

/// `keep` plus every installed mod they depend on (and what those depend on).
pub fn with_dependencies(installed: &[InstalledMod], keep: &HashSet<String>) -> HashSet<String> {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
            .to_lowercase()
    };
    let names: Vec<(String, HashSet<String>)> = installed
        .iter()
        .map(|m| (m.folder.clone(), names_of(m)))
        .collect();
    let mut out = keep.clone();
    loop {
        let mut wanted: HashSet<String> = HashSet::new();
        for m in installed.iter().filter(|m| out.contains(&m.folder)) {
            if let Some(man) = manifest::find_manifest(&m.path) {
                for d in &man.dependencies {
                    wanted.extend(manifest::dep_alternatives(d).iter().map(|a| norm(a)));
                }
            }
            // index-level requirements are recorded on the marker-less side; smods is always needed by smods mods
            if manifest::find_manifest(&m.path).is_some() {
                wanted.insert("steamodded".into());
            }
        }
        let before = out.len();
        for (folder, n) in &names {
            if !n.is_disjoint(&wanted) {
                out.insert(folder.clone());
            }
        }
        if out.len() == before {
            return out;
        }
    }
}

/// Turn on exactly `keep` (plus their dependencies) and turn everything else off.
/// Returns the folders that got turned off.
pub fn enable_only(mods_dir: &Path, keep: &HashSet<String>) -> Result<Vec<String>> {
    let installed = list_installed(mods_dir)?;
    let keep = with_dependencies(&installed, keep);
    let mut off = Vec::new();
    for m in &installed {
        let want = keep.contains(&m.folder);
        if want != m.enabled {
            set_enabled(mods_dir, &m.folder, want)?;
            if !want {
                off.push(m.folder.clone());
            }
        }
    }
    Ok(off)
}

#[derive(Serialize, Debug, Default)]
pub struct PackReport {
    pub installed: Vec<String>,
    pub missing: Vec<String>,
    /// Pack entries we couldn't find in the mod list.
    pub not_found: Vec<String>,
    /// Mods turned off because they're not in the pack (exclusive installs).
    pub turned_off: Vec<String>,
}

/// Install everything in a pack. With `exclusive`, mods not in the pack get
/// turned off (never deleted).
pub async fn install_pack(
    client: &reqwest::Client,
    mods_dir: &Path,
    index: &ModIndex,
    pack: &crate::modpack::Modpack,
    exclusive: bool,
) -> Result<PackReport> {
    let mut report = PackReport::default();
    for pm in &pack.mods {
        let Some(entry) = crate::modpack::resolve(index, pm) else {
            report.not_found.push(pm.title.clone());
            continue;
        };
        let installed = list_installed(mods_dir)?;
        if let Some(have) = installed.iter().find(|m| m.id() == Some(entry.id.as_str())) {
            if !have.enabled {
                set_enabled(mods_dir, &have.folder, true)?;
            }
            continue;
        }
        let r = install_with_deps(client, mods_dir, index, &entry).await?;
        report.installed.extend(r.installed);
        for m in r.missing {
            if !report.missing.contains(&m) {
                report.missing.push(m);
            }
        }
    }
    if exclusive {
        let installed = list_installed(mods_dir)?;
        let ids: HashSet<&str> = pack.mods.iter().map(|m| m.id.as_str()).collect();
        let keep: HashSet<String> = installed
            .iter()
            .filter(|m| m.id().is_some_and(|id| ids.contains(id)))
            .map(|m| m.folder.clone())
            .collect();
        report.turned_off = enable_only(mods_dir, &keep)?;
    }
    Ok(report)
}

/// A mod from a link the user pasted: a github repo or a direct .zip.
pub fn entry_from_url(url: &str) -> Result<ModEntry> {
    let url = url.trim().trim_end_matches('/');
    if !url.starts_with("https://") {
        return Err(Error::msg(
            "paste a full https:// link to a github repo or a .zip file",
        ));
    }
    if let Some((owner, repo)) = crate::github::parse_repo(url)
        && !url.to_lowercase().ends_with(".zip")
    {
        return Ok(ModEntry {
            id: format!("url:github.com/{owner}/{repo}"),
            source: Source::Url,
            title: repo.replace(['-', '_'], " "),
            author: owner.clone(),
            version: "latest".into(),
            download_url: format!("https://github.com/{owner}/{repo}/archive/HEAD.zip"),
            repo: Some(format!("https://github.com/{owner}/{repo}")),
            folder_name: Some(repo),
            ..Default::default()
        });
    }
    if url
        .to_lowercase()
        .split(['?', '#'])
        .next()
        .is_some_and(|u| u.ends_with(".zip"))
    {
        let file = url
            .split(['?', '#'])
            .next()
            .unwrap_or(url)
            .rsplit('/')
            .next()
            .unwrap_or("mod.zip");
        let name = file.trim_end_matches(".zip").trim_end_matches(".ZIP");
        return Ok(ModEntry {
            id: format!("url:{url}"),
            source: Source::Url,
            title: name.replace(['-', '_'], " "),
            version: "link".into(),
            download_url: url.into(),
            folder_name: Some(name.into()),
            ..Default::default()
        });
    }
    Err(Error::msg(
        "that doesn't look like a github repo or a .zip link",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(files: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in files {
                z.start_file(*name, opts).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    fn marker() -> Marker {
        Marker {
            id: "bmi:a@b".into(),
            title: "B".into(),
            version: "1".into(),
            source: Source::Bmi,
            installed_at: 0,
        }
    }

    #[test]
    fn strips_github_wrapper_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[
            ("Repo-main/main.lua", "x"),
            ("Repo-main/assets/1x/a.png", "y"),
        ]);
        let p = install_zip(tmp.path(), "Cool", &z, &marker()).unwrap();
        assert!(p.join("main.lua").exists());
        assert!(p.join("assets/1x/a.png").exists());
        assert!(p.join(MARKER).exists());
        assert!(!tmp.path().join(".mm-tmp").exists());
    }

    #[test]
    fn flat_zip_installs_as_is() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("manifest.json", "{}"), ("main.lua", "x")]);
        let p = install_zip(tmp.path(), "Flat", &z, &marker()).unwrap();
        assert!(p.join("main.lua").exists());
    }

    #[test]
    fn reinstall_keeps_disabled_state_and_list_sees_it() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("m/main.lua", "x")]);
        install_zip(tmp.path(), "M", &z, &marker()).unwrap();
        set_enabled(tmp.path(), "M", false).unwrap();
        install_zip(tmp.path(), "M", &z, &marker()).unwrap();
        std::fs::create_dir_all(tmp.path().join("lovely")).unwrap();
        std::fs::create_dir_all(tmp.path().join("HandInstalled")).unwrap();
        let list = list_installed(tmp.path()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].folder, "M");
        assert!(!list[1].enabled);
        assert_eq!(list[1].id(), Some("bmi:a@b"));
        assert!(list[0].marker.is_none());
    }

    #[test]
    fn refuses_to_touch_paths_outside_mods() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(uninstall(tmp.path(), "..").is_err());
        assert!(uninstall(tmp.path(), "a/../..").is_err());
        assert!(set_enabled(tmp.path(), "nope", false).is_err());
    }

    #[test]
    fn enable_only_keeps_dependencies() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        for f in ["smods", "Talisman", "Cool", "Other"] {
            std::fs::create_dir_all(mods.join(f)).unwrap();
        }
        std::fs::write(
            mods.join("Talisman/t.json"),
            r#"{"id":"Talisman","main_file":"t.lua"}"#,
        )
        .unwrap();
        std::fs::write(
            mods.join("Cool/c.json"),
            r#"{"id":"Cool","main_file":"c.lua","dependencies":["Talisman (>=2)"]}"#,
        )
        .unwrap();
        std::fs::write(
            mods.join("Other/o.json"),
            r#"{"id":"Other","main_file":"o.lua"}"#,
        )
        .unwrap();
        std::fs::write(
            mods.join("Other/o.json"),
            r#"{"id":"Other","main_file":"o.lua","conflicts":["Cool"]}"#,
        )
        .unwrap();
        let all = list_installed(mods).unwrap();
        assert_eq!(
            conflicts_for(&all, "Cool", &mods.join("Cool")),
            vec!["Cool doesn't work with Other"]
        );
        let off = enable_only(mods, &["Cool".to_string()].into()).unwrap();
        assert_eq!(off, vec!["Other"]);
        let on: Vec<String> = list_installed(mods)
            .unwrap()
            .into_iter()
            .filter(|m| m.enabled)
            .map(|m| m.folder)
            .collect();
        assert_eq!(on, vec!["Cool", "smods", "Talisman"]);
    }

    #[test]
    fn links_become_entries() {
        let g = entry_from_url("https://github.com/Foo/Cool-Mod/tree/main").unwrap();
        assert_eq!(g.id, "url:github.com/Foo/Cool-Mod");
        assert_eq!(
            g.download_url,
            "https://github.com/Foo/Cool-Mod/archive/HEAD.zip"
        );
        assert_eq!(g.folder_name.as_deref(), Some("Cool-Mod"));
        let z = entry_from_url("https://example.com/files/My_Mod.zip?x=1").unwrap();
        assert_eq!(z.folder_name.as_deref(), Some("My_Mod"));
        let r = entry_from_url("https://github.com/Foo/Cool-Mod/releases/download/v1/cool.zip")
            .unwrap();
        assert_eq!(r.folder_name.as_deref(), Some("cool"));
        assert!(entry_from_url("http://example.com/a.zip").is_err());
        assert!(entry_from_url("https://example.com/page").is_err());
    }

    #[test]
    fn zip_slip_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("../evil.lua", "x"), ("ok/main.lua", "y")]);
        let p = install_zip(&tmp.path().join("Mods"), "Ok", &z, &marker()).unwrap();
        assert!(p.join("main.lua").exists());
        assert!(!tmp.path().join("evil.lua").exists());
    }

    #[test]
    fn amulet_replaces_old_talisman() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        for (folder, json) in [
            ("OldTalisman", r#"{"id":"Talisman","main_file":"t.lua"}"#),
            (
                "Amulet",
                r#"{"id":"Amulet","main_file":"a.lua","provides":["Talisman","cdataman"]}"#,
            ),
            ("Other", r#"{"id":"Other","main_file":"o.lua"}"#),
        ] {
            std::fs::create_dir_all(mods.join(folder)).unwrap();
            std::fs::write(mods.join(folder).join("m.json"), json).unwrap();
        }
        assert_eq!(
            disable_duplicates(mods, "Amulet").unwrap(),
            vec!["OldTalisman"]
        );
        assert!(mods.join("OldTalisman").join(IGNORE).exists());
        assert!(!mods.join("Other").join(IGNORE).exists());

        // old Talisman alone doesn't count as having Talisman anymore
        let installed = list_installed(mods).unwrap();
        let talisman = crate::index::builtin_entries()
            .into_iter()
            .find(|m| m.id == crate::index::TALISMAN_ID)
            .unwrap();
        let mut have = HashSet::new();
        have.insert("talisman".to_string());
        assert!(!is_satisfied(&installed, &have, &talisman));
        have.insert("amulet".to_string());
        assert!(is_satisfied(&installed, &have, &talisman));
    }

    #[test]
    fn zip_extraction_blocks_windows_traversal_absolute_and_symlinks() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("Mods");
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in [
                ("..\\evil_bs.lua", "bad"),
                ("ok\\..\\..\\evil_nested.lua", "bad"),
                ("C:\\evil_drive.lua", "bad"),
                ("C:evil_rel_drive.lua", "bad"),
                ("\\\\server\\share\\evil_unc.lua", "bad"),
                ("/abs_evil.lua", "bad"),
                ("ok/ads.lua:hidden", "bad"),
                ("ok/main.lua", "good"),
                ("ok/sub folder/ユニコード 🎉.lua", "unicode"),
            ] {
                z.start_file(name, opts).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
            // Symlink entry
            z.add_symlink("ok/evil_link", "../../outside", opts).unwrap();
            z.finish().unwrap();
        }
        let z = buf.into_inner();
        let p = install_zip(&mods, "SafeMod", &z, &marker()).unwrap();
        assert!(p.join("main.lua").exists());
        assert!(p.join("sub folder").join("ユニコード 🎉.lua").exists());
        assert!(!p.join("evil_link").exists(), "symlink entry must be skipped");
        assert!(!p.join("ads.lua:hidden").exists(), "ADS entry must be skipped");
        assert!(!tmp.path().join("evil_bs.lua").exists());
        assert!(!tmp.path().join("evil_nested.lua").exists());
        assert!(!mods.join("evil_bs.lua").exists());
        assert!(!mods.join("evil_nested.lua").exists());
        assert!(!mods.join("abs_evil.lua").exists());
        assert!(!p.join("evil_drive.lua").exists());
        assert!(!p.join("evil_rel_drive.lua").exists());
    }

    #[test]
    fn lovely_only_mod_keeps_lovely_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("MyPatch-main/lovely/patches.toml", "[manifest]\nversion = \"1\"")]);
        let p = install_zip(tmp.path(), "MyPatch", &z, &marker()).unwrap();
        assert!(
            p.join("lovely").join("patches.toml").exists(),
            "lovely/ folder must not be stripped by mod_root"
        );
        assert!(!p.join("patches.toml").exists());
    }

    #[test]
    fn corrupt_zip_fails_cleanly_without_touching_existing_mod() {
        let tmp = tempfile::tempdir().unwrap();
        let good = zip_with(&[("m/main.lua", "v1")]);
        let p = install_zip(tmp.path(), "Existing", &good, &marker()).unwrap();
        let err = install_zip(tmp.path(), "Existing", b"not a valid zip", &marker());
        assert!(err.is_err());
        assert_eq!(std::fs::read_to_string(p.join("main.lua")).unwrap(), "v1");
        assert!(!tmp.path().join(".mm-tmp").exists());
    }

    #[test]
    fn zip_extraction_enforces_size_and_entry_limits() {
        // Compress a 10 KB zero-filled file (deflates tiny, expands large)
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            z.start_file("bomb.lua", opts).unwrap();
            z.write_all(&vec![b'A'; 10_000]).unwrap();
            z.finish().unwrap();
        }
        let bomb = buf.into_inner();
        let tmp = tempfile::tempdir().unwrap();
        // Exceeds per-file limit
        assert!(extract_zip_with_limits(&bomb, tmp.path(), 100, 1024, 100_000).is_err());
        // Exceeds total limit across multiple entries
        let multi = zip_with(&[("a.lua", "123456"), ("b.lua", "123456")]);
        let tmp2 = tempfile::tempdir().unwrap();
        assert!(extract_zip_with_limits(&multi, tmp2.path(), 100, 10, 10).is_err());
        // Exceeds max entries
        let tmp3 = tempfile::tempdir().unwrap();
        assert!(extract_zip_with_limits(&multi, tmp3.path(), 1, 100, 100).is_err());
        // Succeeds when within limits
        let tmp4 = tempfile::tempdir().unwrap();
        assert!(extract_zip_with_limits(&multi, tmp4.path(), 2, 10, 12).is_ok());
    }

    #[test]
    fn install_zip_and_checked_reject_unsafe_or_reserved_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(mods.join("lovely")).unwrap();
        std::fs::write(mods.join("lovely/log.txt"), "keep").unwrap();
        std::fs::create_dir_all(mods.join(".hidden")).unwrap();
        let z = zip_with(&[("m/main.lua", "x")]);

        for bad in ["", ".", "..", "a/b", "a\\b", "lovely", "Lovely", ".mm-tmp", ".hidden", "C:foo"] {
            assert!(
                install_zip(&mods, bad, &z, &marker()).is_err(),
                "install_zip must reject folder {bad:?}"
            );
        }
        assert!(mods.join("lovely/log.txt").exists(), "lovely dir must not be deleted");
        assert!(uninstall(&mods, "lovely").is_err());
        assert!(uninstall(&mods, "Lovely").is_err());
        assert!(uninstall(&mods, ".hidden").is_err());
        assert!(set_enabled(&mods, "lovely", false).is_err());
        assert!(set_enabled(&mods, ".hidden", false).is_err());
        assert!(mods.join("lovely/log.txt").exists());
    }

    #[test]
    fn folder_name_for_sanitizes_dots_spaces_not_mods_and_windows_reserved() {
        let mk = |name: &str| ModEntry {
            title: name.into(),
            ..Default::default()
        };
        assert_eq!(folder_name_for(&mk(" . . ")), "mod");
        assert_ne!(folder_name_for(&mk("lovely")).to_ascii_lowercase(), "lovely");
        assert_ne!(folder_name_for(&mk("CON")).to_ascii_lowercase(), "con");
        assert_ne!(folder_name_for(&mk("nul.mod")).to_ascii_lowercase(), "nul.mod");
        assert_ne!(folder_name_for(&mk("COM1")).to_ascii_lowercase(), "com1");
        assert_eq!(folder_name_for(&mk("Cool Mod")), "Cool Mod");
    }

    #[test]
    fn concurrent_install_zip_does_not_clobber_staging_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path().join("Mods");
        std::fs::create_dir_all(&mods).unwrap();
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let mods = mods.clone();
                std::thread::spawn(move || {
                    let z = zip_with(&[
                        ("wrap/main.lua", &format!("mod-{i}")),
                        ("wrap/sub/data.txt", "payload"),
                    ]);
                    let mut mk = marker();
                    mk.id = format!("bmi:a@m{i}");
                    install_zip(&mods, &format!("Mod{i}"), &z, &mk)
                })
            })
            .collect();
        for (i, h) in handles.into_iter().enumerate() {
            let p = h.join().unwrap().unwrap();
            assert_eq!(
                std::fs::read_to_string(p.join("main.lua")).unwrap(),
                format!("mod-{i}")
            );
            assert!(p.join(MARKER).exists());
        }
        assert!(!mods.join(".mm-tmp").exists());
    }
}
