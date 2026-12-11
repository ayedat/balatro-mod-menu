//! Installing, listing, toggling and removing mods in the Mods folder.
//!
//! Each mod we install gets a small `.mm.json` marker so we know where it came
//! from and which version it is. Mods the user dropped in by hand show up too,
//! just without that info. Disabling uses Steamodded's own `.lovelyignore`
//! file, so it matches what the in-game mod menu does.

use std::cmp::Ordering as CmpOrdering;
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::{StreamExt, stream};
use serde::{Deserialize, Serialize};

use crate::manifest::{self, Manifest};
use crate::model::{ModEntry, ModIndex, Source, now_unix};
use crate::{Error, Result};

pub const MARKER: &str = ".mm.json";
pub const IGNORE: &str = ".lovelyignore";
/// Default concurrency cap for parallel mod downloads.
pub const DEFAULT_DOWNLOAD_CONCURRENCY: usize = 6;
/// Concurrency cap for parallel archive extractions.
const EXTRACT_CONCURRENCY: usize = 4;
const IO_BUF_SIZE: usize = 64 * 1024;
/// Folders in Mods that aren't mods.
const NOT_MODS: &[&str] = &["lovely", ".mm-tmp"];

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
static SHARED_HTTP: OnceLock<reqwest::Client> = OnceLock::new();

/// Process-wide connection-pooled HTTP client tuned for parallel mod downloads.
pub fn shared_http_client() -> &'static reqwest::Client {
    SHARED_HTTP.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("balatro-mod-menu/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .pool_max_idle_per_host(16)
            .pool_idle_timeout(Duration::from_secs(90))
            .tcp_nodelay(true)
            .build()
            .expect("http client")
    })
}

fn norm(s: &str) -> String {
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

fn cmp_case_insensitive(a: &str, b: &str) -> CmpOrdering {
    if a.is_ascii() && b.is_ascii() {
        a.bytes()
            .map(|x| x.to_ascii_lowercase())
            .cmp(b.bytes().map(|x| x.to_ascii_lowercase()))
    } else {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
}

fn is_not_mod_folder(name: &str) -> bool {
    name.starts_with('.') || NOT_MODS.iter().any(|&skip| name.eq_ignore_ascii_case(skip))
}

fn unique_tmp_path(mods_dir: &Path, prefix: &str, suffix: &str) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    mods_dir.join(".mm-tmp").join(format!(
        "{prefix}{}-{}-{seq}{suffix}",
        now_unix(),
        std::process::id()
    ))
}

fn cleanup_empty_tmp_root(mods_dir: &Path) {
    // Non-recursive remove_dir succeeds only when no other concurrent install uses .mm-tmp.
    let _ = std::fs::remove_dir(mods_dir.join(".mm-tmp"));
}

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

/// Folder name to install a mod into.
pub fn folder_name_for(m: &ModEntry) -> String {
    let raw = m.folder_name.as_deref().unwrap_or(&m.title);
    let mut clean = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') {
            clean.push(c);
        } else {
            clean.push('_');
        }
    }
    let trimmed = clean.trim().trim_matches('.');
    if trimmed.is_empty() {
        "mod".into()
    } else if trimmed.len() == clean.len() {
        clean
    } else {
        trimmed.to_owned()
    }
}

pub async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let r = client.get(url).send().await?.error_for_status()?;
    Ok(Vec::from(r.bytes().await?))
}

/// Stream a download directly to `dest` on disk using a buffered writer on a
/// blocking thread, avoiding buffering large mod archives in RAM.
pub async fn download_to_file(client: &reqwest::Client, url: &str, dest: &Path) -> Result<u64> {
    let mut resp = client.get(url).send().await?.error_for_status()?;
    let dest_owned = dest.to_path_buf();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
    let writer = tokio::task::spawn_blocking(move || -> Result<u64> {
        let file = std::fs::File::create(&dest_owned)?;
        let mut out = BufWriter::with_capacity(IO_BUF_SIZE, file);
        let mut total: u64 = 0;
        while let Some(chunk) = rx.blocking_recv() {
            out.write_all(&chunk)?;
            total += chunk.len() as u64;
        }
        out.flush()?;
        Ok(total)
    });

    let mut fetch_err: Option<Error> = None;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if tx.send(Vec::from(chunk)).await.is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                fetch_err = Some(e.into());
                break;
            }
        }
    }
    drop(tx);

    let write_res = writer.await.map_err(|e| Error::msg(e.to_string()))?;
    if let Some(e) = fetch_err {
        let dest_rm = dest.to_path_buf();
        let _ = tokio::task::spawn_blocking(move || std::fs::remove_file(dest_rm)).await;
        return Err(e);
    }
    match write_res {
        Ok(total) => Ok(total),
        Err(e) => {
            let dest_rm = dest.to_path_buf();
            let _ = tokio::task::spawn_blocking(move || std::fs::remove_file(dest_rm)).await;
            Err(e)
        }
    }
}

/// Unpack a zip safely into `dest` (no paths escaping it) using buffered
/// streaming I/O and a parent-directory creation cache.
fn extract_zip_reader<R: Read + Seek>(reader: R, dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(reader)?;
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();
    created_dirs.insert(dest.to_path_buf());
    let mut copy_buf = vec![0u8; IO_BUF_SIZE];

    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        if rel.components().any(|c| c.as_os_str() == "__MACOSX") {
            continue;
        }
        let out = dest.join(rel);
        if f.is_dir() {
            if created_dirs.insert(out.clone()) {
                std::fs::create_dir_all(&out)?;
            }
        } else {
            if let Some(p) = out.parent()
                && !created_dirs.contains(p)
            {
                std::fs::create_dir_all(p)?;
                created_dirs.insert(p.to_path_buf());
            }
            let mut file = std::fs::File::create(&out)?;
            loop {
                let n = f.read(&mut copy_buf)?;
                if n == 0 {
                    break;
                }
                file.write_all(&copy_buf[..n])?;
            }
        }
    }
    Ok(())
}

/// Github "download zip" archives wrap everything in one folder (`repo-main/`).
/// Walk down through single wrapper folders to the real mod root.
fn mod_root(dir: &Path) -> Result<PathBuf> {
    let mut cur = dir.to_path_buf();
    loop {
        let mut only: Option<std::fs::DirEntry> = None;
        let mut multiple = false;
        for e in std::fs::read_dir(&cur)?.flatten() {
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if only.is_some() {
                multiple = true;
                break;
            }
            only = Some(e);
        }
        if !multiple
            && let Some(e) = only
        {
            let is_dir = e
                .file_type()
                .map(|t| if t.is_symlink() { e.path().is_dir() } else { t.is_dir() })
                .unwrap_or_else(|_| e.path().is_dir());
            if is_dir {
                cur = e.path();
                continue;
            }
        }
        return Ok(cur);
    }
}

fn install_zip_from_reader<R: Read + Seek>(
    mods_dir: &Path,
    folder: &str,
    reader: R,
    marker: &Marker,
) -> Result<PathBuf> {
    std::fs::create_dir_all(mods_dir)?;
    let tmp = unique_tmp_path(mods_dir, "extract-", "");
    std::fs::create_dir_all(&tmp)?;
    let result = (|| {
        extract_zip_reader(reader, &tmp)?;
        let root = mod_root(&tmp)?;
        if std::fs::read_dir(&root)?.next().is_none() {
            return Err(Error::msg("the download was empty"));
        }
        let target = mods_dir.join(folder);
        let was_disabled = target.join(IGNORE).exists();
        if target.exists() {
            std::fs::remove_dir_all(&target)?;
        }
        std::fs::rename(&root, &target)?;
        std::fs::write(target.join(MARKER), serde_json::to_vec_pretty(marker)?)?;
        if was_disabled {
            std::fs::write(target.join(IGNORE), b"")?;
        }
        Ok(target)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    cleanup_empty_tmp_root(mods_dir);
    result
}

/// Install a downloaded zip as `mods_dir/<folder>`, replacing what's there.
/// Keeps the enabled/disabled state of an existing install.
pub fn install_zip(
    mods_dir: &Path,
    folder: &str,
    bytes: &[u8],
    marker: &Marker,
) -> Result<PathBuf> {
    install_zip_from_reader(mods_dir, folder, Cursor::new(bytes), marker)
}

/// Install a zip file already on disk as `mods_dir/<folder>` using streaming
/// buffered extraction (avoids holding the full archive in memory).
pub fn install_zip_file(
    mods_dir: &Path,
    folder: &str,
    zip_path: &Path,
    marker: &Marker,
) -> Result<PathBuf> {
    let file = std::fs::File::open(zip_path)?;
    let reader = BufReader::with_capacity(IO_BUF_SIZE, file);
    install_zip_from_reader(mods_dir, folder, reader, marker)
}

/// Download and install one mod (streams archive to disk and extracts off the
/// Tokio worker threads).
pub async fn install_mod(
    client: &reqwest::Client,
    mods_dir: &Path,
    m: &ModEntry,
) -> Result<PathBuf> {
    let tmp_root = mods_dir.join(".mm-tmp");
    let tmp_root_create = tmp_root.clone();
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(&tmp_root_create))
        .await
        .map_err(|e| Error::msg(e.to_string()))??;
    let zip_path = unique_tmp_path(mods_dir, "dl-", ".zip");
    if let Err(e) = download_to_file(client, &m.download_url, &zip_path).await {
        let mods_cleanup = mods_dir.to_path_buf();
        let _ = tokio::task::spawn_blocking(move || cleanup_empty_tmp_root(&mods_cleanup)).await;
        return Err(e);
    }
    let marker = Marker {
        id: m.id.clone(),
        title: m.title.clone(),
        version: m.version.clone(),
        source: m.source,
        installed_at: now_unix(),
    };
    let mods_dir = mods_dir.to_path_buf();
    let mod_id = m.id.clone();
    let fallback_folder = folder_name_for(m);
    tokio::task::spawn_blocking(move || {
        let folder = existing_folder(&mods_dir, &mod_id).unwrap_or(fallback_folder);
        let res = install_zip_file(&mods_dir, &folder, &zip_path, &marker);
        let _ = std::fs::remove_file(&zip_path);
        cleanup_empty_tmp_root(&mods_dir);
        res
    })
    .await
    .map_err(|e| Error::msg(e.to_string()))?
}

/// Download and install a batch of mods in parallel with bounded concurrency.
/// Returns installed paths in the same order as `mods`.
pub async fn install_mods_parallel(
    client: &reqwest::Client,
    mods_dir: &Path,
    mods: &[ModEntry],
    concurrency: usize,
) -> Result<Vec<PathBuf>> {
    if mods.is_empty() {
        return Ok(Vec::new());
    }
    let concurrency = concurrency.max(1);
    let tmp_root = mods_dir.join(".mm-tmp");
    let tmp_root_create = tmp_root.clone();
    tokio::task::spawn_blocking(move || std::fs::create_dir_all(&tmp_root_create))
        .await
        .map_err(|e| Error::msg(e.to_string()))??;

    // Resolve existing folders once up front off the Tokio runtime.
    let mods_dir_scan = mods_dir.to_path_buf();
    let id_to_folder: HashMap<String, String> = tokio::task::spawn_blocking(move || {
        list_installed(&mods_dir_scan)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|im| im.marker.map(|mk| (mk.id, im.folder)))
            .collect()
    })
    .await
    .map_err(|e| Error::msg(e.to_string()))?;

    let downloaded = download_wave(client, mods_dir, mods, concurrency).await?;
    let mut folders: Vec<String> = Vec::with_capacity(mods.len());
    for m in mods {
        let folder = id_to_folder
            .get(&m.id)
            .cloned()
            .unwrap_or_else(|| folder_name_for(m));
        folders.push(folder);
    }
    extract_wave(mods_dir, mods, &folders, downloaded).await
}

/// If this mod id is already installed, its folder (so updates land in place).
fn existing_folder(mods_dir: &Path, id: &str) -> Option<String> {
    let rd = std::fs::read_dir(mods_dir).ok()?;
    for e in rd.flatten() {
        let folder = e.file_name().to_string_lossy().into_owned();
        if is_not_mod_folder(&folder) {
            continue;
        }
        let path = e.path();
        let is_dir = e
            .file_type()
            .map(|t| if t.is_symlink() { path.is_dir() } else { t.is_dir() })
            .unwrap_or_else(|_| path.is_dir());
        if !is_dir {
            continue;
        }
        if let Ok(bytes) = std::fs::read(path.join(MARKER))
            && let Ok(mk) = serde_json::from_slice::<Marker>(&bytes)
            && mk.id == id
        {
            return Some(folder);
        }
    }
    None
}

pub fn list_installed(mods_dir: &Path) -> Result<Vec<InstalledMod>> {
    let rd = match std::fs::read_dir(mods_dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut out = Vec::new();
    for e in rd {
        let e = e?;
        let folder = e.file_name().to_string_lossy().into_owned();
        if is_not_mod_folder(&folder) {
            continue;
        }
        let ft = e.file_type()?;
        let path = e.path();
        let is_dir = if ft.is_symlink() {
            path.is_dir()
        } else {
            ft.is_dir()
        };
        if !is_dir {
            continue;
        }
        let marker = std::fs::read(path.join(MARKER))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        let enabled = !path.join(IGNORE).exists();
        out.push(InstalledMod {
            enabled,
            path,
            folder,
            marker,
        });
    }
    out.sort_by(|a, b| cmp_case_insensitive(&a.folder, &b.folder));
    Ok(out)
}

/// Async wrapper for [`list_installed`] off the Tokio worker threads.
pub async fn list_installed_async(mods_dir: PathBuf) -> Result<Vec<InstalledMod>> {
    tokio::task::spawn_blocking(move || list_installed(&mods_dir))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

/// Make sure `path` is a direct child of `mods_dir` before touching it.
fn checked(mods_dir: &Path, folder: &str) -> Result<PathBuf> {
    let p = mods_dir.join(folder);
    let ok = !folder.is_empty()
        && !folder.contains(['/', '\\'])
        && folder != ".."
        && folder != "."
        && p.parent() == Some(mods_dir)
        && p.is_dir();
    if ok {
        Ok(p)
    } else {
        Err(Error::msg(format!("{folder} isn't a mod folder")))
    }
}

pub fn set_enabled(mods_dir: &Path, folder: &str, enabled: bool) -> Result<()> {
    let p = checked(mods_dir, folder)?.join(IGNORE);
    if enabled {
        if p.exists() {
            std::fs::remove_file(p)?;
        }
    } else {
        std::fs::write(p, b"")?;
    }
    Ok(())
}

/// Async wrapper for [`set_enabled`] off the Tokio worker threads.
pub async fn set_enabled_async(mods_dir: PathBuf, folder: String, enabled: bool) -> Result<()> {
    tokio::task::spawn_blocking(move || set_enabled(&mods_dir, &folder, enabled))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

pub fn uninstall(mods_dir: &Path, folder: &str) -> Result<()> {
    std::fs::remove_dir_all(checked(mods_dir, folder)?)?;
    Ok(())
}

/// Async wrapper for [`uninstall`] off the Tokio worker threads.
pub async fn uninstall_async(mods_dir: PathBuf, folder: String) -> Result<()> {
    tokio::task::spawn_blocking(move || uninstall(&mods_dir, &folder))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

/// Is something that satisfies this dependency already there? Handles hand-installed
/// copies too: `have` is [`crate::manifest::installed_names`] of the Mods folder.
pub fn is_satisfied(installed: &[InstalledMod], have: &HashSet<String>, dep: &ModEntry) -> bool {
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
    let Some(new) = manifest::find_manifest(&mods_dir.join(folder)) else {
        return Ok(vec![]);
    };
    let installed = list_installed(mods_dir)?;
    let new_id = norm(&new.id);
    let new_ids: HashSet<String> = new.ids().iter().map(|i| norm(i)).collect();
    let mut out = Vec::new();
    for m in installed.iter().filter(|m| m.folder != folder && m.enabled) {
        let Some(other) = manifest::find_manifest(&m.path) else {
            continue;
        };
        let collides = new_ids.contains(&norm(&other.id))
            || other.ids().iter().any(|i| norm(i) == new_id);
        if collides {
            set_enabled(mods_dir, &m.folder, false)?;
            out.push(m.folder.clone());
        }
    }
    Ok(out)
}

/// In-memory cache of installed mods and their manifests used during multi-mod
/// installs (`install_with_deps` / `install_pack`) so `Mods/` is scanned once
/// instead of repeatedly on every dependency step.
struct InstalledCache {
    installed: Vec<InstalledMod>,
    manifests: HashMap<PathBuf, Option<Manifest>>,
    have: HashSet<String>,
    id_to_folder: HashMap<String, String>,
}

impl InstalledCache {
    fn load(mods_dir: &Path) -> Result<Self> {
        let installed = list_installed(mods_dir)?;
        let mut manifests = HashMap::with_capacity(installed.len());
        let mut have = HashSet::with_capacity(installed.len() * 3);
        let mut id_to_folder = HashMap::with_capacity(installed.len());
        for m in &installed {
            if let Some(mk) = &m.marker {
                id_to_folder.insert(mk.id.clone(), m.folder.clone());
            }
            let man = manifest::find_manifest(&m.path);
            add_installed_names(&mut have, m, man.as_ref());
            manifests.insert(m.path.clone(), man);
        }
        Ok(Self {
            installed,
            manifests,
            have,
            id_to_folder,
        })
    }

    fn record_installed(
        &mut self,
        path: PathBuf,
        folder: String,
        marker: Marker,
    ) -> Option<Manifest> {
        let enabled = !path.join(IGNORE).exists();
        self.id_to_folder.insert(marker.id.clone(), folder.clone());
        let im = InstalledMod {
            folder: folder.clone(),
            path: path.clone(),
            enabled,
            marker: Some(marker),
        };
        let man = manifest::find_manifest(&path);
        add_installed_names(&mut self.have, &im, man.as_ref());
        self.manifests.insert(path.clone(), man.clone());
        if let Some(slot) = self.installed.iter_mut().find(|m| m.folder == folder) {
            *slot = im;
        } else {
            self.installed.push(im);
            self.installed
                .sort_by(|a, b| cmp_case_insensitive(&a.folder, &b.folder));
        }
        man
    }

    fn disable_duplicates(&mut self, mods_dir: &Path, folder: &str) -> Result<Vec<String>> {
        let path = mods_dir.join(folder);
        let Some(new) = self.manifests.get(&path).and_then(|m| m.as_ref()) else {
            return Ok(vec![]);
        };
        let new_id = norm(&new.id);
        let new_ids: HashSet<String> = new.ids().iter().map(|i| norm(i)).collect();
        let mut to_disable = Vec::new();
        for m in self
            .installed
            .iter()
            .filter(|m| m.folder != folder && m.enabled)
        {
            let Some(other) = self.manifests.get(&m.path).and_then(|o| o.as_ref()) else {
                continue;
            };
            let collides = new_ids.contains(&norm(&other.id))
                || other.ids().iter().any(|i| norm(i) == new_id);
            if collides {
                to_disable.push(m.folder.clone());
            }
        }
        for f in &to_disable {
            set_enabled(mods_dir, f, false)?;
            if let Some(m) = self.installed.iter_mut().find(|m| m.folder == *f) {
                m.enabled = false;
            }
        }
        Ok(to_disable)
    }

    fn conflicts_for(&self, title: &str, path: &Path) -> Vec<String> {
        let Some(me) = self.installed.iter().find(|m| m.path == path) else {
            return vec![];
        };
        let my_man = self.manifests.get(path).and_then(|m| m.as_ref());
        let my_names = names_of_with_manifest(me, my_man);
        let my_conflicts = conflict_set(my_man);
        let mut out = Vec::new();
        for other in self.installed.iter().filter(|m| m.enabled && m.path != path) {
            let other_man = self.manifests.get(&other.path).and_then(|m| m.as_ref());
            let theirs = conflict_set(other_man);
            if my_conflicts.is_empty() && theirs.is_empty() {
                continue;
            }
            let hit = (!theirs.is_empty() && !my_names.is_disjoint(&theirs))
                || (!my_conflicts.is_empty()
                    && !names_of_with_manifest(other, other_man).is_disjoint(&my_conflicts));
            if hit {
                let other_title = other
                    .marker
                    .as_ref()
                    .map(|m| m.title.as_str())
                    .unwrap_or(&other.folder);
                out.push(format!("{title} doesn't work with {other_title}"));
            }
        }
        out
    }
}

fn add_installed_names(out: &mut HashSet<String>, m: &InstalledMod, man: Option<&Manifest>) {
    out.insert(norm(&m.folder));
    if let Some(mk) = &m.marker {
        out.insert(norm(&mk.title));
    }
    if let Some(man) = man {
        for id in man.ids() {
            out.insert(norm(&id));
        }
    }
    let f = m.folder.to_ascii_lowercase();
    if f.starts_with("smods") || f.starts_with("steamodded") {
        out.insert("steamodded".into());
    }
}

fn conflict_set(man: Option<&Manifest>) -> HashSet<String> {
    man.map(|m| {
        m.conflicts
            .iter()
            .flat_map(|c| manifest::dep_alternatives(c))
            .map(|c| norm(&c))
            .collect()
    })
    .unwrap_or_default()
}

async fn download_wave(
    client: &reqwest::Client,
    mods_dir: &Path,
    wave: &[ModEntry],
    concurrency: usize,
) -> Result<Vec<PathBuf>> {
    let jobs: Vec<(usize, String, String, PathBuf)> = wave
        .iter()
        .enumerate()
        .map(|(idx, m)| {
            (
                idx,
                m.title.clone(),
                m.download_url.clone(),
                unique_tmp_path(mods_dir, "dl-", ".zip"),
            )
        })
        .collect();

    let results: Vec<(usize, String, PathBuf, Result<u64>)> = stream::iter(jobs)
        .map(|(idx, title, url, path)| async move {
            let res = download_to_file(client, &url, &path).await;
            (idx, title, path, res)
        })
        .buffer_unordered(concurrency.max(1))
        .collect()
        .await;

    let mut first_err: Option<Error> = None;
    let mut paths: Vec<Option<PathBuf>> = vec![None; wave.len()];
    let mut failed_paths: Vec<PathBuf> = Vec::new();
    for (idx, title, path, res) in results {
        match res {
            Ok(_) => paths[idx] = Some(path),
            Err(e) => {
                failed_paths.push(path);
                if first_err.is_none() {
                    first_err = Some(Error::msg(format!("{title}: {e}")));
                }
            }
        }
    }
    if let Some(err) = first_err {
        let mut to_remove: Vec<PathBuf> = paths.into_iter().flatten().collect();
        to_remove.extend(failed_paths);
        let mods_cleanup = mods_dir.to_path_buf();
        let _ = tokio::task::spawn_blocking(move || {
            for p in to_remove {
                let _ = std::fs::remove_file(p);
            }
            cleanup_empty_tmp_root(&mods_cleanup);
        })
        .await;
        return Err(err);
    }
    Ok(paths.into_iter().map(|p| p.unwrap()).collect())
}

fn folders_distinct_case_insensitive(folders: &[String]) -> bool {
    let mut seen: HashSet<String> = HashSet::with_capacity(folders.len());
    folders.iter().all(|f| seen.insert(f.to_lowercase()))
}

async fn extract_wave(
    mods_dir: &Path,
    wave: &[ModEntry],
    folders: &[String],
    zip_paths: Vec<PathBuf>,
) -> Result<Vec<PathBuf>> {
    let all_distinct = folders_distinct_case_insensitive(folders);

    if all_distinct && wave.len() > 1 {
        let jobs: Vec<(usize, PathBuf, String, PathBuf, Marker, String)> = wave
            .iter()
            .zip(folders.iter())
            .zip(zip_paths)
            .enumerate()
            .map(|(idx, ((m, folder), zip_path))| {
                let marker = Marker {
                    id: m.id.clone(),
                    title: m.title.clone(),
                    version: m.version.clone(),
                    source: m.source,
                    installed_at: now_unix(),
                };
                (
                    idx,
                    mods_dir.to_path_buf(),
                    folder.clone(),
                    zip_path,
                    marker,
                    m.title.clone(),
                )
            })
            .collect();

        let results: Vec<(usize, String, Result<PathBuf>)> = stream::iter(jobs)
            .map(|(idx, dir, folder, zip_path, marker, title)| async move {
                let res = tokio::task::spawn_blocking(move || {
                    let r = install_zip_file(&dir, &folder, &zip_path, &marker);
                    let _ = std::fs::remove_file(&zip_path);
                    cleanup_empty_tmp_root(&dir);
                    r
                })
                .await
                .map_err(|e| Error::msg(e.to_string()))
                .and_then(|r| r);
                (idx, title, res)
            })
            .buffer_unordered(EXTRACT_CONCURRENCY)
            .collect()
            .await;

        let mut out: Vec<Option<PathBuf>> = vec![None; wave.len()];
        let mut first_err: Option<Error> = None;
        for (idx, title, res) in results {
            match res {
                Ok(p) => out[idx] = Some(p),
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(Error::msg(format!("{title}: {e}")));
                    }
                }
            }
        }
        if let Some(err) = first_err {
            return Err(err);
        }
        Ok(out.into_iter().map(|p| p.unwrap()).collect())
    } else {
        let dir = mods_dir.to_path_buf();
        let items: Vec<(String, PathBuf, Marker, String)> = wave
            .iter()
            .zip(folders.iter())
            .zip(zip_paths)
            .map(|((m, folder), zip_path)| {
                let marker = Marker {
                    id: m.id.clone(),
                    title: m.title.clone(),
                    version: m.version.clone(),
                    source: m.source,
                    installed_at: now_unix(),
                };
                (folder.clone(), zip_path, marker, m.title.clone())
            })
            .collect();

        tokio::task::spawn_blocking(move || {
            let mut out = Vec::with_capacity(items.len());
            let mut res: Result<()> = Ok(());
            for (folder, zip_path, marker, title) in items {
                if res.is_ok() {
                    match install_zip_file(&dir, &folder, &zip_path, &marker) {
                        Ok(p) => out.push(p),
                        Err(e) => res = Err(Error::msg(format!("{title}: {e}"))),
                    }
                }
                let _ = std::fs::remove_file(&zip_path);
            }
            cleanup_empty_tmp_root(&dir);
            res?;
            Ok(out)
        })
        .await
        .map_err(|e| Error::msg(e.to_string()))?
    }
}

async fn install_entries_with_deps(
    client: &reqwest::Client,
    mods_dir: &Path,
    index: &ModIndex,
    initial: Vec<ModEntry>,
    force_targets: &HashSet<String>,
    mut cache: InstalledCache,
) -> Result<(InstallReport, InstalledCache)> {
    let mut report = InstallReport::default();
    let mut done: HashSet<String> = HashSet::new();
    let mut expanded: HashSet<String> = HashSet::new();
    let mut pending: Vec<ModEntry> = initial;

    let add_missing = |report: &mut InstallReport, list: Vec<String>| {
        for m in list {
            if !report.missing.contains(&m) {
                report.missing.push(m);
            }
        }
    };

    while !pending.is_empty() {
        // Expand all known index dependencies for this wave in dependency-first order.
        let mut wave: Vec<ModEntry> = Vec::new();
        let mut in_wave: HashSet<String> = HashSet::new();
        let mut stack: Vec<(ModEntry, bool)> = pending
            .drain(..)
            .rev()
            .map(|e| (e, false))
            .collect();

        while let Some((m, ready)) = stack.pop() {
            if done.contains(&m.id) || in_wave.contains(&m.id) {
                continue;
            }
            let is_forced = force_targets.contains(&m.id);
            if !is_forced && is_satisfied(&cache.installed, &cache.have, &m) {
                done.insert(m.id.clone());
                continue;
            }
            if !ready {
                if !expanded.insert(m.id.clone()) {
                    continue;
                }
                let mut need: Vec<String> = m
                    .requires
                    .iter()
                    .filter(|r| index.get(r).is_some())
                    .cloned()
                    .collect();
                let chk = manifest::check_deps(&m.deps, &cache.have, index);
                need.extend(chk.install);
                add_missing(&mut report, chk.missing);
                stack.push((m.clone(), true));
                for id in need {
                    if id != m.id
                        && !done.contains(&id)
                        && !in_wave.contains(&id)
                        && let Some(e) = index.get(&id)
                    {
                        stack.push((e.clone(), false));
                    }
                }
                continue;
            }
            in_wave.insert(m.id.clone());
            wave.push(m);
        }

        if wave.is_empty() {
            break;
        }

        // Ensure .mm-tmp exists once for this wave.
        let tmp_root = mods_dir.join(".mm-tmp");
        tokio::task::spawn_blocking(move || std::fs::create_dir_all(&tmp_root))
            .await
            .map_err(|e| Error::msg(e.to_string()))??;

        let zip_paths =
            download_wave(client, mods_dir, &wave, DEFAULT_DOWNLOAD_CONCURRENCY).await?;
        let folders: Vec<String> = wave
            .iter()
            .map(|m| {
                cache
                    .id_to_folder
                    .get(&m.id)
                    .cloned()
                    .unwrap_or_else(|| folder_name_for(m))
            })
            .collect();
        let installed_paths = extract_wave(mods_dir, &wave, &folders, zip_paths).await?;

        // Update cache, disable duplicates, check conflicts, and inspect new manifests
        // in one blocking batch so no disk I/O runs on Tokio worker threads.
        let mods_dir_owned = mods_dir.to_path_buf();
        let wave_meta: Vec<(ModEntry, String, PathBuf)> = wave
            .into_iter()
            .zip(folders)
            .zip(installed_paths)
            .map(|((m, f), p)| (m, f, p))
            .collect();

        let (updated_cache, wave_titles, wave_replaced, wave_conflicts, new_manifests) =
            tokio::task::spawn_blocking(move || -> Result<_> {
                let mut titles = Vec::with_capacity(wave_meta.len());
                let mut replaced = Vec::new();
                let mut conflicts = Vec::new();
                let mut manifests = Vec::new();

                for (m, folder, path) in wave_meta {
                    let marker = Marker {
                        id: m.id.clone(),
                        title: m.title.clone(),
                        version: m.version.clone(),
                        source: m.source,
                        installed_at: now_unix(),
                    };
                    let man = cache.record_installed(path.clone(), folder.clone(), marker);
                    titles.push((m.id, m.title.clone()));
                    for f in cache.disable_duplicates(&mods_dir_owned, &folder)? {
                        if !replaced.contains(&f) {
                            replaced.push(f);
                        }
                    }
                    for c in cache.conflicts_for(&m.title, &path) {
                        if !conflicts.contains(&c) {
                            conflicts.push(c);
                        }
                    }
                    if let Some(man) = man {
                        manifests.push(man);
                    }
                }
                Ok((cache, titles, replaced, conflicts, manifests))
            })
            .await
            .map_err(|e| Error::msg(e.to_string()))??;

        cache = updated_cache;
        for (id, title) in wave_titles {
            done.insert(id);
            report.installed.push(title);
        }
        for f in wave_replaced {
            if !report.replaced.contains(&f) {
                report.replaced.push(f);
            }
        }
        for c in wave_conflicts {
            if !report.conflicts.contains(&c) {
                report.conflicts.push(c);
            }
        }
        for man in new_manifests {
            let chk = manifest::check_deps(&man.dependencies, &cache.have, index);
            add_missing(&mut report, chk.missing);
            for id in chk.install {
                if !done.contains(&id)
                    && let Some(e) = index.get(&id)
                {
                    pending.push(e.clone());
                }
            }
        }
    }

    Ok((report, cache))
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
    let mods_dir_owned = mods_dir.to_path_buf();
    let cache = tokio::task::spawn_blocking(move || InstalledCache::load(&mods_dir_owned))
        .await
        .map_err(|e| Error::msg(e.to_string()))??;
    let mut force_targets = HashSet::with_capacity(1);
    force_targets.insert(target.id.clone());
    let (report, _) = install_entries_with_deps(
        client,
        mods_dir,
        index,
        vec![target.clone()],
        &force_targets,
        cache,
    )
    .await?;
    Ok(report)
}

/// Conflicts between the mod just installed at `path` and the other turned-on mods,
/// in both directions (either side's manifest can declare it).
pub fn conflicts_for(installed: &[InstalledMod], title: &str, path: &Path) -> Vec<String> {
    let Some(me) = installed.iter().find(|m| m.path == path) else {
        return vec![];
    };
    let my_man = manifest::find_manifest(path);
    let my_names = names_of_with_manifest(me, my_man.as_ref());
    let my_conflicts = conflict_set(my_man.as_ref());
    let mut out = Vec::new();
    for other in installed.iter().filter(|m| m.enabled && m.path != path) {
        let other_man = manifest::find_manifest(&other.path);
        let theirs = conflict_set(other_man.as_ref());
        if my_conflicts.is_empty() && theirs.is_empty() {
            continue;
        }
        let hit = (!theirs.is_empty() && !my_names.is_disjoint(&theirs))
            || (!my_conflicts.is_empty()
                && !names_of_with_manifest(other, other_man.as_ref()).is_disjoint(&my_conflicts));
        if hit {
            let other_title = other
                .marker
                .as_ref()
                .map(|m| m.title.as_str())
                .unwrap_or(&other.folder);
            out.push(format!("{title} doesn't work with {other_title}"));
        }
    }
    out
}

/// Normalized names a mod folder answers to: folder, title, manifest ids.
fn names_of_with_manifest(m: &InstalledMod, man: Option<&Manifest>) -> HashSet<String> {
    let mut out = HashSet::with_capacity(4);
    out.insert(norm(&m.folder));
    if let Some(mk) = &m.marker {
        out.insert(norm(&mk.title));
    }
    if let Some(man) = man {
        out.extend(man.ids().iter().map(|i| norm(i)));
    }
    let f = m.folder.to_ascii_lowercase();
    if f.starts_with("smods") || f.starts_with("steamodded") {
        out.insert("steamodded".into());
    }
    out
}

/// `keep` plus every installed mod they depend on (and what those depend on).
pub fn with_dependencies(installed: &[InstalledMod], keep: &HashSet<String>) -> HashSet<String> {
    if keep.is_empty() || installed.is_empty() {
        return keep.clone();
    }
    // Read each installed mod's manifest at most once and build a reverse name -> index map.
    let manifests: Vec<Option<Manifest>> = installed
        .iter()
        .map(|m| manifest::find_manifest(&m.path))
        .collect();
    let mut name_to_indices: HashMap<String, Vec<usize>> =
        HashMap::with_capacity(installed.len() * 3);
    for (idx, (m, man)) in installed.iter().zip(manifests.iter()).enumerate() {
        for name in names_of_with_manifest(m, man.as_ref()) {
            name_to_indices.entry(name).or_default().push(idx);
        }
    }

    let mut out = keep.clone();
    let mut visited = vec![false; installed.len()];
    let mut queue: VecDeque<usize> = VecDeque::new();
    for (idx, m) in installed.iter().enumerate() {
        if out.contains(&m.folder) {
            visited[idx] = true;
            queue.push_back(idx);
        }
    }

    while let Some(idx) = queue.pop_front() {
        let Some(man) = &manifests[idx] else {
            continue;
        };
        for dep in &man.dependencies {
            for alt in manifest::dep_alternatives(dep) {
                if let Some(matches) = name_to_indices.get(&norm(&alt)) {
                    for &next in matches {
                        if !visited[next] {
                            visited[next] = true;
                            out.insert(installed[next].folder.clone());
                            queue.push_back(next);
                        }
                    }
                }
            }
        }
        // index-level requirements are recorded on the marker-less side; smods is always needed by smods mods
        if let Some(matches) = name_to_indices.get("steamodded") {
            for &next in matches {
                if !visited[next] {
                    visited[next] = true;
                    out.insert(installed[next].folder.clone());
                    queue.push_back(next);
                }
            }
        }
    }
    out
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
    let mut resolved: Vec<ModEntry> = Vec::with_capacity(pack.mods.len());
    for pm in &pack.mods {
        match crate::modpack::resolve(index, pm) {
            Some(entry) => resolved.push(entry.into_owned()),
            None => report.not_found.push(pm.title.clone()),
        }
    }

    let mods_dir_load = mods_dir.to_path_buf();
    let mut cache = tokio::task::spawn_blocking(move || InstalledCache::load(&mods_dir_load))
        .await
        .map_err(|e| Error::msg(e.to_string()))??;

    // Re-enable any already-installed pack entries and collect entries that still need install.
    let mut to_enable: Vec<String> = Vec::new();
    let mut to_install: Vec<ModEntry> = Vec::new();
    let mut seen_install_ids: HashSet<String> = HashSet::new();
    for entry in resolved {
        if let Some(have) = cache
            .installed
            .iter_mut()
            .find(|m| m.id() == Some(entry.id.as_str()))
        {
            if !have.enabled {
                have.enabled = true;
                to_enable.push(have.folder.clone());
            }
            continue;
        }
        if seen_install_ids.insert(entry.id.clone()) {
            to_install.push(entry);
        }
    }

    if !to_enable.is_empty() {
        let mods_dir_en = mods_dir.to_path_buf();
        tokio::task::spawn_blocking(move || -> Result<()> {
            for folder in to_enable {
                set_enabled(&mods_dir_en, &folder, true)?;
            }
            Ok(())
        })
        .await
        .map_err(|e| Error::msg(e.to_string()))??;
    }

    if !to_install.is_empty() {
        let force_targets: HashSet<String> = to_install.iter().map(|m| m.id.clone()).collect();
        let (r, updated_cache) = install_entries_with_deps(
            client,
            mods_dir,
            index,
            to_install,
            &force_targets,
            cache,
        )
        .await?;
        cache = updated_cache;
        report.installed = r.installed;
        report.missing = r.missing;
    }

    if exclusive {
        let ids: HashSet<String> = pack.mods.iter().map(|m| m.id.clone()).collect();
        let keep: HashSet<String> = cache
            .installed
            .iter()
            .filter(|m| m.id().is_some_and(|id| ids.contains(id)))
            .map(|m| m.folder.clone())
            .collect();
        let mods_dir_ex = mods_dir.to_path_buf();
        report.turned_off =
            tokio::task::spawn_blocking(move || enable_only(&mods_dir_ex, &keep))
                .await
                .map_err(|e| Error::msg(e.to_string()))??;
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
    fn concurrent_install_zip_has_no_tmp_collision() {
        let tmp = tempfile::tempdir().unwrap();
        let mods_dir = tmp.path().to_path_buf();
        let handles: Vec<_> = (0..8)
            .map(|i| {
                let dir = mods_dir.clone();
                std::thread::spawn(move || {
                    let z = zip_with(&[
                        (&format!("Wrap{i}/main.lua"), "return true"),
                        (&format!("Wrap{i}/sub/a.txt"), "hello"),
                    ]);
                    let mut mk = marker();
                    mk.id = format!("bmi:a@m{i}");
                    install_zip(&dir, &format!("Mod{i}"), &z, &mk).unwrap()
                })
            })
            .collect();
        for (i, h) in handles.into_iter().enumerate() {
            let p = h.join().unwrap();
            assert!(p.join("main.lua").exists());
            assert!(p.join("sub/a.txt").exists());
            assert_eq!(p.file_name().unwrap(), format!("Mod{i}").as_str());
        }
        assert!(!mods_dir.join(".mm-tmp").exists());
    }

    fn spawn_zip_server(
        routes: HashMap<String, Vec<u8>>,
    ) -> (
        std::net::SocketAddr,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        std::thread::JoinHandle<()>,
    ) {
        use std::io::BufRead;
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::AtomicBool;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let routes = Arc::new(routes);
        listener.set_nonblocking(true).unwrap();
        let handle = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let routes = routes.clone();
                        std::thread::spawn(move || {
                            stream.set_nonblocking(false).unwrap();
                            let mut reader = BufReader::new(&stream);
                            let mut req = String::new();
                            if reader.read_line(&mut req).is_ok() {
                                let path = req.split_whitespace().nth(1).unwrap_or("");
                                let mut hdr = String::new();
                                while reader.read_line(&mut hdr).is_ok() {
                                    if hdr.trim().is_empty() {
                                        break;
                                    }
                                    hdr.clear();
                                }
                                if let Some(body) = routes.get(path) {
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        body.len()
                                    );
                                    let _ = stream.write_all(resp.as_bytes());
                                    let _ = stream.write_all(body);
                                } else {
                                    let _ = stream.write_all(
                                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                    );
                                }
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });
        (addr, stop, handle)
    }

    #[tokio::test]
    async fn download_to_file_streams_and_cleans_up_on_error() {
        let payload = vec![b'Z'; 150_000];
        let mut routes = HashMap::new();
        routes.insert("/ok.zip".to_string(), payload.clone());
        let (addr, stop, srv) = spawn_zip_server(routes);

        let tmp = tempfile::tempdir().unwrap();
        let ok_dest = tmp.path().join("ok.zip");
        let client = shared_http_client();
        let n = download_to_file(client, &format!("http://{addr}/ok.zip"), &ok_dest)
            .await
            .unwrap();
        assert_eq!(n as usize, payload.len());
        assert_eq!(std::fs::read(&ok_dest).unwrap(), payload);

        let bad_dest = tmp.path().join("missing.zip");
        assert!(
            download_to_file(client, &format!("http://{addr}/nope.zip"), &bad_dest)
                .await
                .is_err()
        );
        assert!(!bad_dest.exists());

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[tokio::test]
    async fn parallel_install_with_deps_handles_manifest_wave_and_conflicts() {
        let mut routes = HashMap::new();
        routes.insert(
            "/target.zip".into(),
            zip_with(&[(
                "Target-main/mod.json",
                r#"{"id":"TargetMod","main_file":"main.lua","conflicts":["Clashing"]}"#,
            )]),
        );
        routes.insert(
            "/dep_a.zip".into(),
            zip_with(&[(
                "DepA-main/mod.json",
                r#"{"id":"DepA","main_file":"a.lua","dependencies":["DepC"]}"#,
            )]),
        );
        routes.insert(
            "/dep_b.zip".into(),
            zip_with(&[("DepB-main/mod.json", r#"{"id":"DepB","main_file":"b.lua"}"#)]),
        );
        routes.insert(
            "/dep_c.zip".into(),
            zip_with(&[("DepC-main/mod.json", r#"{"id":"DepC","main_file":"c.lua"}"#)]),
        );
        let (addr, stop, srv) = spawn_zip_server(routes);

        let entry = |id: &str, title: &str, folder: &str, path: &str, requires: Vec<&str>| ModEntry {
            id: id.into(),
            source: Source::Bmi,
            title: title.into(),
            version: "1.0".into(),
            download_url: format!("http://{addr}{path}"),
            folder_name: Some(folder.into()),
            requires: requires.into_iter().map(String::from).collect(),
            mod_ids: vec![folder.into()],
            ..Default::default()
        };

        let target = entry(
            "bmi:a@Target",
            "Target",
            "TargetMod",
            "/target.zip",
            vec!["bmi:a@DepA", "bmi:a@DepB"],
        );
        let index = ModIndex {
            generated_at: 0,
            mods: vec![
                target.clone(),
                entry("bmi:a@DepA", "Dep A", "DepA", "/dep_a.zip", vec![]),
                entry("bmi:a@DepB", "Dep B", "DepB", "/dep_b.zip", vec![]),
                entry("bmi:a@DepC", "Dep C", "DepC", "/dep_c.zip", vec![]),
            ],
        };

        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        std::fs::create_dir_all(mods.join("Clashing")).unwrap();
        std::fs::write(
            mods.join("Clashing/m.json"),
            r#"{"id":"Clashing","main_file":"x.lua"}"#,
        )
        .unwrap();

        let rep = install_with_deps(shared_http_client(), mods, &index, &target)
            .await
            .unwrap();
        assert_eq!(rep.installed.len(), 4);
        assert!(rep.installed.contains(&"Dep A".to_string()));
        assert!(rep.installed.contains(&"Dep B".to_string()));
        assert!(rep.installed.contains(&"Dep C".to_string()));
        assert!(rep.installed.contains(&"Target".to_string()));
        assert_eq!(rep.conflicts, vec!["Target doesn't work with Clashing"]);
        assert!(!mods.join(".mm-tmp").exists());

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[tokio::test]
    async fn install_pack_parallel_exclusive_and_reenable() {
        let mut routes = HashMap::new();
        routes.insert(
            "/shared.zip".into(),
            zip_with(&[(
                "Shared-main/mod.json",
                r#"{"id":"Shared","main_file":"s.lua"}"#,
            )]),
        );
        routes.insert(
            "/m1.zip".into(),
            zip_with(&[(
                "M1-main/mod.json",
                r#"{"id":"M1","main_file":"m1.lua","dependencies":["Shared"]}"#,
            )]),
        );
        routes.insert(
            "/m2.zip".into(),
            zip_with(&[(
                "M2-main/mod.json",
                r#"{"id":"M2","main_file":"m2.lua","dependencies":["Shared"]}"#,
            )]),
        );
        let (addr, stop, srv) = spawn_zip_server(routes);

        let mk_entry = |id: &str, title: &str, folder: &str, path: &str, req: Vec<&str>| ModEntry {
            id: id.into(),
            source: Source::Bmi,
            title: title.into(),
            version: "1.0".into(),
            download_url: format!("http://{addr}{path}"),
            folder_name: Some(folder.into()),
            requires: req.into_iter().map(String::from).collect(),
            mod_ids: vec![folder.into()],
            ..Default::default()
        };

        let index = ModIndex {
            generated_at: 0,
            mods: vec![
                mk_entry("bmi:a@Shared", "Shared", "Shared", "/shared.zip", vec![]),
                mk_entry("bmi:a@M1", "M1", "M1", "/m1.zip", vec!["bmi:a@Shared"]),
                mk_entry("bmi:a@M2", "M2", "M2", "/m2.zip", vec!["bmi:a@Shared"]),
                mk_entry("bmi:a@Already", "Already", "Already", "/m1.zip", vec![]),
            ],
        };

        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        // Pre-install "Already" disabled and "Extra" enabled
        let z_already = zip_with(&[("a/main.lua", "x")]);
        install_zip(
            mods,
            "Already",
            &z_already,
            &Marker {
                id: "bmi:a@Already".into(),
                title: "Already".into(),
                version: "1.0".into(),
                source: Source::Bmi,
                installed_at: 0,
            },
        )
        .unwrap();
        set_enabled(mods, "Already", false).unwrap();
        std::fs::create_dir_all(mods.join("Extra")).unwrap();

        let pack = crate::modpack::Modpack::new(
            "TestPack",
            vec![
                crate::modpack::PackMod {
                    id: "bmi:a@Already".into(),
                    title: "Already".into(),
                    version: None,
                },
                crate::modpack::PackMod {
                    id: "bmi:a@M1".into(),
                    title: "M1".into(),
                    version: None,
                },
                crate::modpack::PackMod {
                    id: "bmi:a@M2".into(),
                    title: "M2".into(),
                    version: None,
                },
                crate::modpack::PackMod {
                    id: "bmi:a@Unknown".into(),
                    title: "Unknown".into(),
                    version: None,
                },
            ],
        );

        let rep = install_pack(shared_http_client(), mods, &index, &pack, true)
            .await
            .unwrap();
        assert_eq!(rep.not_found, vec!["Unknown"]);
        assert_eq!(rep.installed.len(), 3); // Shared, M1, M2
        assert_eq!(rep.turned_off, vec!["Extra"]);
        let list = list_installed(mods).unwrap();
        let enabled_folders: Vec<String> = list
            .into_iter()
            .filter(|m| m.enabled)
            .map(|m| m.folder)
            .collect();
        assert_eq!(enabled_folders, vec!["Already", "M1", "M2", "Shared"]);

        // Also test batch helper install_mods_parallel
        let batch_tmp = tempfile::tempdir().unwrap();
        let batch_mods = vec![index.mods[0].clone(), index.mods[1].clone()];
        let paths = install_mods_parallel(shared_http_client(), batch_tmp.path(), &batch_mods, 4)
            .await
            .unwrap();
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0].file_name().unwrap(), "Shared");
        assert_eq!(paths[1].file_name().unwrap(), "M1");

        // Case-insensitive folder collision check + wave download error cleanup
        assert!(!folders_distinct_case_insensitive(&[
            "MyMod".to_string(),
            "mymod".to_string()
        ]));
        assert!(folders_distinct_case_insensitive(&[
            "ModA".to_string(),
            "ModB".to_string()
        ]));
        let err_tmp = tempfile::tempdir().unwrap();
        let mut bad_entry = index.mods[0].clone();
        bad_entry.download_url = format!("http://{addr}/does-not-exist.zip");
        assert!(
            install_mods_parallel(
                shared_http_client(),
                err_tmp.path(),
                &[index.mods[1].clone(), bad_entry],
                4
            )
            .await
            .is_err()
        );
        assert!(!err_tmp.path().join(".mm-tmp").exists());

        stop.store(true, Ordering::Relaxed);
        let _ = srv.join();
    }

    #[test]
    #[ignore = "perf benchmark"]
    fn bench_install_hot_paths() {
        use std::io::BufRead;
        use std::net::TcpListener;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::{Duration, Instant};

        // 1. Zip extraction benchmark: 350 files across nested folders (~1.4 MB)
        let mut big_zip_buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut big_zip_buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            let sprite = vec![0x5Au8; 4096];
            let lua = b"return { name = 'joker', cost = 4, rarity = 2 }\n".repeat(40);
            for i in 0..250 {
                let dir = if i % 2 == 0 { "assets/1x" } else { "assets/2x" };
                z.start_file(format!("Repo-main/{dir}/sprite_{i:03}.png"), opts)
                    .unwrap();
                z.write_all(&sprite).unwrap();
            }
            for i in 0..100 {
                z.start_file(format!("Repo-main/items/joker_{i:03}.lua"), opts)
                    .unwrap();
                z.write_all(&lua).unwrap();
            }
            z.start_file("Repo-main/mod.json", opts).unwrap();
            z.write_all(br#"{"id":"BenchMod","main_file":"main.lua"}"#)
                .unwrap();
            z.finish().unwrap();
        }
        let big_zip = big_zip_buf.into_inner();
        let zip_iters = 5;
        let t_zip = Instant::now();
        for i in 0..zip_iters {
            let tmp = tempfile::tempdir().unwrap();
            install_zip(tmp.path(), &format!("Bench_{i}"), &big_zip, &marker()).unwrap();
        }
        let zip_ms = t_zip.elapsed().as_secs_f64() * 1000.0;

        // 2. Installed-mod scanning + dependency/conflict graph benchmarks (80 mods)
        let scan_tmp = tempfile::tempdir().unwrap();
        let mods_dir = scan_tmp.path();
        std::fs::create_dir_all(mods_dir.join("smods")).unwrap();
        for i in 0..80 {
            let folder = format!("Mod_{i:02}");
            let mdir = mods_dir.join(&folder);
            std::fs::create_dir_all(&mdir).unwrap();
            let mk = Marker {
                id: format!("bmi:author@Mod_{i:02}"),
                title: format!("Mod {i:02}"),
                version: "1.0.0".into(),
                source: Source::Bmi,
                installed_at: 1_700_000_000,
            };
            std::fs::write(mdir.join(MARKER), serde_json::to_vec(&mk).unwrap()).unwrap();
            if i % 3 == 0 {
                std::fs::write(mdir.join(IGNORE), b"").unwrap();
            }
            let dep = if i > 0 && i % 5 != 0 {
                format!(r#"["ModId{:02}"]"#, i - 1)
            } else {
                "[]".to_string()
            };
            let conflict = if i == 79 { r#"["ModId01"]"# } else { "[]" };
            std::fs::write(
                mdir.join("mod.json"),
                format!(
                    r#"{{"id":"ModId{i:02}","main_file":"main.lua","dependencies":{dep},"conflicts":{conflict}}}"#
                ),
            )
            .unwrap();
        }

        let scan_iters = 50;
        let t_scan = Instant::now();
        let mut installed = Vec::new();
        for _ in 0..scan_iters {
            installed = list_installed(mods_dir).unwrap();
            std::hint::black_box(&installed);
        }
        let scan_ms = t_scan.elapsed().as_secs_f64() * 1000.0;

        let graph_iters = 20;
        let keep: HashSet<String> = ["Mod_04".to_string(), "Mod_19".to_string()].into();
        let t_deps = Instant::now();
        for _ in 0..graph_iters {
            let res = with_dependencies(&installed, &keep);
            std::hint::black_box(res);
        }
        let deps_ms = t_deps.elapsed().as_secs_f64() * 1000.0;

        let target_path = mods_dir.join("Mod_79");
        let t_conf = Instant::now();
        for _ in 0..graph_iters {
            let res = conflicts_for(&installed, "Mod 79", &target_path);
            std::hint::black_box(res);
        }
        let conf_ms = t_conf.elapsed().as_secs_f64() * 1000.0;

        let t_dup = Instant::now();
        for _ in 0..graph_iters {
            let res = disable_duplicates(mods_dir, "Mod_01").unwrap();
            std::hint::black_box(res);
        }
        let dup_ms = t_dup.elapsed().as_secs_f64() * 1000.0;

        // 3. Multi-mod download + install pipeline benchmark (8 mods via local loopback HTTP with 35ms latency)
        let mut mod_zips: std::collections::HashMap<String, Vec<u8>> =
            std::collections::HashMap::new();
        let mut entries = Vec::new();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        for i in 0..8 {
            let id = format!("bmi:bench@Dep{i}");
            let mut zbuf = Cursor::new(Vec::new());
            {
                let mut z = zip::ZipWriter::new(&mut zbuf);
                let opts = zip::write::SimpleFileOptions::default();
                z.start_file(format!("Dep{i}-main/mod.json"), opts).unwrap();
                z.write_all(
                    format!(r#"{{"id":"BenchDep{i}","main_file":"main.lua"}}"#).as_bytes(),
                )
                .unwrap();
                for f in 0..40 {
                    z.start_file(format!("Dep{i}-main/assets/f_{f}.lua"), opts)
                        .unwrap();
                    z.write_all(&[b'x'; 2048]).unwrap();
                }
                z.finish().unwrap();
            }
            mod_zips.insert(format!("/mod{i}.zip"), zbuf.into_inner());
            let requires = if i == 7 {
                (0..7).map(|d| format!("bmi:bench@Dep{d}")).collect()
            } else {
                vec![]
            };
            entries.push(ModEntry {
                id,
                source: Source::Bmi,
                title: format!("Bench Dep {i}"),
                version: "1.0.0".into(),
                download_url: format!("http://{addr}/mod{i}.zip"),
                folder_name: Some(format!("BenchDep{i}")),
                requires,
                mod_ids: vec![format!("BenchDep{i}")],
                ..Default::default()
            });
        }
        let index = ModIndex {
            generated_at: 0,
            mods: entries.clone(),
        };

        let stop = Arc::new(AtomicBool::new(false));
        let stop_srv = stop.clone();
        let zips_srv = Arc::new(mod_zips);
        listener.set_nonblocking(true).unwrap();
        let server = std::thread::spawn(move || {
            while !stop_srv.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let zips = zips_srv.clone();
                        std::thread::spawn(move || {
                            stream.set_nonblocking(false).unwrap();
                            let mut reader = std::io::BufReader::new(&stream);
                            let mut req_line = String::new();
                            if reader.read_line(&mut req_line).is_ok() {
                                let path = req_line.split_whitespace().nth(1).unwrap_or("");
                                // Drain headers
                                let mut hdr = String::new();
                                while reader.read_line(&mut hdr).is_ok() {
                                    if hdr.trim().is_empty() {
                                        break;
                                    }
                                    hdr.clear();
                                }
                                std::thread::sleep(Duration::from_millis(35));
                                if let Some(body) = zips.get(path) {
                                    let resp = format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        body.len()
                                    );
                                    let _ = stream.write_all(resp.as_bytes());
                                    let _ = stream.write_all(body);
                                } else {
                                    let _ = stream.write_all(
                                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                    );
                                }
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                    Err(_) => break,
                }
            }
        });

        let rt = tokio::runtime::Runtime::new().unwrap();
        let client = crate::http_client();

        let pipe_tmp = tempfile::tempdir().unwrap();
        let t_deps_install = Instant::now();
        let rep = rt
            .block_on(install_with_deps(&client, pipe_tmp.path(), &index, &entries[7]))
            .unwrap();
        let deps_install_ms = t_deps_install.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(rep.installed.len(), 8);

        let pack_tmp = tempfile::tempdir().unwrap();
        let pack = crate::modpack::Modpack::new(
            "BenchPack",
            (0..8)
                .map(|i| crate::modpack::PackMod {
                    id: format!("bmi:bench@Dep{i}"),
                    title: format!("Bench Dep {i}"),
                    version: Some("1.0.0".into()),
                })
                .collect(),
        );
        let t_pack = Instant::now();
        let prep = rt
            .block_on(install_pack(&client, pack_tmp.path(), &index, &pack, false))
            .unwrap();
        let pack_ms = t_pack.elapsed().as_secs_f64() * 1000.0;
        assert_eq!(prep.installed.len(), 8);

        stop.store(true, Ordering::Relaxed);
        let _ = server.join();

        println!(
            "[bench:install] zip_extract={zip_ms:.2}ms ({:.2}ms/op) list_installed={scan_ms:.2}ms ({:.2}ms/op) with_deps={deps_ms:.2}ms ({:.2}ms/op) conflicts={conf_ms:.2}ms ({:.2}ms/op) disable_dups={dup_ms:.2}ms ({:.2}ms/op) install_with_deps_8={deps_install_ms:.2}ms install_pack_8={pack_ms:.2}ms",
            zip_ms / zip_iters as f64,
            scan_ms / scan_iters as f64,
            deps_ms / graph_iters as f64,
            conf_ms / graph_iters as f64,
            dup_ms / graph_iters as f64,
        );
    }
}
