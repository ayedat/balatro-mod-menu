//! Installing, listing, toggling and removing mods in the Mods folder.
//!
//! Each mod we install gets a small `.mm.json` marker so we know where it came
//! from and which version it is. Mods the user dropped in by hand show up too,
//! just without that info. Disabling uses Steamodded's own `.lovelyignore`
//! file, so it matches what the in-game mod menu does.

use std::cmp::Ordering as CmpOrdering;
use std::collections::{HashMap, HashSet};
use std::io::{BufReader, BufWriter, Cursor, Read, Seek, Write};
use std::path::{Component, Path, PathBuf};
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
const NOT_MODS: &[&str] = &["lovely", ".mm-tmp", crate::creator::TEST_MOD_FOLDER];
const MAX_ZIP_ENTRIES: usize = 20_000;
const MAX_ZIP_FILE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ZIP_TOTAL_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(300);

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);
static SHARED_HTTP: OnceLock<reqwest::Client> = OnceLock::new();

/// Process-wide connection-pooled HTTP client with stall and overall timeouts.
pub fn shared_http_client() -> &'static reqwest::Client {
    SHARED_HTTP.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("balatro-mod-menu/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .timeout(Duration::from_secs(300))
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

fn folder_is_smods(folder: &str) -> bool {
    let b = folder.as_bytes();
    let starts = |prefix: &[u8]| {
        b.len() >= prefix.len()
            && b[..prefix.len()]
                .iter()
                .zip(prefix)
                .all(|(a, p)| a.to_ascii_lowercase() == *p)
    };
    starts(b"smods") || starts(b"steamodded")
}

fn unique_tmp_path(mods_dir: &Path, prefix: &str, suffix: &str) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    mods_dir.join(".mm-tmp").join(format!(
        "{prefix}{}-{}-{seq}{suffix}",
        now_unix(),
        std::process::id()
    ))
}

/// Create a directory under `.mm-tmp`, retrying while a concurrent install's
/// `cleanup_empty_tmp_root` removes the (still empty) `.mm-tmp` parent. Without
/// the retry, `create_dir_all` can see `.mm-tmp` exist, then vanish before its
/// `is_dir` check, and fail with `AlreadyExists`.
fn create_tmp_dir(dir: &Path) -> std::io::Result<()> {
    let mut last = None;
    for _ in 0..20 {
        match std::fs::create_dir_all(dir) {
            Ok(()) => return Ok(()),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::AlreadyExists | std::io::ErrorKind::NotFound
                ) =>
            {
                last = Some(e);
                std::thread::yield_now();
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("could not create temp folder")))
}

/// `File::create` for a file directly under `.mm-tmp`, with the same retry.
fn create_tmp_file(path: &Path) -> std::io::Result<std::fs::File> {
    for _ in 0..8 {
        if let Some(parent) = path.parent() {
            create_tmp_dir(parent)?;
        }
        match std::fs::File::create(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            other => return other,
        }
    }
    std::fs::File::create(path)
}

fn cleanup_empty_tmp_root(mods_dir: &Path) {
    // Non-recursive remove_dir succeeds only when no other concurrent install uses .mm-tmp.
    let _ = std::fs::remove_dir(mods_dir.join(".mm-tmp"));
}

fn validate_download_url(url: &str) -> Result<reqwest::Url> {
    let parsed = reqwest::Url::parse(url.trim()).map_err(|_| Error::msg("invalid download link"))?;
    if !matches!(parsed.scheme(), "https" | "http") || parsed.host_str().is_none() {
        return Err(Error::msg("invalid download link"));
    }
    Ok(parsed)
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

/// Validate a mod folder name and resolve it as a direct child of `mods_dir`.
fn validate_mod_folder(mods_dir: &Path, folder: &str) -> Result<PathBuf> {
    let mut comps = Path::new(folder).components();
    let single_normal = matches!(
        (comps.next(), comps.next()),
        (Some(Component::Normal(_)), None)
    );
    let lower = folder.to_ascii_lowercase();
    let ok = !folder.is_empty()
        && single_normal
        && !folder.contains(['/', '\\', ':', '\0'])
        && !folder.starts_with('.')
        && !NOT_MODS.contains(&lower.as_str())
        && !crate::is_windows_reserved_name(folder);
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
    let raw = m.folder_name.as_deref().unwrap_or(m.title.as_str());
    let mut clean = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') {
            clean.push(c);
        } else {
            clean.push('_');
        }
    }
    let trimmed = clean.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if trimmed.is_empty() {
        return "mod".into();
    }
    let reserved = NOT_MODS.iter().any(|n| trimmed.eq_ignore_ascii_case(n))
        || crate::is_windows_reserved_name(trimmed);
    if reserved {
        format!("{trimmed}_mod")
    } else if trimmed.len() == clean.len() {
        clean
    } else {
        trimmed.to_owned()
    }
}

pub async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let parsed = validate_download_url(url)?;
    let mut r = client
        .get(parsed)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await?
        .error_for_status()?;
    if let Some(len) = r.content_length()
        && len > MAX_DOWNLOAD_BYTES
    {
        return Err(Error::msg("download is too large"));
    }
    let mut out = Vec::new();
    while let Some(chunk) = r.chunk().await? {
        if (out.len() as u64).saturating_add(chunk.len() as u64) > MAX_DOWNLOAD_BYTES {
            return Err(Error::msg("download is too large"));
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

/// Stream a download directly to `dest` on disk using a buffered writer on a
/// blocking thread, avoiding buffering large mod archives in RAM.
pub async fn download_to_file(client: &reqwest::Client, url: &str, dest: &Path) -> Result<u64> {
    let parsed = validate_download_url(url)?;
    let mut resp = client
        .get(parsed)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await?
        .error_for_status()?;
    if let Some(len) = resp.content_length()
        && len > MAX_DOWNLOAD_BYTES
    {
        return Err(Error::msg("download is too large"));
    }
    let dest_owned = dest.to_path_buf();
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
    let writer = tokio::task::spawn_blocking(move || -> Result<u64> {
        let file = create_tmp_file(&dest_owned)?;
        let mut out = BufWriter::with_capacity(IO_BUF_SIZE, file);
        let mut total: u64 = 0;
        while let Some(chunk) = rx.blocking_recv() {
            let next = total.saturating_add(chunk.len() as u64);
            if next > MAX_DOWNLOAD_BYTES {
                return Err(Error::msg("download is too large"));
            }
            out.write_all(&chunk)?;
            total = next;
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

/// Validate a raw zip entry path across Unix and Windows rules, returning a
/// safe relative path or `None` if the entry should be skipped.
fn safe_zip_path(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() || raw.contains('\0') || raw.starts_with('/') || raw.starts_with('\\') {
        return None;
    }
    let normalized = raw.replace('\\', "/");
    let mut rel = PathBuf::new();
    for seg in normalized.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".."
            || seg == "__MACOSX"
            || seg.contains(':')
            || crate::is_windows_reserved_name(seg)
        {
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

fn copy_capped(src: &mut impl Read, dst: &mut impl Write, buf: &mut [u8], max: u64) -> std::io::Result<u64> {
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
        if total.saturating_add(n as u64) > max {
            return Ok(max.saturating_add(1));
        }
        dst.write_all(&buf[..n])?;
        total += n as u64;
    }
}

fn extract_zip_reader_with_limits<R: Read + Seek>(
    reader: R,
    dest: &Path,
    max_entries: usize,
    max_file_bytes: u64,
    max_total_bytes: u64,
) -> Result<()> {
    let mut zip = zip::ZipArchive::new(reader)?;
    if zip.len() > max_entries {
        return Err(Error::msg("archive has too many files"));
    }
    std::fs::create_dir_all(dest)?;
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();
    created_dirs.insert(dest.to_path_buf());
    let mut copy_buf = vec![0u8; IO_BUF_SIZE];
    let mut total_written: u64 = 0;

    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_symlink() || f.unix_mode().is_some_and(|m| (m & 0o170000) == 0o120000) {
            continue;
        }
        let rel = {
            let Ok(name) = f.name() else {
                continue;
            };
            let Some(rel) = safe_zip_path(name.as_ref()) else {
                continue;
            };
            rel
        };
        let out = dest.join(&rel);
        if !out.starts_with(dest) {
            continue;
        }
        if f.is_dir() {
            if created_dirs.insert(out.clone()) {
                std::fs::create_dir_all(&out)?;
            }
            continue;
        }
        if f.size() > max_file_bytes {
            return Err(Error::msg("archive contains an oversized file"));
        }
        if let Some(parent) = out.parent()
            && created_dirs.insert(parent.to_path_buf())
        {
            std::fs::create_dir_all(parent)?;
        }
        let remaining = max_total_bytes.saturating_sub(total_written);
        let limit = max_file_bytes.min(remaining);
        let mut file = std::fs::File::create(&out)?;
        let written = copy_capped(&mut f, &mut file, &mut copy_buf, limit)?;
        if written > limit {
            return Err(Error::msg("archive is too large"));
        }
        total_written = total_written
            .checked_add(written)
            .ok_or_else(|| Error::msg("archive is too large"))?;
    }
    Ok(())
}

#[cfg(test)]
fn extract_zip_with_limits(
    bytes: &[u8],
    dest: &Path,
    max_entries: usize,
    max_file_bytes: u64,
    max_total_bytes: u64,
) -> Result<()> {
    extract_zip_reader_with_limits(
        Cursor::new(bytes),
        dest,
        max_entries,
        max_file_bytes,
        max_total_bytes,
    )
}

fn extract_zip_reader<R: Read + Seek>(reader: R, dest: &Path) -> Result<()> {
    extract_zip_reader_with_limits(
        reader,
        dest,
        MAX_ZIP_ENTRIES,
        MAX_ZIP_FILE_BYTES,
        MAX_ZIP_TOTAL_BYTES,
    )
}

/// Github "download zip" archives wrap everything in one folder (`repo-main/`).
/// Walk down through single wrapper folders to the real mod root.
/// A top-level `lovely/` directory is the mod root for lovely-only patches, not a wrapper.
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
            let name = e.file_name();
            let is_dir = e
                .file_type()
                .map(|t| {
                    if t.is_symlink() {
                        e.path().is_dir()
                    } else {
                        t.is_dir()
                    }
                })
                .unwrap_or_else(|_| e.path().is_dir());
            if is_dir {
                if name.to_string_lossy().eq_ignore_ascii_case("lovely") {
                    return Ok(cur);
                }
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
    let target = validate_mod_folder(mods_dir, folder)?;
    std::fs::create_dir_all(mods_dir)?;
    let tmp = unique_tmp_path(mods_dir, "extract-", "");
    let backup = unique_tmp_path(mods_dir, "bak-", "");
    create_tmp_dir(&tmp)?;
    let result = (|| {
        extract_zip_reader(reader, &tmp)?;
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
    cleanup_empty_tmp_root(mods_dir);
    result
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
    validate_download_url(&m.download_url)?;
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
            .map(|t| {
                if t.is_symlink() {
                    path.is_dir()
                } else {
                    t.is_dir()
                }
            })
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

fn mod_matches_entry(m: &InstalledMod, names: &HashSet<String>, dep: &ModEntry) -> bool {
    if dep.id == crate::index::TALISMAN_ID {
        return names.contains("amulet");
    }
    if m.id() == Some(dep.id.as_str()) {
        return true;
    }
    let fn_key = norm(&folder_name_for(dep));
    let title_key = norm(&dep.title);
    (!fn_key.is_empty() && names.contains(&fn_key))
        || (!title_key.is_empty() && names.contains(&title_key))
        || dep.mod_ids.iter().any(|i| {
            let k = norm(i);
            !k.is_empty() && names.contains(&k)
        })
}

/// Is something enabled that satisfies this dependency already there? Handles hand-installed
/// copies too: `have` is [`crate::manifest::installed_names`] of the Mods folder.
pub fn is_satisfied(installed: &[InstalledMod], have: &HashSet<String>, dep: &ModEntry) -> bool {
    // old Talisman is deprecated and mods like Cryptid now need Amulet, its
    // fork, so only Amulet counts for the Talisman entry
    if dep.id == crate::index::TALISMAN_ID {
        return have.contains("amulet");
    }
    let fn_key = norm(&folder_name_for(dep));
    let title_key = norm(&dep.title);
    installed
        .iter()
        .any(|m| m.enabled && m.id() == Some(dep.id.as_str()))
        || (!fn_key.is_empty() && have.contains(&fn_key))
        || (!title_key.is_empty() && have.contains(&title_key))
        || dep.mod_ids.iter().any(|i| {
            let k = norm(i);
            !k.is_empty() && have.contains(&k)
        })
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

fn id_set(man: &Manifest) -> HashSet<String> {
    man.ids()
        .into_iter()
        .map(|i| norm(&i))
        .filter(|s| !s.is_empty())
        .collect()
}

/// Turn off other installed mods that are the same mod as the one just put in
/// `folder` (same id, or overlapping provided ids). Returns their folders.
pub fn disable_duplicates(mods_dir: &Path, folder: &str) -> Result<Vec<String>> {
    let installed = list_installed(mods_dir)?;
    let Some(new_mod) = installed.iter().find(|m| m.folder == folder) else {
        return Ok(vec![]);
    };
    if !new_mod.enabled {
        return Ok(vec![]);
    }
    let Some(new) = manifest::find_manifest(&new_mod.path) else {
        return Ok(vec![]);
    };
    let new_ids = id_set(&new);
    if new_ids.is_empty() {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    for m in installed.iter().filter(|m| m.folder != folder && m.enabled) {
        let Some(other) = manifest::find_manifest(&m.path) else {
            continue;
        };
        if !new_ids.is_disjoint(&id_set(&other)) {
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
    names: HashMap<PathBuf, HashSet<String>>,
    /// Normalized names of *enabled* mods only. Disabled mods do not satisfy deps.
    have: HashSet<String>,
    id_to_folder: HashMap<String, String>,
}

impl InstalledCache {
    fn load(mods_dir: &Path) -> Result<Self> {
        let installed = list_installed(mods_dir)?;
        let mut manifests = HashMap::with_capacity(installed.len());
        let mut names = HashMap::with_capacity(installed.len());
        let mut have = HashSet::with_capacity(installed.len() * 3);
        let mut id_to_folder = HashMap::with_capacity(installed.len());
        for m in &installed {
            if let Some(mk) = &m.marker {
                id_to_folder.insert(mk.id.clone(), m.folder.clone());
            }
            let man = manifest::find_manifest(&m.path);
            let n = names_of_with_manifest(m, man.as_ref());
            if m.enabled {
                have.extend(n.iter().cloned());
            }
            names.insert(m.path.clone(), n);
            manifests.insert(m.path.clone(), man);
        }
        Ok(Self {
            installed,
            manifests,
            names,
            have,
            id_to_folder,
        })
    }

    fn rebuild_have(&mut self) {
        self.have.clear();
        for m in &self.installed {
            if !m.enabled {
                continue;
            }
            if let Some(n) = self.names.get(&m.path) {
                self.have.extend(n.iter().cloned());
            }
        }
    }

    fn record_installed(&mut self, path: PathBuf, folder: String, marker: Marker) -> Option<Manifest> {
        let enabled = !path.join(IGNORE).exists();
        self.id_to_folder.insert(marker.id.clone(), folder.clone());
        let im = InstalledMod {
            folder: folder.clone(),
            path: path.clone(),
            enabled,
            marker: Some(marker),
        };
        let man = manifest::find_manifest(&path);
        let n = names_of_with_manifest(&im, man.as_ref());
        self.names.insert(path.clone(), n);
        self.manifests.insert(path.clone(), man.clone());
        if let Some(slot) = self.installed.iter_mut().find(|m| m.folder == folder) {
            *slot = im;
        } else {
            self.installed.push(im);
            self.installed
                .sort_by(|a, b| cmp_case_insensitive(&a.folder, &b.folder));
        }
        self.rebuild_have();
        man
    }

    fn disable_duplicates(&mut self, mods_dir: &Path, folder: &str) -> Result<Vec<String>> {
        let Some(new_mod) = self.installed.iter().find(|m| m.folder == folder) else {
            return Ok(vec![]);
        };
        if !new_mod.enabled {
            return Ok(vec![]);
        }
        let path = new_mod.path.clone();
        let Some(new) = self.manifests.get(&path).and_then(|m| m.as_ref()) else {
            return Ok(vec![]);
        };
        let new_ids = id_set(new);
        if new_ids.is_empty() {
            return Ok(vec![]);
        }
        let mut to_disable = Vec::new();
        for m in &self.installed {
            if m.folder == folder || !m.enabled {
                continue;
            }
            let Some(other) = self.manifests.get(&m.path).and_then(|o| o.as_ref()) else {
                continue;
            };
            if !new_ids.is_disjoint(&id_set(other)) {
                to_disable.push(m.folder.clone());
            }
        }
        for f in &to_disable {
            set_enabled(mods_dir, f, false)?;
            if let Some(m) = self.installed.iter_mut().find(|m| m.folder == *f) {
                m.enabled = false;
            }
        }
        if !to_disable.is_empty() {
            self.rebuild_have();
        }
        Ok(to_disable)
    }

    fn conflicts_for(&self, title: &str, path: &Path) -> Vec<String> {
        let Some(me) = self.installed.iter().find(|m| m.path == path) else {
            return vec![];
        };
        if !me.enabled {
            return vec![];
        }
        let my_man = self.manifests.get(path).and_then(|m| m.as_ref());
        let Some(my_names) = self.names.get(path) else {
            return vec![];
        };
        let my_version = mod_version(me, my_man);
        let my_specs = conflict_specs(my_man);
        let mut out = Vec::new();
        for other in self.installed.iter().filter(|m| m.enabled && m.path != path) {
            let other_man = self.manifests.get(&other.path).and_then(|m| m.as_ref());
            let Some(their_names) = self.names.get(&other.path) else {
                continue;
            };
            let their_version = mod_version(other, other_man);
            let theirs = conflict_specs(other_man);
            if conflicts_match(&my_specs, their_names, their_version.as_deref())
                || conflicts_match(&theirs, my_names, my_version.as_deref())
            {
                let other_title = other
                    .marker
                    .as_ref()
                    .map(|m| m.title.as_str())
                    .unwrap_or(other.folder.as_str());
                out.push(format!("{title} doesn't work with {other_title}"));
            }
        }
        out.extend(crate::clash::clashes_for(&self.installed, title, path));
        out
    }
}

fn names_of_with_manifest(m: &InstalledMod, man: Option<&Manifest>) -> HashSet<String> {
    let mut out = HashSet::with_capacity(4);
    let mut insert = |s: &str| {
        let k = norm(s);
        if !k.is_empty() {
            out.insert(k);
        }
    };
    insert(&m.folder);
    if let Some(mk) = &m.marker {
        insert(&mk.title);
    }
    if let Some(man) = man {
        for id in man.ids() {
            insert(&id);
        }
    }
    if folder_is_smods(&m.folder) {
        out.insert("steamodded".into());
    }
    out
}

fn mod_version(m: &InstalledMod, man: Option<&Manifest>) -> Option<String> {
    man.map(|x| x.version.trim())
        .filter(|v| !v.is_empty())
        .map(str::to_string)
        .or_else(|| {
            m.marker
                .as_ref()
                .map(|mk| mk.version.trim())
                .filter(|v| !v.is_empty())
                .map(str::to_string)
        })
}

fn conflict_specs(man: Option<&Manifest>) -> Vec<(String, Option<String>)> {
    man.map(|m| m.conflicts.iter().flat_map(|c| manifest::dep_specs(c)).collect())
        .unwrap_or_default()
}

fn conflicts_match(
    specs: &[(String, Option<String>)],
    target_names: &HashSet<String>,
    target_version: Option<&str>,
) -> bool {
    specs.iter().any(|(name, constraint)| {
        let key = norm(name);
        if key.is_empty() || !target_names.contains(&key) {
            return false;
        }
        match (constraint.as_deref(), target_version) {
            (Some(c), Some(v)) => manifest::version_matches(v, c).unwrap_or(true),
            _ => true,
        }
    })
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
        let mut wave: Vec<ModEntry> = Vec::new();
        let mut in_wave: HashSet<String> = HashSet::new();
        let mut stack: Vec<(ModEntry, bool)> = pending.drain(..).rev().map(|e| (e, false)).collect();

        while let Some((m, ready)) = stack.pop() {
            if done.contains(&m.id) || in_wave.contains(&m.id) {
                continue;
            }
            let is_forced = force_targets.contains(&m.id);
            if !is_forced && is_satisfied(&cache.installed, &cache.have, &m) {
                done.insert(m.id.clone());
                continue;
            }
            // Already on disk but disabled: turn it back on instead of downloading again.
            if !is_forced {
                let disabled_idx = {
                    let installed = &cache.installed;
                    let names = &cache.names;
                    (0..installed.len()).find(|&i| {
                        let inst = &installed[i];
                        !inst.enabled
                            && names
                                .get(&inst.path)
                                .is_some_and(|n| mod_matches_entry(inst, n, &m))
                    })
                };
                if let Some(idx) = disabled_idx {
                    let folder = cache.installed[idx].folder.clone();
                    let path = cache.installed[idx].path.clone();
                    let title = m.title.clone();
                    let id = m.id.clone();
                    set_enabled(mods_dir, &folder, true)?;
                    cache.installed[idx].enabled = true;
                    cache.rebuild_have();
                    done.insert(id);
                    for f in cache.disable_duplicates(mods_dir, &folder)? {
                        if !report.replaced.contains(&f) {
                            report.replaced.push(f);
                        }
                    }
                    for c in cache.conflicts_for(&title, &path) {
                        if !report.conflicts.contains(&c) {
                            report.conflicts.push(c);
                        }
                    }
                    if let Some(man) = cache.manifests.get(&path).cloned().flatten() {
                        let chk = manifest::check_deps(&man.dependencies, &cache.have, index);
                        add_missing(&mut report, chk.missing);
                        for dep_id in chk.install {
                            if !done.contains(&dep_id)
                                && let Some(e) = index.get(&dep_id)
                            {
                                stack.push((e.clone(), false));
                            }
                        }
                    }
                    continue;
                }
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

        let tmp_root = mods_dir.join(".mm-tmp");
        tokio::task::spawn_blocking(move || std::fs::create_dir_all(&tmp_root))
            .await
            .map_err(|e| Error::msg(e.to_string()))??;

        let zip_paths = download_wave(client, mods_dir, &wave, DEFAULT_DOWNLOAD_CONCURRENCY).await?;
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
    let Some(me_idx) = installed.iter().position(|m| m.path == path) else {
        return vec![];
    };
    if !installed[me_idx].enabled {
        return vec![];
    }
    struct Info {
        title: String,
        names: HashSet<String>,
        version: Option<String>,
        specs: Vec<(String, Option<String>)>,
    }
    let infos: Vec<Option<Info>> = installed
        .iter()
        .map(|m| {
            if !m.enabled {
                return None;
            }
            let man = manifest::find_manifest(&m.path);
            Some(Info {
                title: m
                    .marker
                    .as_ref()
                    .map(|mk| mk.title.clone())
                    .unwrap_or_else(|| m.folder.clone()),
                names: names_of_with_manifest(m, man.as_ref()),
                version: mod_version(m, man.as_ref()),
                specs: conflict_specs(man.as_ref()),
            })
        })
        .collect();
    let my = infos[me_idx].as_ref().expect("enabled mod");
    let mut out = Vec::new();
    for (i, other) in infos.iter().enumerate() {
        if i == me_idx {
            continue;
        }
        let Some(other) = other else {
            continue;
        };
        if conflicts_match(&my.specs, &other.names, other.version.as_deref())
            || conflicts_match(&other.specs, &my.names, my.version.as_deref())
        {
            out.push(format!("{title} doesn't work with {}", other.title));
        }
    }
    out.extend(crate::clash::clashes_for(installed, title, path));
    out
}

/// Turned-on mods that clash with `entry` before it's installed, in both
/// directions: the entry's own `conflicts` (from the index) and every installed
/// mod's manifest `conflicts` that name it. Returns the clashing mods' titles.
pub fn conflicts_before_install(installed: &[InstalledMod], entry: &crate::model::ModEntry) -> Vec<String> {
    let mut entry_names: HashSet<String> = HashSet::new();
    for s in [Some(entry.title.as_str()), entry.folder_name.as_deref()]
        .into_iter()
        .flatten()
        .chain(entry.mod_ids.iter().map(String::as_str))
    {
        let k = norm(s);
        if !k.is_empty() {
            entry_names.insert(k);
        }
    }
    let entry_specs: Vec<(String, Option<String>)> =
        entry.conflicts.iter().flat_map(|c| manifest::dep_specs(c)).collect();
    let entry_version = (!entry.version.trim().is_empty()).then(|| entry.version.trim().to_string());
    let mut out: Vec<String> = Vec::new();
    for m in installed.iter().filter(|m| m.enabled) {
        // reinstalling or updating the same mod isn't a clash
        if m.marker.as_ref().is_some_and(|mk| mk.id == entry.id) {
            continue;
        }
        let man = manifest::find_manifest(&m.path);
        let names = names_of_with_manifest(m, man.as_ref());
        if !names.is_disjoint(&entry_names) {
            continue;
        }
        let version = mod_version(m, man.as_ref());
        let theirs = conflict_specs(man.as_ref());
        if conflicts_match(&entry_specs, &names, version.as_deref())
            || conflicts_match(&theirs, &entry_names, entry_version.as_deref())
        {
            let title = m
                .marker
                .as_ref()
                .map(|mk| mk.title.clone())
                .or_else(|| man.as_ref().map(|x| x.name.clone()).filter(|n| !n.is_empty()))
                .unwrap_or_else(|| m.folder.clone());
            if !out.contains(&title) {
                out.push(title);
            }
        }
    }
    out
}

/// `keep` plus every installed mod they depend on (and what those depend on).
/// One manifest pass builds a reverse name map; each OR-group still picks a single
/// provider (enabled over disabled, Amulet over old Talisman).
pub fn with_dependencies(installed: &[InstalledMod], keep: &HashSet<String>) -> HashSet<String> {
    if keep.is_empty() || installed.is_empty() {
        return keep.clone();
    }
    let manifests: Vec<Option<Manifest>> = installed
        .iter()
        .map(|m| manifest::find_manifest(&m.path))
        .collect();
    let mut names: Vec<HashSet<String>> = Vec::with_capacity(installed.len());
    let mut name_to_indices: HashMap<String, Vec<usize>> =
        HashMap::with_capacity(installed.len() * 3);
    for (idx, (m, man)) in installed.iter().zip(manifests.iter()).enumerate() {
        let n = names_of_with_manifest(m, man.as_ref());
        for name in &n {
            name_to_indices.entry(name.clone()).or_default().push(idx);
        }
        names.push(n);
    }

    let pick_provider = |alts: &[String], out: &HashSet<String>| -> Option<String> {
        if alts.is_empty() {
            return None;
        }
        let mut idxs = Vec::new();
        for a in alts {
            if let Some(list) = name_to_indices.get(a) {
                idxs.extend(list.iter().copied());
            }
        }
        if idxs.is_empty() {
            return None;
        }
        idxs.sort_unstable();
        idxs.dedup();
        if idxs.iter().any(|&i| out.contains(&installed[i].folder)) {
            return None;
        }
        let prefers_amulet = alts.iter().any(|a| a == "talisman" || a == "amulet");
        idxs.into_iter()
            .min_by_key(|&i| {
                let is_amulet = prefers_amulet && names[i].contains("amulet");
                (!installed[i].enabled, !is_amulet)
            })
            .map(|i| installed[i].folder.clone())
    };

    let mut out = keep.clone();
    loop {
        let mut to_add: Vec<String> = Vec::new();
        let mut any_in = false;
        for (idx, man) in manifests.iter().enumerate() {
            if !out.contains(&installed[idx].folder) {
                continue;
            }
            any_in = true;
            let Some(man) = man else {
                continue;
            };
            for d in &man.dependencies {
                let alts: Vec<String> = manifest::dep_alternatives(d)
                    .into_iter()
                    .map(|a| norm(&a))
                    .filter(|a| !a.is_empty())
                    .collect();
                if let Some(folder) = pick_provider(&alts, &out) {
                    to_add.push(folder);
                }
            }
        }
        if any_in && let Some(folder) = pick_provider(&["steamodded".to_string()], &out) {
            to_add.push(folder);
        }
        let before = out.len();
        out.extend(to_add);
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
    let mut resolved_ids: HashSet<String> = pack.mods.iter().map(|m| m.id.clone()).collect();
    let mut resolved: Vec<ModEntry> = Vec::with_capacity(pack.mods.len());
    for pm in &pack.mods {
        match crate::modpack::resolve(index, pm) {
            Some(entry) => {
                let entry = entry.into_owned();
                resolved_ids.insert(entry.id.clone());
                resolved.push(entry);
            }
            None => report.not_found.push(pm.title.clone()),
        }
    }

    let mods_dir_load = mods_dir.to_path_buf();
    let mut cache = tokio::task::spawn_blocking(move || InstalledCache::load(&mods_dir_load))
        .await
        .map_err(|e| Error::msg(e.to_string()))??;

    let mut to_enable: Vec<String> = Vec::new();
    let mut to_install: Vec<ModEntry> = Vec::new();
    let mut seen_install_ids: HashSet<String> = HashSet::new();
    for entry in resolved {
        if let Some(idx) = cache
            .installed
            .iter()
            .position(|m| m.id() == Some(entry.id.as_str()))
        {
            let folder = cache.installed[idx].folder.clone();
            if !cache.installed[idx].enabled {
                to_enable.push(folder.clone());
            }
            if !exclusive {
                let needed = with_dependencies(&cache.installed, &[folder].into());
                for m in &cache.installed {
                    if !m.enabled && needed.contains(&m.folder) && !to_enable.contains(&m.folder) {
                        to_enable.push(m.folder.clone());
                    }
                }
            }
            continue;
        }
        if seen_install_ids.insert(entry.id.clone()) {
            to_install.push(entry);
        }
    }

    if !to_enable.is_empty() {
        let mods_dir_en = mods_dir.to_path_buf();
        let folders = to_enable.clone();
        tokio::task::spawn_blocking(move || -> Result<()> {
            for folder in folders {
                set_enabled(&mods_dir_en, &folder, true)?;
            }
            Ok(())
        })
        .await
        .map_err(|e| Error::msg(e.to_string()))??;
        for folder in &to_enable {
            if let Some(m) = cache.installed.iter_mut().find(|m| m.folder == *folder) {
                m.enabled = true;
            }
        }
        cache.rebuild_have();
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
        let keep: HashSet<String> = cache
            .installed
            .iter()
            .filter(|m| m.id().is_some_and(|id| resolved_ids.contains(id)))
            .map(|m| m.folder.clone())
            .collect();
        let mods_dir_ex = mods_dir.to_path_buf();
        report.turned_off = tokio::task::spawn_blocking(move || enable_only(&mods_dir_ex, &keep))
            .await
            .map_err(|e| Error::msg(e.to_string()))??;
    }
    Ok(report)
}

/// A mod from a link the user pasted: a github repo or a direct .zip.
pub fn entry_from_url(url: &str) -> Result<ModEntry> {
    let url = url.trim().trim_end_matches('/');
    let parsed = reqwest::Url::parse(url).map_err(|_| {
        Error::msg("paste a full https:// link to a github repo or a .zip file")
    })?;
    if parsed.scheme() != "https" || parsed.host_str().is_none_or(str::is_empty) {
        return Err(Error::msg(
            "paste a full https:// link to a github repo or a .zip file",
        ));
    }
    let path = parsed.path();
    let is_zip = path.len() >= 4 && path[path.len() - 4..].eq_ignore_ascii_case(".zip");
    if let Some((owner, repo)) = crate::github::parse_repo(url)
        && !is_zip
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
    if is_zip {
        let file = path.rsplit('/').next().unwrap_or("");
        let name = if file.len() >= 4 && file[file.len() - 4..].eq_ignore_ascii_case(".zip") {
            &file[..file.len() - 4]
        } else {
            ""
        };
        if name.trim().is_empty() {
            return Err(Error::msg(
                "that doesn't look like a github repo or a .zip link",
            ));
        }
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
    use std::collections::HashMap;
    use std::io::Write;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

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
        assert!(extract_zip_with_limits(&bomb, tmp.path(), 100, 1024, 100_000).is_err());
        let multi = zip_with(&[("a.lua", "123456"), ("b.lua", "123456")]);
        let tmp2 = tempfile::tempdir().unwrap();
        assert!(extract_zip_with_limits(&multi, tmp2.path(), 100, 10, 10).is_err());
        let tmp3 = tempfile::tempdir().unwrap();
        assert!(extract_zip_with_limits(&multi, tmp3.path(), 1, 100, 100).is_err());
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

        for bad in ["", ".", "..", "a/b", "a\\b", "lovely", "Lovely", ".mm-tmp", ".hidden", "C:foo"]
        {
            assert!(
                install_zip(&mods, bad, &z, &marker()).is_err(),
                "install_zip must reject folder {bad:?}"
            );
        }
        assert!(
            mods.join("lovely/log.txt").exists(),
            "lovely dir must not be deleted"
        );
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
        assert_ne!(
            folder_name_for(&mk("nul.mod")).to_ascii_lowercase(),
            "nul.mod"
        );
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

    #[test]
    fn disable_duplicates_catches_shared_provides_and_ignores_disabled_new_mod() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        for (folder, json) in [
            (
                "ForkA",
                r#"{"id":"ForkA","main_file":"a.lua","provides":["SharedLib"]}"#,
            ),
            (
                "ForkB",
                r#"{"id":"ForkB","main_file":"b.lua","provides":["SharedLib"]}"#,
            ),
        ] {
            std::fs::create_dir_all(mods.join(folder)).unwrap();
            std::fs::write(mods.join(folder).join("m.json"), json).unwrap();
        }
        set_enabled(mods, "ForkB", false).unwrap();
        assert!(disable_duplicates(mods, "ForkB").unwrap().is_empty());
        assert!(!mods.join("ForkA").join(IGNORE).exists());

        set_enabled(mods, "ForkB", true).unwrap();
        assert_eq!(disable_duplicates(mods, "ForkB").unwrap(), vec!["ForkA"]);
        assert!(mods.join("ForkA").join(IGNORE).exists());
    }

    #[test]
    fn enable_only_does_not_reenable_disabled_old_talisman_when_amulet_active() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        for (folder, json) in [
            ("OldTalisman", r#"{"id":"Talisman","main_file":"t.lua"}"#),
            (
                "Amulet",
                r#"{"id":"Amulet","main_file":"a.lua","provides":["Talisman"]}"#,
            ),
            (
                "Cryptid",
                r#"{"id":"Cryptid","main_file":"c.lua","dependencies":["Talisman (>=2)"]}"#,
            ),
        ] {
            std::fs::create_dir_all(mods.join(folder)).unwrap();
            std::fs::write(mods.join(folder).join("m.json"), json).unwrap();
        }
        set_enabled(mods, "OldTalisman", false).unwrap();
        enable_only(mods, &["Cryptid".to_string()].into()).unwrap();
        assert!(
            mods.join("OldTalisman").join(IGNORE).exists(),
            "OldTalisman must stay disabled"
        );
        assert!(
            !mods.join("Amulet").join(IGNORE).exists(),
            "Amulet must remain enabled"
        );
    }

    #[test]
    fn conflicts_before_install_checks_both_directions() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        std::fs::create_dir_all(mods.join("Hater")).unwrap();
        std::fs::write(
            mods.join("Hater/m.json"),
            r#"{"id":"Hater","name":"Hater","main_file":"h.lua","conflicts":["NewThing (<<2.0)"]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(mods.join("Calm")).unwrap();
        std::fs::write(mods.join("Calm/m.json"), r#"{"id":"Calm","main_file":"c.lua"}"#).unwrap();
        let installed = list_installed(mods).unwrap();
        let mut e = crate::model::ModEntry {
            id: "ts:x-NewThing".into(),
            title: "New Thing".into(),
            version: "1.5.0".into(),
            mod_ids: vec!["NewThing".into()],
            ..Default::default()
        };
        assert_eq!(conflicts_before_install(&installed, &e), vec!["Hater"]);
        e.version = "2.1.0".into();
        assert!(conflicts_before_install(&installed, &e).is_empty());
        e.conflicts = vec!["Calm".into()];
        assert_eq!(conflicts_before_install(&installed, &e), vec!["Calm"]);
    }

    #[test]
    fn versioned_conflicts_respect_installed_version() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        std::fs::create_dir_all(mods.join("ModA")).unwrap();
        std::fs::write(
            mods.join("ModA/m.json"),
            r#"{"id":"ModA","main_file":"a.lua","version":"1.0.0","conflicts":["ModB (<=1.5.0)"]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(mods.join("ModB")).unwrap();
        std::fs::write(
            mods.join("ModB/m.json"),
            r#"{"id":"ModB","main_file":"b.lua","version":"2.0.0"}"#,
        )
        .unwrap();
        let all = list_installed(mods).unwrap();
        assert!(
            conflicts_for(&all, "ModA", &mods.join("ModA")).is_empty(),
            "ModB 2.0.0 should not trigger conflict <=1.5.0"
        );
        std::fs::write(
            mods.join("ModB/m.json"),
            r#"{"id":"ModB","main_file":"b.lua","version":"1.2.0"}"#,
        )
        .unwrap();
        let all = list_installed(mods).unwrap();
        assert_eq!(
            conflicts_for(&all, "ModA", &mods.join("ModA")),
            vec!["ModA doesn't work with ModB"]
        );
    }

    #[test]
    fn with_dependencies_handles_cycles_and_or_alternatives_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        for (folder, json) in [
            (
                "ModA",
                r#"{"id":"ModA","main_file":"a.lua","dependencies":["ModB","Opt1 | Opt2"]}"#,
            ),
            (
                "ModB",
                r#"{"id":"ModB","main_file":"b.lua","dependencies":["ModA"]}"#,
            ),
            ("Opt1", r#"{"id":"Opt1","main_file":"1.lua"}"#),
            ("Opt2", r#"{"id":"Opt2","main_file":"2.lua"}"#),
        ] {
            std::fs::create_dir_all(mods.join(folder)).unwrap();
            std::fs::write(mods.join(folder).join("m.json"), json).unwrap();
        }
        set_enabled(mods, "Opt1", false).unwrap();
        let installed = list_installed(mods).unwrap();
        let kept = with_dependencies(&installed, &["ModA".to_string()].into());
        assert!(kept.contains("ModA"));
        assert!(kept.contains("ModB"));
        assert!(kept.contains("Opt2"));
        assert!(
            !kept.contains("Opt1"),
            "should not turn on disabled OR-alternative"
        );
    }

    #[test]
    fn is_satisfied_ignores_disabled_mod_by_id() {
        let tmp = tempfile::tempdir().unwrap();
        let mods = tmp.path();
        let z = zip_with(&[("m/main.lua", "x")]);
        install_zip(mods, "Dep", &z, &marker()).unwrap();
        set_enabled(mods, "Dep", false).unwrap();
        let installed = list_installed(mods).unwrap();
        let have = manifest::installed_names(&installed);
        let dep = ModEntry {
            id: "bmi:a@b".into(),
            title: "B".into(),
            ..Default::default()
        };
        assert!(!is_satisfied(&installed, &have, &dep));
        set_enabled(mods, "Dep", true).unwrap();
        let installed = list_installed(mods).unwrap();
        let have = manifest::installed_names(&installed);
        assert!(is_satisfied(&installed, &have, &dep));
    }

    #[test]
    fn entry_from_url_handles_github_zip_queries_mixed_case_and_rejects_bad_urls() {
        let gh_zip = entry_from_url(
            "https://github.com/Foo/Bar/releases/download/v1/mod.zip?raw=1",
        )
        .unwrap();
        assert_eq!(
            gh_zip.download_url,
            "https://github.com/Foo/Bar/releases/download/v1/mod.zip?raw=1"
        );
        assert_eq!(gh_zip.folder_name.as_deref(), Some("mod"));

        let mixed = entry_from_url("https://example.com/files/My_Mod.Zip").unwrap();
        assert_eq!(mixed.folder_name.as_deref(), Some("My_Mod"));

        assert!(entry_from_url("https://foo.zip").is_err());
        assert!(entry_from_url("https:///a.zip").is_err());
        assert!(entry_from_url("https://github.com/Foo/..").is_err());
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
        assert_eq!(rep.installed.len(), 3);
        assert_eq!(rep.turned_off, vec!["Extra"]);
        let list = list_installed(mods).unwrap();
        let enabled_folders: Vec<String> = list
            .into_iter()
            .filter(|m| m.enabled)
            .map(|m| m.folder)
            .collect();
        assert_eq!(enabled_folders, vec!["Already", "M1", "M2", "Shared"]);

        let batch_tmp = tempfile::tempdir().unwrap();
        let batch_mods = vec![index.mods[0].clone(), index.mods[1].clone()];
        let paths = install_mods_parallel(shared_http_client(), batch_tmp.path(), &batch_mods, 4)
            .await
            .unwrap();
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0].file_name().unwrap(), "Shared");
        assert_eq!(paths[1].file_name().unwrap(), "M1");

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
        use std::sync::atomic::AtomicBool;
        use std::time::Instant;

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

        let mut mod_zips: HashMap<String, Vec<u8>> = HashMap::new();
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
