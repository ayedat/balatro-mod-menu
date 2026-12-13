//! Tauri commands. All the real work lives in `mm-core`; this file just wires it
//! up to the UI and keeps a bit of state (settings, the loaded mod list).

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mm_core::bulk::{self, BulkReport, FolderTarget};
use mm_core::changelog::{self, ModChangelog};
use mm_core::config::Settings;
use mm_core::creator;
use mm_core::diagnostics::{self, DiagnosticReport};
use mm_core::game::{self, GamePaths};
use mm_core::install::{self, InstallReport, InstalledMod, PackReport};
use mm_core::lovely::{self, LovelyStatus};
use mm_core::luatable::Lua;
use mm_core::model::{ModEntry, ModIndex, now_unix};
use mm_core::modpack::{self, Modpack};
use mm_core::modpage::{self, ModPage};
use mm_core::perf::{self, PerfStatus};
use mm_core::saves::{self, Backup, Crash, ModConfig, Profile, Profiles};
use mm_core::snapshot::{
    self, RestoreOptions, RestoreReport, SnapshotDirs, SnapshotExportResult, SnapshotPreview,
};
use mm_core::{Error, Result, index};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_opener::OpenerExt;

/// Refetch the mod list after this long.
const INDEX_MAX_AGE_SECS: i64 = 60 * 60;
/// Allow a small amount of clock skew (5 minutes) for cached index timestamps
/// and for backups dated slightly in the future.
const INDEX_MAX_FUTURE_SKEW_SECS: i64 = 300;
/// Short TTL for negative game detection (when game_dir wasn't found) so rapid
/// startup calls don't rescan Steam libraries while still picking up newly
/// installed games shortly afterward.
const MISSING_GAME_CACHE_TTL: Duration = Duration::from_secs(5);
/// Cache TTL for lovely's latest GitHub release tag.
const LOVELY_LATEST_TTL: Duration = Duration::from_secs(15 * 60);
/// Minimum interval between automatic save backups.
const AUTO_BACKUP_COOLDOWN_SECS: i64 = 600;
/// Cap on cached mod descriptions in memory.
const MAX_CACHED_DESCRIPTIONS: usize = 256;
const MAX_PENDING_DEEP_LINKS: usize = 32;

/// Run a blocking filesystem/CPU closure on Tauri's blocking thread pool so
/// neither the WebView main thread nor Tokio async worker threads stall.
async fn run_blocking<F, T>(f: F) -> Result<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| Error::msg(format!("background task failed: {e}")))
}

async fn run_blocking_result<F, T>(f: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    run_blocking(f).await?
}

fn is_index_fresh(generated_at: i64, now: i64) -> bool {
    let age = now.saturating_sub(generated_at);
    (-INDEX_MAX_FUTURE_SKEW_SECS..INDEX_MAX_AGE_SECS).contains(&age)
}

/// A backup counts as recent inside the 10-minute cooldown. Timestamps up to
/// ~5 minutes in the future are clock skew. Anything further ahead does not
/// count, so a corrupt future date cannot suppress backups forever.
fn is_backup_recent(created_at: i64, now: i64) -> bool {
    let age = now.saturating_sub(created_at);
    (-INDEX_MAX_FUTURE_SKEW_SECS..AUTO_BACKUP_COOLDOWN_SECS).contains(&age)
}

/// Parsed successfully and not dated wildly in the future.
fn index_timestamp_trusted(generated_at: i64, now: i64) -> bool {
    now.saturating_sub(generated_at) >= -INDEX_MAX_FUTURE_SKEW_SECS
}

fn normalize_opt_path(path: Option<PathBuf>) -> Option<PathBuf> {
    path.and_then(|p| match p.to_str() {
        Some(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
        }
        None => Some(p),
    })
}

fn is_valid_github_slug(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    if name.contains('/') {
        return false;
    }
    let valid_part = |p: &str| {
        !p.is_empty()
            && p != "."
            && p != ".."
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    valid_part(owner) && valid_part(name)
}

fn normalize_and_validate_settings(mut settings: Settings) -> Result<Settings> {
    settings.game_dir = normalize_opt_path(settings.game_dir);
    settings.mods_dir = normalize_opt_path(settings.mods_dir);
    let index_url = settings.index_url.trim().to_string();
    if !index_url.is_empty() {
        settings.index_url = validate_external_url(&index_url)
            .map_err(|_| Error::msg("index URL must be a valid https:// link"))?;
    } else {
        settings.index_url = index_url;
    }
    let bmi_repo = settings.bmi_repo.trim().to_string();
    if !bmi_repo.is_empty() && !is_valid_github_slug(&bmi_repo) {
        return Err(Error::msg("mod index repo must look like owner/repository"));
    }
    settings.bmi_repo = bmi_repo;
    Ok(settings)
}

fn index_sources_changed(old: &Settings, new: &Settings) -> bool {
    old.index_url != new.index_url
        || old.bmi_repo != new.bmi_repo
        || old.use_thunderstore != new.use_thunderstore
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_utf8(input: &str) -> Result<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(Error::msg("invalid percent-encoding in link"));
            }
            let hi = hex_val(bytes[i + 1])
                .ok_or_else(|| Error::msg("invalid percent-encoding in link"))?;
            let lo = hex_val(bytes[i + 2])
                .ok_or_else(|| Error::msg("invalid percent-encoding in link"))?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| Error::msg("invalid utf-8 in link"))
}

fn query_param_values(query: Option<&str>, target_key: &str) -> Result<Vec<String>> {
    let mut values = Vec::new();
    if let Some(q) = query {
        for pair in q.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let key = percent_decode_utf8(&k.replace('+', " "))?;
            if key == target_key {
                values.push(percent_decode_utf8(&v.replace('+', " "))?);
            }
        }
    }
    Ok(values)
}

fn starts_with_http_scheme_ignore_case(s: &str) -> bool {
    s.get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
        || s.get(..7)
            .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
}

fn validate_deep_link(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_ascii_control()) {
        return Err(Error::msg("invalid deep link"));
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| Error::msg("invalid deep link"))?;
    if parsed.scheme() != "balatro-mod-menu"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err(Error::msg("invalid deep link"));
    }

    let (action, rest_path) = match parsed.host_str() {
        Some(host) if !host.is_empty() => (host.to_ascii_lowercase(), parsed.path()),
        _ => {
            let p = parsed.path().trim_start_matches('/');
            let (act, rest) = match p.split_once('/') {
                Some((a, r)) => (a, r),
                None => (p, ""),
            };
            (act.to_ascii_lowercase(), rest)
        }
    };

    match action.as_str() {
        "install" => {
            let url_params = query_param_values(parsed.query(), "url")?;
            let id_params = query_param_values(parsed.query(), "id")?;
            if !url_params.is_empty() && !id_params.is_empty() {
                return Err(Error::msg("invalid deep link"));
            }
            if !url_params.is_empty() {
                if url_params.len() > 1 || !rest_path.trim_matches('/').is_empty() {
                    return Err(Error::msg("invalid deep link"));
                }
                validate_external_url(&url_params[0])?;
                return Ok(trimmed.to_string());
            }
            if !id_params.is_empty() {
                if id_params.len() > 1 || !rest_path.trim_matches('/').is_empty() {
                    return Err(Error::msg("invalid deep link"));
                }
                if id_params[0].trim().is_empty()
                    || id_params[0].chars().any(|c| c.is_ascii_control())
                {
                    return Err(Error::msg("invalid deep link"));
                }
                return Ok(trimmed.to_string());
            }
            let arg = rest_path.trim_matches('/');
            if arg.is_empty() {
                return Err(Error::msg("invalid deep link"));
            }
            let decoded = percent_decode_utf8(arg)?;
            if decoded.trim().is_empty() || decoded.chars().any(|c| c.is_ascii_control()) {
                return Err(Error::msg("invalid deep link"));
            }
            Ok(trimmed.to_string())
        }
        "link" => {
            if rest_path.trim_matches('/').is_empty() {
                let url_params = query_param_values(parsed.query(), "url")?;
                if url_params.len() != 1 {
                    return Err(Error::msg("invalid deep link"));
                }
                validate_external_url(&url_params[0])?;
                return Ok(trimmed.to_string());
            }
            let mut raw_target = rest_path.trim_start_matches('/').to_string();
            if let Some(q) = parsed.query() {
                raw_target.push('?');
                raw_target.push_str(q);
            }
            if let Some(f) = parsed.fragment() {
                raw_target.push('#');
                raw_target.push_str(f);
            }
            if starts_with_http_scheme_ignore_case(&raw_target) {
                validate_external_url(&raw_target)?;
            } else {
                let decoded = percent_decode_utf8(&raw_target)?;
                validate_external_url(&decoded)?;
            }
            Ok(trimmed.to_string())
        }
        "pack" => {
            let code_params = query_param_values(parsed.query(), "code")?;
            if !code_params.is_empty() {
                if code_params.len() > 1 || !rest_path.trim_matches('/').is_empty() {
                    return Err(Error::msg("invalid deep link"));
                }
                if code_params[0].trim().is_empty()
                    || code_params[0].chars().any(|c| c.is_ascii_control())
                {
                    return Err(Error::msg("invalid deep link"));
                }
                return Ok(trimmed.to_string());
            }
            let arg = rest_path.trim_matches('/');
            if arg.is_empty() {
                return Err(Error::msg("invalid deep link"));
            }
            let decoded = percent_decode_utf8(arg)?;
            if decoded.trim().is_empty() || decoded.chars().any(|c| c.is_ascii_control()) {
                return Err(Error::msg("invalid deep link"));
            }
            Ok(trimmed.to_string())
        }
        _ => Err(Error::msg("invalid deep link")),
    }
}

fn extract_deep_links_from_argv<S: AsRef<str>>(argv: &[S]) -> Vec<String> {
    let mut out = Vec::new();
    for arg in argv.iter().skip(1) {
        if let Ok(valid) = validate_deep_link(arg.as_ref())
            && !out.contains(&valid)
        {
            out.push(valid);
        }
    }
    out
}

fn validate_external_url(url: &str) -> Result<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_ascii_control()) {
        return Err(Error::msg("refusing to open that link"));
    }
    let parsed =
        reqwest::Url::parse(trimmed).map_err(|_| Error::msg("refusing to open that link"))?;
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(Error::msg("refusing to open that link"));
    }
    let Some(host) = parsed.host_str() else {
        return Err(Error::msg("refusing to open that link"));
    };
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return Err(Error::msg("refusing to open that link"));
    }
    Ok(trimmed.to_string())
}

fn launch_game_url(vanilla: bool) -> String {
    if vanilla {
        format!("steam://run/{}//--disable-mods/", game::STEAM_APP_ID)
    } else {
        format!("steam://rungameid/{}", game::STEAM_APP_ID)
    }
}

fn is_single_normal_component(name: &str) -> bool {
    let mut components = Path::new(name).components();
    matches!(
        (components.next(), components.next()),
        (Some(Component::Normal(_)), None)
    )
}

fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.trim().split('.').next().unwrap_or("");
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

fn validate_mod_folder(mods_dir: &Path, folder: &str) -> Result<PathBuf> {
    if folder.is_empty()
        || folder.starts_with('.')
        || folder.eq_ignore_ascii_case("lovely")
        || folder.contains(['/', '\\', ':', '\0'])
        || folder.chars().any(|c| c.is_ascii_control())
        || !is_single_normal_component(folder)
    {
        return Err(Error::msg(format!("{folder} isn't a mod folder")));
    }
    let p = mods_dir.join(folder);
    if p.parent() == Some(mods_dir) && p.is_dir() {
        Ok(p)
    } else {
        Err(Error::msg(format!("{folder} isn't a mod folder")))
    }
}

fn ignore_not_found(result: std::io::Result<()>) -> std::io::Result<()> {
    match result {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Remove `.lovelyignore` without following symlinks.
/// On Windows a directory symlink can fail `remove_file` with `PermissionDenied`;
/// that fallback is cfg-gated so Linux clippy does not see identical match arms.
#[cfg(windows)]
fn remove_ignore_file(path: &Path, is_symlink: bool) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if is_symlink && e.kind() == std::io::ErrorKind::PermissionDenied => {
            std::fs::remove_dir(path)
        }
        Err(e) => Err(e),
    }
}

#[cfg(not(windows))]
fn remove_ignore_file(path: &Path, _is_symlink: bool) -> std::io::Result<()> {
    std::fs::remove_file(path)
}

fn remove_ignore_entry(path: &Path, meta: &std::fs::Metadata) -> std::io::Result<()> {
    if meta.file_type().is_dir() {
        ignore_not_found(std::fs::remove_dir_all(path))
    } else {
        ignore_not_found(remove_ignore_file(path, meta.file_type().is_symlink()))
    }
}

fn toggle_lovelyignore(mod_dir: &Path, enabled: bool) -> Result<()> {
    let ignore = mod_dir.join(install::IGNORE);
    match std::fs::symlink_metadata(&ignore) {
        Ok(meta) => {
            if enabled {
                remove_ignore_entry(&ignore, &meta)?;
            } else if !meta.file_type().is_file() {
                // Never follow a symlink or leave a directory as .lovelyignore
                remove_ignore_entry(&ignore, &meta)?;
                std::fs::write(&ignore, b"")?;
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !enabled {
                std::fs::write(&ignore, b"")?;
            }
        }
        Err(e) => return Err(e.into()),
    }
    Ok(())
}

fn validate_backup_file(file: &str) -> Result<()> {
    if file.is_empty()
        || !file.ends_with(".zip")
        || file.contains(['/', '\\', ':', '\0'])
        || file.chars().any(|c| c.is_ascii_control())
        || !is_single_normal_component(file)
    {
        return Err(Error::msg("bad backup name"));
    }
    Ok(())
}

fn validate_mod_id(mod_id: &str) -> Result<()> {
    if mod_id.is_empty()
        || mod_id.trim() != mod_id
        || mod_id.starts_with('.')
        || mod_id.ends_with('.')
        || mod_id.contains("..")
        || mod_id.contains(['/', '\\', ':', '\0'])
        || mod_id.chars().any(|c| c.is_ascii_control())
        || is_windows_reserved_name(mod_id)
        || !is_single_normal_component(mod_id)
    {
        return Err(Error::msg("bad mod id"));
    }
    Ok(())
}

fn validate_pack_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains(['/', '\\', '\0'])
        || trimmed.chars().any(|c| c.is_ascii_control())
    {
        return Err(Error::msg("give the modpack a valid name"));
    }
    Ok(())
}

fn validate_profile_name(name: &str) -> Result<()> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains(['/', '\\', ':', '\0'])
        || trimmed.chars().any(|c| c.is_ascii_control())
        || is_windows_reserved_name(trimmed)
    {
        return Err(Error::msg("give the profile a valid name"));
    }
    Ok(())
}

fn require_game_dir(paths: &GamePaths) -> Result<PathBuf> {
    let dir = paths
        .game_dir
        .clone()
        .ok_or_else(|| Error::msg("can't find the game. set its folder in settings."))?;
    if !game::looks_like_game_dir(&dir) {
        return Err(Error::msg(
            "that folder doesn't look like Balatro. check your game folder in settings.",
        ));
    }
    Ok(dir)
}

fn installed_folder(mods_dir: &Path, folder: &str) -> Result<InstalledMod> {
    validate_mod_folder(mods_dir, folder)?;
    install::list_installed(mods_dir)?
        .into_iter()
        .find(|m| m.folder == folder)
        .ok_or_else(|| Error::msg("that mod isn't installed"))
}

#[derive(Default)]
struct PendingDeepLinks {
    queue: Vec<String>,
    frontend_ready: bool,
}

impl PendingDeepLinks {
    fn push(&mut self, url: &str) -> bool {
        if self.frontend_ready || self.queue.len() >= MAX_PENDING_DEEP_LINKS {
            return false;
        }
        let Ok(valid) = validate_deep_link(url) else {
            return false;
        };
        if self.queue.contains(&valid) {
            return false;
        }
        self.queue.push(valid);
        true
    }

    fn drain_and_mark_ready(&mut self) -> Vec<String> {
        self.frontend_ready = true;
        std::mem::take(&mut self.queue)
    }
}

struct CachedIndex {
    index: Arc<ModIndex>,
    /// O(1) lookup from mod `id` to its position in `index.mods`.
    /// `or_insert` keeps the first match when ids are duplicated.
    by_id: HashMap<String, usize>,
}

impl CachedIndex {
    fn new(index: ModIndex) -> Self {
        let mut by_id = HashMap::with_capacity(index.mods.len());
        for (i, m) in index.mods.iter().enumerate() {
            by_id.entry(m.id.clone()).or_insert(i);
        }
        Self {
            index: Arc::new(index),
            by_id,
        }
    }

    fn get(&self, id: &str) -> Option<&ModEntry> {
        self.by_id.get(id).and_then(|&i| self.index.mods.get(i))
    }
}

struct CachedPaths {
    paths: GamePaths,
    checked_at: Instant,
    settings_gen: u64,
}

/// Async locks (`index_fetch_lock`, `fs_lock`, `lovely_lock`, `packs_lock`) are
/// never nested. Std mutexes are taken only on the blocking pool. Hold an async
/// guard across `spawn_blocking` so two mutations cannot interleave.
#[derive(Clone)]
struct AppState {
    inner: Arc<StateInner>,
}

struct StateInner {
    client: reqwest::Client,
    settings: Mutex<Arc<Settings>>,
    /// Serializes `save_settings` disk writes and the in-memory Arc swap.
    settings_save_lock: Mutex<()>,
    /// Incremented whenever `game_dir` or `mods_dir` overrides change so
    /// in-flight path detections don't overwrite newer settings.
    paths_gen: AtomicU64,
    paths_cache: Mutex<Option<CachedPaths>>,
    /// Serializes cold Steam path detection so concurrent callers share one scan.
    paths_detect_lock: Mutex<()>,
    index: Mutex<Option<Arc<CachedIndex>>>,
    /// Serializes disk cache reads/writes for `index.json` (blocking pool only).
    index_disk_lock: Mutex<()>,
    /// Deduplicates concurrent `load_index` refreshes.
    index_fetch_lock: tauri::async_runtime::Mutex<()>,
    /// Set when index sources change so a fresh-looking `index.json` from the
    /// previous catalog is not loaded back over the invalidated memory cache.
    index_disk_dirty: AtomicBool,
    /// In-memory cache for remote mod descriptions keyed by `(mod_id, version)`.
    descriptions: Mutex<HashMap<(String, String), String>>,
    /// Store page extras keyed by `(mod_id, version)`, with fetch time.
    mod_pages: Mutex<HashMap<(String, String), CachedModPage>>,
    /// Cached latest lovely release tag + fetch timestamp.
    lovely_latest: Mutex<Option<(String, Instant)>>,
    /// Timestamp of the most recent backup observed/created in this session,
    /// avoiding directory scans inside the auto-backup cooldown.
    last_backup_at: Mutex<Option<i64>>,
    /// Serializes mutations to Mods, saves, backups, profiles, and mod configs.
    fs_lock: tauri::async_runtime::Mutex<()>,
    /// Serializes Lovely install/uninstall mutations in the game directory.
    lovely_lock: tauri::async_runtime::Mutex<()>,
    /// Serializes saved modpack file writes/deletes.
    packs_lock: tauri::async_runtime::Mutex<()>,
    /// Startup / pre-listener deep links buffered until the frontend drains them.
    pending_deep_links: Mutex<PendingDeepLinks>,
}

impl AppState {
    fn new(settings: Settings) -> Self {
        Self {
            inner: Arc::new(StateInner {
                client: mm_core::http_client(),
                settings: Mutex::new(Arc::new(settings)),
                settings_save_lock: Mutex::new(()),
                paths_gen: AtomicU64::new(0),
                paths_cache: Mutex::new(None),
                paths_detect_lock: Mutex::new(()),
                index: Mutex::new(None),
                index_disk_lock: Mutex::new(()),
                index_fetch_lock: tauri::async_runtime::Mutex::new(()),
                index_disk_dirty: AtomicBool::new(false),
                descriptions: Mutex::new(HashMap::new()),
                mod_pages: Mutex::new(HashMap::new()),
                lovely_latest: Mutex::new(None),
                last_backup_at: Mutex::new(None),
                fs_lock: tauri::async_runtime::Mutex::new(()),
                lovely_lock: tauri::async_runtime::Mutex::new(()),
                packs_lock: tauri::async_runtime::Mutex::new(()),
                pending_deep_links: Mutex::new(PendingDeepLinks::default()),
            }),
        }
    }

    fn push_pending_deep_link(&self, url: &str) {
        self.inner
            .pending_deep_links
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(url);
    }

    fn settings(&self) -> Arc<Settings> {
        self.inner
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn try_cached_paths(&self) -> Option<GamePaths> {
        let current_gen = self.inner.paths_gen.load(Ordering::Acquire);
        let guard = self
            .inner
            .paths_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.as_ref().and_then(|c| {
            let valid_gen = c.settings_gen == current_gen;
            let fresh =
                c.paths.game_dir.is_some() || c.checked_at.elapsed() < MISSING_GAME_CACHE_TTL;
            (valid_gen && fresh).then(|| c.paths.clone())
        })
    }

    fn detect_and_cache_paths(&self) -> GamePaths {
        let _detect_guard = self
            .inner
            .paths_detect_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let current_gen = self.inner.paths_gen.load(Ordering::Acquire);
        let s = self.settings();
        let paths = game::detect(s.game_dir.as_deref(), s.mods_dir.as_deref());
        if self.inner.paths_gen.load(Ordering::Acquire) == current_gen {
            *self
                .inner
                .paths_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(CachedPaths {
                paths: paths.clone(),
                checked_at: Instant::now(),
                settings_gen: current_gen,
            });
        }
        paths
    }

    fn paths(&self) -> GamePaths {
        if let Some(p) = self.try_cached_paths() {
            return p;
        }
        let _detect_guard = self
            .inner
            .paths_detect_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(p) = self.try_cached_paths() {
            return p;
        }
        let current_gen = self.inner.paths_gen.load(Ordering::Acquire);
        let s = self.settings();
        let paths = game::detect(s.game_dir.as_deref(), s.mods_dir.as_deref());
        if self.inner.paths_gen.load(Ordering::Acquire) == current_gen {
            *self
                .inner
                .paths_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(CachedPaths {
                paths: paths.clone(),
                checked_at: Instant::now(),
                settings_gen: current_gen,
            });
        }
        paths
    }

    fn mods_dir(&self) -> Result<PathBuf> {
        self.paths()
            .mods_dir
            .ok_or_else(|| Error::msg("can't find your Mods folder. set it in settings."))
    }

    fn compute_status(&self, paths: GamePaths) -> Status {
        let mut paths = paths;
        let mut game_found = paths
            .game_dir
            .as_deref()
            .is_some_and(game::looks_like_game_dir);
        // If a previously cached game folder vanished (e.g. moved/uninstalled),
        // re-detect once before reporting missing.
        if !game_found && paths.game_dir.is_some() {
            paths = self.detect_and_cache_paths();
            game_found = paths
                .game_dir
                .as_deref()
                .is_some_and(game::looks_like_game_dir);
        }
        let lovely = paths
            .game_dir
            .as_deref()
            .filter(|_| game_found)
            .map(|d| lovely::status(paths.platform, d));
        Status {
            paths,
            game_found,
            lovely,
            version: env!("CARGO_PKG_VERSION"),
        }
    }

    fn record_backup_at(&self, ts: i64) {
        let now = now_unix();
        if ts > now && !is_backup_recent(ts, now) {
            return;
        }
        let mut guard = self
            .inner
            .last_backup_at
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let replace = match *guard {
            None => true,
            Some(prev) if prev > now && !is_backup_recent(prev, now) => true,
            Some(prev) => ts > prev,
        };
        if replace {
            *guard = Some(ts);
        }
    }

    fn has_recent_backup_cached(&self, now: i64) -> bool {
        self.inner
            .last_backup_at
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some_and(|ts| is_backup_recent(ts, now))
    }

    /// Quietly back up saves before something risky, at most every 10 minutes.
    /// A cached or on-disk timestamp far in the future does not skip the backup.
    fn auto_backup_in(&self, mods_dir: &Path, label: &str) {
        let now = now_unix();
        if self.has_recent_backup_cached(now) {
            return;
        }
        if let Some(latest) = saves::list_backups().first()
            && is_backup_recent(latest.created_at, now)
        {
            self.record_backup_at(latest.created_at);
            return;
        }
        if let Ok(b) = saves::backup(mods_dir, label) {
            self.record_backup_at(b.created_at);
        }
    }

    fn cached_index_entry(&self) -> Option<Arc<CachedIndex>> {
        self.inner
            .index
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn cached_index(&self) -> Option<Arc<ModIndex>> {
        self.cached_index_entry().map(|c| c.index.clone())
    }

    fn memory_index_if_fresh(&self) -> Option<Arc<ModIndex>> {
        self.cached_index()
            .filter(|i| is_index_fresh(i.generated_at, now_unix()))
    }

    fn set_index(&self, idx: ModIndex) -> Arc<CachedIndex> {
        let cached = Arc::new(CachedIndex::new(idx));
        *self.inner.index.lock().unwrap_or_else(|e| e.into_inner()) = Some(cached.clone());
        cached
    }

    /// Store `idx` only when memory is empty. Used when filling from disk so a
    /// newer in-memory fetch cannot be overwritten by a stale cache file.
    fn fill_index_if_empty(&self, idx: ModIndex) -> Arc<CachedIndex> {
        let mut guard = self.inner.index.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.as_ref() {
            return existing.clone();
        }
        let cached = Arc::new(CachedIndex::new(idx));
        *guard = Some(cached.clone());
        cached
    }

    /// Adopt a disk index when it is trusted and strictly newer, or when memory
    /// holds an untrusted (wildly future) timestamp. Empty memory always accepts
    /// a parsed file so offline mode still has a fallback.
    fn adopt_disk_if_fresher(&self, disk: ModIndex) -> Arc<CachedIndex> {
        let now = now_unix();
        let mut guard = self.inner.index.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.as_ref() {
            let disk_ok = index_timestamp_trusted(disk.generated_at, now);
            let mem_ok = index_timestamp_trusted(existing.index.generated_at, now);
            let keep = if disk_ok && !mem_ok {
                false
            } else if disk_ok && mem_ok {
                disk.generated_at <= existing.index.generated_at
            } else {
                true
            };
            if keep {
                return existing.clone();
            }
        }
        let cached = Arc::new(CachedIndex::new(disk));
        *guard = Some(cached.clone());
        cached
    }

    /// Last resort after a failed fetch. Prefer a trusted in-memory index, then
    /// a parsed disk cache. An untrusted future-dated memory entry does not hide
    /// a good file.
    fn offline_fallback_blocking(&self) -> Option<Arc<CachedIndex>> {
        let now = now_unix();
        if let Some(mem) = self.cached_index_entry()
            && index_timestamp_trusted(mem.index.generated_at, now)
        {
            return Some(mem);
        }
        let _guard = self
            .inner
            .index_disk_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(mem) = self.cached_index_entry()
            && index_timestamp_trusted(mem.index.generated_at, now)
        {
            return Some(mem);
        }
        if !self.disk_cache_ignored()
            && let Some(disk) = index::load_cache()
        {
            let memory_empty = self.cached_index_entry().is_none();
            if memory_empty || index_timestamp_trusted(disk.generated_at, now) {
                return Some(self.adopt_disk_if_fresher(disk));
            }
        }
        self.cached_index_entry()
    }

    fn clear_index(&self) {
        *self.inner.index.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn is_current_index(&self, arc: &Arc<ModIndex>) -> bool {
        self.cached_index_entry()
            .is_some_and(|c| Arc::ptr_eq(&c.index, arc))
    }

    /// Memory if anything is loaded, otherwise the on-disk cache. Does not
    /// replace an in-memory index (bootstrap keeps a stale in-memory copy).
    /// A file that fails to parse is ignored.
    fn disk_cache_ignored(&self) -> bool {
        self.inner.index_disk_dirty.load(Ordering::Acquire)
    }

    fn load_disk_cache_blocking(&self) -> Option<Arc<CachedIndex>> {
        if let Some(cached) = self.cached_index_entry() {
            return Some(cached);
        }
        let _guard = self
            .inner
            .index_disk_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(cached) = self.cached_index_entry() {
            return Some(cached);
        }
        if self.disk_cache_ignored() {
            return None;
        }
        index::load_cache().map(|i| self.fill_index_if_empty(i))
    }

    /// Read the disk cache and adopt it when it is fresh and newer than memory.
    /// An untrusted future-dated file is not treated as fresh.
    fn load_fresh_disk_blocking(&self) -> Option<Arc<CachedIndex>> {
        let _guard = self
            .inner
            .index_disk_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if self.disk_cache_ignored() {
            return None;
        }
        let disk = index::load_cache()?;
        if !is_index_fresh(disk.generated_at, now_unix()) {
            return None;
        }
        let adopted = self.adopt_disk_if_fresher(disk);
        is_index_fresh(adopted.index.generated_at, now_unix()).then_some(adopted)
    }

    /// Publish a fetch. A result whose sources changed mid-flight, or that is
    /// older than a trusted in-memory index, is not stored. The settings mutex
    /// is held across the decision and `set_index` so a concurrent save cannot
    /// clear the index and then lose the race to this store. Returns whether
    /// the caller should persist this arc.
    fn publish_fetched(
        &self,
        snapshot: &Settings,
        idx: ModIndex,
        force: bool,
    ) -> (Arc<ModIndex>, bool) {
        let settings_guard = self
            .inner
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if index_sources_changed(snapshot, &settings_guard) {
            return (Arc::new(idx), false);
        }
        let now = now_unix();
        if let Some(existing) = self.cached_index() {
            let existing_ok = index_timestamp_trusted(existing.generated_at, now);
            let new_ok = index_timestamp_trusted(idx.generated_at, now);
            if existing_ok && (existing.generated_at > idx.generated_at || !new_ok) {
                return (existing, false);
            }
        }
        let cached = self.set_index(idx);
        self.inner.index_disk_dirty.store(false, Ordering::Release);
        if force {
            self.clear_descriptions();
        }
        drop(settings_guard);
        (cached.index.clone(), true)
    }

    /// Persist a newly fetched index on the blocking pool. Skips the write when
    /// a newer fetch replaced this arc, or when index sources changed since the
    /// snapshot that produced it.
    fn save_index_cache_background(&self, arc: Arc<ModIndex>, snapshot: Arc<Settings>) {
        let st = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = st
                .inner
                .index_disk_lock
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if st.is_current_index(&arc) && !index_sources_changed(&snapshot, &st.settings()) {
                let _ = index::save_cache(&arc);
            }
        });
    }

    fn get_cached_description(&self, key: &(String, String)) -> Option<String> {
        self.inner
            .descriptions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
            .cloned()
    }

    fn put_cached_description(&self, key: (String, String), value: String) {
        let mut map = self
            .inner
            .descriptions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if map.len() >= MAX_CACHED_DESCRIPTIONS && !map.contains_key(&key) {
            map.clear();
        }
        map.insert(key, value);
    }

    fn clear_descriptions(&self) {
        self.inner
            .descriptions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }

    fn cached_lovely_latest(&self) -> Option<String> {
        let guard = self
            .inner
            .lovely_latest
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .filter(|(_, ts)| ts.elapsed() < LOVELY_LATEST_TTL)
            .map(|(v, _)| v.clone())
    }

    fn set_lovely_latest(&self, tag: String) {
        *self
            .inner
            .lovely_latest
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some((tag, Instant::now()));
    }

    fn apply_saved_settings(&self, settings: Settings) {
        let mut guard = self
            .inner
            .settings
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let paths_changed =
            guard.game_dir != settings.game_dir || guard.mods_dir != settings.mods_dir;
        let sources_changed = index_sources_changed(&guard, &settings);
        *guard = Arc::new(settings);
        drop(guard);

        if paths_changed {
            self.inner.paths_gen.fetch_add(1, Ordering::Release);
            *self
                .inner
                .paths_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = None;
        }
        if sources_changed {
            self.clear_index();
            self.clear_descriptions();
            self.inner.index_disk_dirty.store(true, Ordering::Release);
        }
    }

    /// Pre-warm slow startup caches (Steam path detection and on-disk mod index)
    /// on the blocking pool while the WebView finishes initializing.
    fn prewarm(&self) {
        let s1 = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = s1.paths();
        });
        let s2 = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _ = s2.load_disk_cache_blocking();
        });
    }

    #[cfg(test)]
    async fn run_fs_op<F, Fut, T>(&self, op: F) -> Result<T>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        let _guard = self.inner.fs_lock.lock().await;
        op().await
    }

    async fn run_fs_blocking<F, T>(&self, op: F) -> Result<T>
    where
        F: FnOnce() -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let _guard = self.inner.fs_lock.lock().await;
        run_blocking_result(op).await
    }

    async fn run_mods_blocking<F, T>(&self, op: F) -> Result<T>
    where
        F: FnOnce(PathBuf) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let _guard = self.inner.fs_lock.lock().await;
        let st = self.clone();
        run_blocking_result(move || {
            let mods_dir = st.mods_dir()?;
            op(mods_dir)
        })
        .await
    }

    /// Index resolved from memory, then disk, for installs that can proceed
    /// without a catalog (URL installs). Never replaces a newer in-memory index.
    async fn index_or_disk_cache(&self) -> Result<Arc<ModIndex>> {
        if let Some(idx) = self.cached_index() {
            return Ok(idx);
        }
        let st = self.clone();
        let loaded = run_blocking(move || st.load_disk_cache_blocking()).await?;
        Ok(loaded
            .map(|c| c.index.clone())
            .unwrap_or_else(|| Arc::new(ModIndex::default())))
    }

    /// Singleflight fetch used by tests (injected cache) and mirroring `load_index`.
    #[cfg(test)]
    async fn load_index_with<F, Fut, C, S>(
        &self,
        force: bool,
        load_cache: C,
        save_cache: S,
        fetch: F,
    ) -> Result<Arc<ModIndex>>
    where
        C: Fn() -> Option<ModIndex>,
        S: Fn(&ModIndex),
        F: FnOnce(Settings) -> Fut,
        Fut: std::future::Future<Output = Result<ModIndex>>,
    {
        let _guard = self.inner.index_fetch_lock.lock().await;
        if !force {
            if let Some(i) = self.memory_index_if_fresh() {
                return Ok(i);
            }
            if let Some(i) = load_cache().filter(|i| is_index_fresh(i.generated_at, now_unix())) {
                return Ok(self.set_index(i).index.clone());
            }
        }
        let snapshot = self.settings();
        match fetch((*snapshot).clone()).await {
            Ok(i) => {
                let (arc, stored) = self.publish_fetched(&snapshot, i, force);
                if stored {
                    save_cache(&arc);
                }
                Ok(arc)
            }
            Err(e) => {
                if let Some(stale) = self.cached_index() {
                    Ok(stale)
                } else if let Some(stale) = load_cache() {
                    Ok(self.set_index(stale).index.clone())
                } else {
                    Err(e)
                }
            }
        }
    }
}

#[derive(Serialize)]
struct Status {
    paths: GamePaths,
    game_found: bool,
    lovely: Option<LovelyStatus>,
    version: &'static str,
}

#[tauri::command]
async fn status(state: State<'_, AppState>) -> Result<Status> {
    let st = state.inner().clone();
    run_blocking(move || {
        let paths = st.paths();
        st.compute_status(paths)
    })
    .await
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Arc<Settings> {
    state.settings()
}

#[tauri::command]
async fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<()> {
    let settings = normalize_and_validate_settings(settings)?;
    let st = state.inner().clone();
    run_blocking_result(move || {
        let _save_guard = st
            .inner
            .settings_save_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        settings.save()?;
        st.apply_saved_settings(settings);
        Ok(())
    })
    .await
}

/// The mod list. Uses memory, then the disk cache, then the network.
/// If the network fails we still hand back the last good copy when there is one.
/// Concurrent callers share one fetch. An older result cannot replace a newer one.
#[tauri::command]
async fn load_index(state: State<'_, AppState>, force: bool) -> Result<Arc<ModIndex>> {
    let st = state.inner().clone();
    if !force && let Some(i) = st.memory_index_if_fresh() {
        return Ok(i);
    }

    let _fetch_guard = st.inner.index_fetch_lock.lock().await;
    if !force {
        if let Some(i) = st.memory_index_if_fresh() {
            return Ok(i);
        }
        let st_disk = st.clone();
        if let Some(cached) = run_blocking(move || st_disk.load_fresh_disk_blocking()).await? {
            return Ok(cached.index.clone());
        }
    }

    let snapshot = st.settings();
    let client = st.inner.client.clone();
    // shared creations the prebuilt index doesn't have yet (best effort)
    let live = tauri::async_runtime::spawn(share_cmds::live_creations(client.clone()));
    match index::fetch_all(&client, &snapshot).await {
        Ok(mut i) => {
            share_cmds::merge_live(&mut i, live.await.ok().flatten());
            let (arc, stored) = st.publish_fetched(&snapshot, i, force);
            if stored {
                st.save_index_cache_background(arc.clone(), snapshot);
            }
            Ok(arc)
        }
        Err(e) => {
            let st_disk = st.clone();
            match run_blocking(move || st_disk.offline_fallback_blocking()).await? {
                Some(stale) => Ok(stale.index.clone()),
                None => Err(e),
            }
        }
    }
}

#[tauri::command]
async fn get_description(state: State<'_, AppState>, id: String) -> Result<String> {
    let cached = state
        .cached_index_entry()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let m = cached
        .get(&id)
        .cloned()
        .ok_or_else(|| Error::msg("unknown mod"))?;
    if let Some(d) = &m.description {
        return Ok(d.clone());
    }
    let key = (m.id.clone(), m.version.clone());
    if let Some(hit) = state.get_cached_description(&key) {
        return Ok(hit);
    }
    let settings = state.settings();
    let desc = index::fetch_description(&state.inner.client, &settings, &m).await?;
    state.put_cached_description(key, desc.clone());
    Ok(desc)
}

/// How long a loaded store page is reused. Pages that hit an error are
/// retried sooner.
const MOD_PAGE_TTL: Duration = Duration::from_secs(30 * 60);
const MOD_PAGE_RETRY_TTL: Duration = Duration::from_secs(2 * 60);
const MAX_MOD_PAGES: usize = 48;

/// A loaded store page and when it was fetched.
type CachedModPage = (Arc<ModPage>, Instant);

impl AppState {
    fn get_cached_mod_page(&self, key: &(String, String)) -> Option<Arc<ModPage>> {
        let map = self
            .inner
            .mod_pages
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let (page, at) = map.get(key)?;
        let ttl = if page.notices.is_empty() {
            MOD_PAGE_TTL
        } else {
            MOD_PAGE_RETRY_TTL
        };
        (at.elapsed() < ttl).then(|| page.clone())
    }

    fn put_cached_mod_page(&self, key: (String, String), page: Arc<ModPage>) {
        let mut map = self
            .inner
            .mod_pages
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if map.len() >= MAX_MOD_PAGES
            && !map.contains_key(&key)
            && let Some(oldest) = map
                .iter()
                .min_by_key(|(_, (_, at))| *at)
                .map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
        map.insert(key, (page, Instant::now()));
    }
}

/// Store page extras for one mod: links, GitHub stats, version history,
/// changelog and the full README. Parts that fail come back as notices.
#[tauri::command]
async fn mod_page(state: State<'_, AppState>, id: String) -> Result<Arc<ModPage>> {
    let cached = state
        .cached_index_entry()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let entry = cached
        .get(&id)
        .cloned()
        .ok_or_else(|| Error::msg("unknown mod"))?;
    let key = (entry.id.clone(), entry.version.clone());
    if let Some(hit) = state.get_cached_mod_page(&key) {
        return Ok(hit);
    }
    let description = entry
        .description
        .clone()
        .or_else(|| state.get_cached_description(&key));
    let history = if entry.source == mm_core::model::Source::Thunderstore {
        let id = entry.id.clone();
        run_blocking(move || {
            index::load_ts_history_from(&mm_core::config::cache_dir())
                .and_then(|mut h| h.remove(&id))
        })
        .await
        .ok()
        .flatten()
    } else {
        None
    };
    let settings = state.settings();
    let page = Arc::new(
        modpage::fetch_mod_page(
            &state.inner.client,
            &entry,
            &settings.bmi_repo,
            history.as_deref(),
            description.as_deref(),
        )
        .await,
    );
    state.put_cached_mod_page(key, page.clone());
    Ok(page)
}

#[tauri::command]
async fn list_installed(state: State<'_, AppState>) -> Result<Vec<InstalledMod>> {
    let st = state.inner().clone();
    run_blocking_result(move || match st.paths().mods_dir {
        Some(d) => install::list_installed(&d),
        None => Ok(vec![]),
    })
    .await
}

/// Install (or update) a mod plus everything it depends on that isn't there yet.
#[tauri::command]
async fn install_mod(state: State<'_, AppState>, id: String) -> Result<InstallReport> {
    let st = state.inner().clone();
    let cached = st
        .cached_index_entry()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let m = cached
        .get(&id)
        .cloned()
        .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
    let title = m.title.clone();
    let idx = cached.index.clone();
    let _guard = st.inner.fs_lock.lock().await;
    let st_bg = st.clone();
    let mods_dir = run_blocking_result(move || {
        let mods_dir = st_bg.mods_dir()?;
        st_bg.auto_backup_in(&mods_dir, &format!("before installing {title}"));
        Ok(mods_dir)
    })
    .await?;
    install::install_with_deps(&st.inner.client, &mods_dir, &idx, &m).await
}

/// Install from a github repo link or a direct .zip link.
/// The URL and entry are validated before any backup is created.
#[tauri::command]
async fn install_from_url(state: State<'_, AppState>, url: String) -> Result<InstallReport> {
    let url = validate_external_url(&url)?;
    let m = install::entry_from_url(&url)?;
    let st = state.inner().clone();
    let _guard = st.inner.fs_lock.lock().await;
    let st_bg = st.clone();
    let mods_dir = run_blocking_result(move || {
        let mods_dir = st_bg.mods_dir()?;
        st_bg.auto_backup_in(&mods_dir, "before installing from a link");
        Ok(mods_dir)
    })
    .await?;
    let idx = st.index_or_disk_cache().await?;
    install::install_with_deps(&st.inner.client, &mods_dir, &idx, &m).await
}

#[tauri::command]
async fn set_enabled(state: State<'_, AppState>, folder: String, enabled: bool) -> Result<()> {
    state
        .run_mods_blocking(move |mods_dir| {
            let mod_dir = validate_mod_folder(&mods_dir, &folder)?;
            toggle_lovelyignore(&mod_dir, enabled)
        })
        .await
}

#[tauri::command]
async fn uninstall(state: State<'_, AppState>, folder: String) -> Result<()> {
    state
        .run_mods_blocking(move |mods_dir| {
            validate_mod_folder(&mods_dir, &folder)?;
            install::uninstall(&mods_dir, &folder)
        })
        .await
}

#[tauri::command]
async fn bulk_set_enabled(
    state: State<'_, AppState>,
    folders: Vec<String>,
    enabled: bool,
) -> Result<BulkReport> {
    state
        .run_mods_blocking(move |mods_dir| Ok(bulk::bulk_set_enabled(&mods_dir, &folders, enabled)))
        .await
}

#[tauri::command]
async fn bulk_uninstall(state: State<'_, AppState>, folders: Vec<String>) -> Result<BulkReport> {
    state
        .run_mods_blocking(move |mods_dir| Ok(bulk::bulk_uninstall(&mods_dir, &folders)))
        .await
}

#[tauri::command]
async fn install_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let st = state.inner().clone();
    let _guard = st.inner.lovely_lock.lock().await;
    let st_bg = st.clone();
    let (platform, dir) = run_blocking_result(move || {
        let paths = st_bg.paths();
        let dir = require_game_dir(&paths)?;
        Ok((paths.platform, dir))
    })
    .await?;
    lovely::install(&st.inner.client, platform, &dir).await
}

/// Newest lovely version on github (None when offline). Cached for 15 minutes.
#[tauri::command]
async fn lovely_latest(state: State<'_, AppState>) -> Result<Option<String>> {
    if let Some(tag) = state.cached_lovely_latest() {
        return Ok(Some(tag));
    }
    let tag = lovely::latest_version(&state.inner.client).await.ok();
    if let Some(ref t) = tag {
        state.set_lovely_latest(t.clone());
    }
    Ok(tag)
}

#[tauri::command]
async fn uninstall_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let st = state.inner().clone();
    let _guard = st.inner.lovely_lock.lock().await;
    let st_bg = st.clone();
    run_blocking_result(move || {
        let paths = st_bg.paths();
        let dir = require_game_dir(&paths)?;
        lovely::uninstall(paths.platform, &dir)
    })
    .await
}

#[tauri::command]
async fn open_mods_folder(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let st = state.inner().clone();
    let _guard = st.inner.fs_lock.lock().await;
    let st_bg = st.clone();
    run_blocking_result(move || {
        let dir = st_bg.mods_dir()?;
        std::fs::create_dir_all(&dir)?;
        app.opener()
            .open_path(dir.to_string_lossy(), None::<&str>)
            .map_err(|e| Error::msg(e.to_string()))
    })
    .await
}

#[tauri::command]
async fn open_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    target: FolderTarget,
) -> Result<()> {
    let st = state.inner().clone();
    let _guard = st.inner.fs_lock.lock().await;
    let st_bg = st.clone();
    run_blocking_result(move || {
        let paths = st_bg.paths();
        if let FolderTarget::Mod { ref folder } = target {
            let mods_dir = paths
                .mods_dir
                .as_deref()
                .ok_or_else(|| Error::msg("can't find your Mods folder. set it in settings."))?;
            validate_mod_folder(mods_dir, folder)?;
        }
        let dir = bulk::resolve_folder(&paths, &target)?;
        app.opener()
            .open_path(dir.to_string_lossy(), None::<&str>)
            .map_err(|e| Error::msg(e.to_string()))
    })
    .await
}

#[tauri::command]
async fn open_url(app: AppHandle, url: String) -> Result<()> {
    let url = validate_external_url(&url)?;
    run_blocking_result(move || {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| Error::msg(e.to_string()))
    })
    .await
}

/// Start the game through steam. `vanilla` tells lovely to skip all mods for
/// this run without changing anything on disk. The steam URL is opened directly
/// and does not pass through [`open_url`] (which allows https only).
#[tauri::command]
async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    vanilla: Option<bool>,
) -> Result<()> {
    let url = launch_game_url(vanilla.unwrap_or(false));
    let st = state.inner().clone();
    run_blocking_result(move || {
        // A normal Play never carries a leftover test run along.
        if let Ok(mods) = st.mods_dir() {
            let _ = creator::remove_test_mod(&mods);
        }
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| Error::msg(e.to_string()))
    })
    .await
}

// ----- modpacks -----

#[tauri::command]
async fn packs_list() -> Result<Vec<Modpack>> {
    run_blocking(|| modpack::list_in(&modpack::packs_dir())).await
}

#[tauri::command]
async fn pack_save(state: State<'_, AppState>, pack: Modpack) -> Result<()> {
    validate_pack_name(&pack.name)?;
    let _guard = state.inner.packs_lock.lock().await;
    run_blocking_result(move || modpack::save_in(&modpack::packs_dir(), &pack).map(|_| ())).await
}

#[tauri::command]
async fn pack_delete(state: State<'_, AppState>, name: String) -> Result<()> {
    validate_pack_name(&name)?;
    let _guard = state.inner.packs_lock.lock().await;
    run_blocking_result(move || modpack::delete_in(&modpack::packs_dir(), &name)).await
}

#[derive(Serialize)]
struct DraftPack {
    pack: Modpack,
    /// Hand-installed mods that can't go in a pack.
    skipped: Vec<String>,
}

#[tauri::command]
async fn pack_from_installed(
    state: State<'_, AppState>,
    name: String,
    only_enabled: bool,
) -> Result<DraftPack> {
    validate_pack_name(&name)?;
    let st = state.inner().clone();
    run_blocking_result(move || {
        let installed = install::list_installed(&st.mods_dir()?)?;
        let (pack, skipped) = modpack::from_installed(&name, &installed, only_enabled);
        Ok(DraftPack { pack, skipped })
    })
    .await
}

#[tauri::command]
async fn pack_from_folders(
    state: State<'_, AppState>,
    name: String,
    folders: Vec<String>,
) -> Result<DraftPack> {
    validate_pack_name(&name)?;
    let st = state.inner().clone();
    run_blocking_result(move || {
        let (pack, skipped) = bulk::pack_from_folders(&st.mods_dir()?, &name, &folders)?;
        Ok(DraftPack { pack, skipped })
    })
    .await
}

#[tauri::command]
async fn pack_code(pack: Modpack) -> Result<String> {
    run_blocking_result(move || modpack::to_code(&pack)).await
}

#[tauri::command]
async fn pack_parse(text: String) -> Result<Modpack> {
    run_blocking_result(move || modpack::parse(&text)).await
}

#[tauri::command]
async fn pack_install(
    state: State<'_, AppState>,
    pack: Modpack,
    exclusive: bool,
) -> Result<PackReport> {
    validate_pack_name(&pack.name)?;
    let st = state.inner().clone();
    let _guard = st.inner.fs_lock.lock().await;
    let pack_name = pack.name.clone();
    let st_bg = st.clone();
    let mods_dir = run_blocking_result(move || {
        let mods_dir = st_bg.mods_dir()?;
        if let Ok(b) = saves::backup(&mods_dir, &format!("before installing modpack {pack_name}")) {
            st_bg.record_backup_at(b.created_at);
        }
        Ok(mods_dir)
    })
    .await?;
    let idx = st.index_or_disk_cache().await?;
    install::install_pack(&st.inner.client, &mods_dir, &idx, &pack, exclusive).await
}

#[tauri::command]
async fn pack_export_file(
    app: AppHandle,
    state: State<'_, AppState>,
    pack: Modpack,
) -> Result<String> {
    validate_pack_name(&pack.name)?;
    let _guard = state.inner.packs_lock.lock().await;
    run_blocking_result(move || {
        let p = modpack::export_file(&pack)?;
        let _ = app.opener().reveal_item_in_dir(&p);
        Ok(p.to_string_lossy().into_owned())
    })
    .await
}

// ----- backups -----

#[tauri::command]
async fn backups_list() -> Result<Vec<Backup>> {
    run_blocking(saves::list_backups).await
}

#[tauri::command]
async fn backup_now(state: State<'_, AppState>) -> Result<Backup> {
    let st = state.inner().clone();
    let st_op = st.clone();
    st.run_mods_blocking(move |mods_dir| {
        let b = saves::backup(&mods_dir, "made by hand")?;
        st_op.record_backup_at(b.created_at);
        Ok(b)
    })
    .await
}

#[tauri::command]
async fn backup_restore(state: State<'_, AppState>, file: String) -> Result<()> {
    validate_backup_file(&file)?;
    let st = state.inner().clone();
    let st_op = st.clone();
    st.run_mods_blocking(move |mods_dir| {
        saves::restore(&mods_dir, &file)?;
        st_op.record_backup_at(now_unix());
        Ok(())
    })
    .await
}

// ----- full setup backups (.bmmbackup) -----

#[tauri::command]
async fn setup_backup_export(
    include_saves: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SnapshotExportResult> {
    let st = state.inner().clone();
    // Hold the mutation lock so a concurrent install cannot tear the snapshot.
    let _guard = st.inner.fs_lock.lock().await;
    let st_bg = st.clone();
    run_blocking_result(move || {
        let dirs = SnapshotDirs::for_app(st_bg.mods_dir()?);
        let settings = st_bg.settings();
        let idx = st_bg
            .cached_index()
            .unwrap_or_else(|| Arc::new(ModIndex::default()));
        let dest = snapshot::default_export_dir()?;
        let res = snapshot::export_snapshot_to_file(&dirs, &settings, &idx, include_saves, &dest)?;
        let _ = app
            .opener()
            .reveal_item_in_dir(std::path::Path::new(&res.path));
        Ok(res)
    })
    .await
}

#[tauri::command]
async fn setup_backup_inspect(
    data_b64: String,
    state: State<'_, AppState>,
) -> Result<SnapshotPreview> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let bytes = snapshot::decode_base64(&data_b64)?;
        let idx = st
            .load_disk_cache_blocking()
            .map(|c| c.index.clone())
            .unwrap_or_else(|| Arc::new(ModIndex::default()));
        let installed = match st.paths().mods_dir {
            Some(d) => install::list_installed(&d)?,
            None => vec![],
        };
        snapshot::inspect_snapshot(&bytes, &idx, &installed)
    })
    .await
}

#[tauri::command]
async fn setup_backup_restore(
    data_b64: String,
    options: RestoreOptions,
    state: State<'_, AppState>,
) -> Result<RestoreReport> {
    let st = state.inner().clone();
    let _guard = st.inner.fs_lock.lock().await;
    let st_prep = st.clone();
    let (bytes, dirs, idx, current_settings) = run_blocking_result(move || {
        let bytes = snapshot::decode_base64(&data_b64)?;
        let dirs = SnapshotDirs::for_app(st_prep.mods_dir()?);
        let idx = st_prep
            .load_disk_cache_blocking()
            .map(|c| c.index.clone())
            .unwrap_or_else(|| Arc::new(ModIndex::default()));
        let current_settings = (*st_prep.settings()).clone();
        Ok((bytes, dirs, idx, current_settings))
    })
    .await?;
    let (report, updated_settings) = snapshot::restore_snapshot(
        &st.inner.client,
        &bytes,
        &dirs,
        &idx,
        &current_settings,
        &options,
    )
    .await?;
    if report.settings_restored {
        let st_save = st.clone();
        run_blocking_result(move || {
            let settings = normalize_and_validate_settings(updated_settings)?;
            let _save_guard = st_save
                .inner
                .settings_save_lock
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            settings.save()?;
            st_save.apply_saved_settings(settings);
            Ok(())
        })
        .await?;
    }
    if report.safety_backup_created {
        st.record_backup_at(now_unix());
    }
    Ok(report)
}

// ----- profiles -----

#[derive(Serialize)]
struct ProfilesInfo {
    profiles: Vec<Profile>,
    active: Option<String>,
}

fn read_profiles_info() -> ProfilesInfo {
    let p = Profiles::default();
    ProfilesInfo {
        profiles: p.list(),
        active: p.active(),
    }
}

#[tauri::command]
async fn profiles_list() -> Result<ProfilesInfo> {
    run_blocking(read_profiles_info).await
}

#[tauri::command]
async fn profile_create(state: State<'_, AppState>, name: String) -> Result<Profile> {
    validate_profile_name(&name)?;
    state
        .run_mods_blocking(move |mods_dir| {
            let p = Profiles::default();
            // stash the one we're leaving first so nothing is lost
            p.save_current(&mods_dir)?;
            p.create(&mods_dir, &name)
        })
        .await
}

#[tauri::command]
async fn profile_switch(state: State<'_, AppState>, name: String) -> Result<Vec<String>> {
    validate_profile_name(&name)?;
    let st = state.inner().clone();
    let st_op = st.clone();
    st.run_mods_blocking(move |mods_dir| {
        let res = Profiles::default().switch(&mods_dir, &name)?;
        st_op.record_backup_at(now_unix());
        Ok(res)
    })
    .await
}

#[tauri::command]
async fn profile_delete(state: State<'_, AppState>, name: String) -> Result<()> {
    validate_profile_name(&name)?;
    state
        .run_fs_blocking(move || Profiles::default().delete(&name))
        .await
}

// ----- mod settings + crashes -----

#[tauri::command]
async fn mod_config_get(state: State<'_, AppState>, folder: String) -> Result<ModConfig> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let mods_dir = st.mods_dir()?;
        let m = installed_folder(&mods_dir, &folder)?;
        saves::read_config(&mods_dir, &m)
    })
    .await
}

#[tauri::command]
async fn mod_config_set(state: State<'_, AppState>, mod_id: String, value: Lua) -> Result<()> {
    validate_mod_id(&mod_id)?;
    state
        .run_mods_blocking(move |mods_dir| saves::write_config(&mods_dir, &mod_id, &value))
        .await
}

// ----- performance -----

fn perf_with<F>(mods_dir: &Path, op: F) -> Result<PerfStatus>
where
    F: FnOnce(&Path, &Path) -> Result<PerfStatus>,
{
    let root = saves::save_root(mods_dir)?;
    let mut st = op(&root, mods_dir)?;
    st.game_running = perf::game_running();
    Ok(st)
}

fn refuse_if_running() -> Result<()> {
    if perf::game_running() {
        return Err(Error::msg(
            "close Balatro first. it saves its settings when it quits, which would undo this.",
        ));
    }
    Ok(())
}

#[tauri::command]
async fn perf_status(state: State<'_, AppState>) -> Result<PerfStatus> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let mods_dir = st.mods_dir()?;
        perf_with(&mods_dir, |root, mods| {
            Ok(perf::status_in(root, Some(mods), &perf::state_dir()))
        })
    })
    .await
}

#[tauri::command]
async fn perf_apply(state: State<'_, AppState>, ids: Vec<String>) -> Result<PerfStatus> {
    state
        .run_mods_blocking(move |mods_dir| {
            refuse_if_running()?;
            perf_with(&mods_dir, |root, mods| {
                perf::apply_in(root, Some(mods), &perf::state_dir(), &ids)
            })
        })
        .await
}

#[tauri::command]
async fn perf_undo(state: State<'_, AppState>) -> Result<PerfStatus> {
    state
        .run_mods_blocking(move |mods_dir| {
            refuse_if_running()?;
            perf_with(&mods_dir, |root, mods| {
                perf::undo_in(root, Some(mods), &perf::state_dir())
            })
        })
        .await
}

#[tauri::command]
async fn perf_set_amulet_anims(state: State<'_, AppState>, skip: bool) -> Result<PerfStatus> {
    state
        .run_mods_blocking(move |mods_dir| {
            refuse_if_running()?;
            perf_with(&mods_dir, |root, mods| {
                perf::set_amulet_skip_anims(root, skip)?;
                Ok(perf::status_in(root, Some(mods), &perf::state_dir()))
            })
        })
        .await
}

/// Release notes (or recent commits) between the installed version and what's
/// on GitHub. Talks only to api.github.com.
#[tauri::command]
async fn mod_changelog(state: State<'_, AppState>, id: String) -> Result<ModChangelog> {
    let st = state.inner().clone();
    let st_bg = st.clone();
    let (entry, installed_version) = run_blocking_result(move || {
        let cached = st_bg
            .cached_index_entry()
            .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
        let entry = cached
            .get(&id)
            .cloned()
            .ok_or_else(|| Error::msg("unknown mod"))?;
        let installed_version = match st_bg.paths().mods_dir {
            Some(dir) => install::list_installed(&dir).ok().and_then(|mods| {
                mods.into_iter().find_map(|m| {
                    let marker = m.marker?;
                    (marker.id == id).then_some(marker.version)
                })
            }),
            None => None,
        };
        Ok((entry, installed_version))
    })
    .await?;
    changelog::fetch_changelog(&st.inner.client, &entry, installed_version.as_deref()).await
}

/// Turned-on mods that would clash with this mod if it were installed now.
#[tauri::command]
async fn conflicts_before_install(state: State<'_, AppState>, id: String) -> Result<Vec<String>> {
    let Some(entry) = state.cached_index_entry().and_then(|idx| idx.get(&id).cloned()) else {
        return Ok(Vec::new());
    };
    let st = state.inner().clone();
    run_blocking_result(move || match st.mods_dir() {
        Ok(d) => Ok(install::conflicts_before_install(
            &install::list_installed(&d).unwrap_or_default(),
            &entry,
        )),
        Err(_) => Ok(Vec::new()),
    })
    .await
}

#[tauri::command]
async fn last_crash(state: State<'_, AppState>) -> Result<Option<Crash>> {
    let st = state.inner().clone();
    run_blocking_result(move || match st.mods_dir() {
        Ok(d) => saves::last_crash(&d),
        Err(_) => Ok(None),
    })
    .await
}

/// Drain startup deep links once. Later calls return an empty list.
#[tauri::command]
fn take_pending_deep_links(state: State<'_, AppState>) -> Vec<String> {
    state
        .inner
        .pending_deep_links
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain_and_mark_ready()
}

// ----- batched startup -----

/// Everything the UI needs to paint its first frame, in one IPC round trip.
/// Local I/O only: never touches the network.
#[derive(Serialize)]
struct BootstrapData {
    status: Status,
    settings: Arc<Settings>,
    installed: Vec<InstalledMod>,
    profiles: ProfilesInfo,
    crash: Option<Crash>,
    /// In-memory or on-disk cached mod list (possibly stale).
    cached_index: Option<Arc<ModIndex>>,
    /// True when `cached_index` is young enough that no refetch is needed.
    index_fresh: bool,
}

async fn bootstrap_inner(st: AppState) -> Result<BootstrapData> {
    use tauri::async_runtime::spawn_blocking;
    let join_err = |e: tauri::Error| Error::msg(format!("background task failed: {e}"));

    let h_index = {
        let st = st.clone();
        spawn_blocking(move || st.load_disk_cache_blocking())
    };
    let h_profiles = spawn_blocking(read_profiles_info);

    let paths = match st.try_cached_paths() {
        Some(p) => p,
        None => {
            let st_paths = st.clone();
            spawn_blocking(move || st_paths.paths())
                .await
                .map_err(join_err)?
        }
    };

    let h_status = {
        let st = st.clone();
        let paths = paths.clone();
        spawn_blocking(move || st.compute_status(paths))
    };
    let h_installed = {
        let mods_dir = paths.mods_dir.clone();
        spawn_blocking(move || match mods_dir {
            Some(d) => install::list_installed(&d).unwrap_or_default(),
            None => vec![],
        })
    };
    let h_crash = {
        let mods_dir = paths.mods_dir.clone();
        spawn_blocking(move || mods_dir.and_then(|d| saves::last_crash(&d).ok()).flatten())
    };

    let status = h_status.await.map_err(join_err)?;
    let installed = h_installed.await.map_err(join_err)?;
    let crash = h_crash.await.map_err(join_err)?;
    let profiles = h_profiles.await.map_err(join_err)?;
    let cached = h_index.await.map_err(join_err)?;
    Ok(BootstrapData {
        status,
        settings: st.settings(),
        installed,
        profiles,
        crash,
        index_fresh: cached
            .as_ref()
            .is_some_and(|c| is_index_fresh(c.index.generated_at, now_unix())),
        cached_index: cached.map(|c| c.index.clone()),
    })
}

/// Batched startup state. Runs every local read in parallel on the blocking
/// pool. Individual failures degrade to empty values (like the frontend's
/// own `catch` fallbacks did) so one broken folder can't block the first paint.
#[tauri::command]
async fn bootstrap(state: State<'_, AppState>) -> Result<BootstrapData> {
    bootstrap_inner(state.inner().clone()).await
}

/// The mod list from memory or the disk cache, even if stale. No network.
#[tauri::command]
async fn load_cached_index(state: State<'_, AppState>) -> Result<Option<Arc<ModIndex>>> {
    let st = state.inner().clone();
    run_blocking(move || st.load_disk_cache_blocking().map(|c| c.index.clone())).await
}

/// Scan the current setup for missing deps, conflicts, broken folders, and an
/// outdated or duplicate Lovely install. `lovely_latest` is the version the UI
/// already fetched, so this stays offline.
#[tauri::command]
async fn run_diagnostics(
    lovely_latest: Option<String>,
    state: State<'_, AppState>,
) -> Result<DiagnosticReport> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let paths = st.paths();
        let idx = st
            .load_disk_cache_blocking()
            .map(|c| c.index.clone())
            .unwrap_or_else(|| Arc::new(ModIndex::default()));
        let installed = match paths.mods_dir.as_deref() {
            Some(d) => install::list_installed(d)?,
            None => vec![],
        };
        Ok(diagnostics::diagnose(
            &paths,
            &idx,
            &installed,
            lovely_latest.as_deref(),
        ))
    })
    .await
}

/// Drop the extra Lovely DLL when both `winmm.dll` and `version.dll` are present.
#[tauri::command]
async fn clean_duplicate_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let st = state.inner().clone();
    let _guard = st.inner.lovely_lock.lock().await;
    let st_bg = st.clone();
    run_blocking_result(move || diagnostics::clean_duplicate_lovely(&st_bg.paths())).await
}

mod share_cmds;

// ----- joker creator -----

#[tauri::command]
async fn creator_list() -> Result<Vec<creator::CreatorMod>> {
    run_blocking_result(|| creator::Store::from_config().list()).await
}

#[tauri::command]
async fn creator_save(r#mod: creator::CreatorMod) -> Result<creator::CreatorMod> {
    run_blocking_result(move || creator::Store::from_config().save(r#mod)).await
}

#[tauri::command]
async fn creator_delete(state: State<'_, AppState>, id: String) -> Result<()> {
    let st = state.inner().clone();
    let _guard = st.inner.fs_lock.lock().await;
    let st_bg = st.clone();
    run_blocking_result(move || {
        let mods = st_bg.mods_dir().ok();
        creator::Store::from_config().delete(&id, mods.as_deref())
    })
    .await
}

#[tauri::command]
async fn creator_set_art(
    id: String,
    joker_key: String,
    png1x: String,
    png2x: String,
) -> Result<()> {
    run_blocking_result(move || {
        creator::Store::from_config().set_art(&id, &joker_key, &png1x, &png2x)
    })
    .await
}

#[tauri::command]
async fn creator_get_art(id: String, joker_key: String) -> Result<Option<String>> {
    run_blocking_result(move || creator::Store::from_config().get_art(&id, &joker_key)).await
}

#[tauri::command]
async fn creator_build(r#mod: creator::CreatorMod) -> Result<creator::GeneratedMod> {
    run_blocking_result(move || creator::build(&r#mod)).await
}

#[tauri::command]
async fn creator_item_lua(
    r#mod: creator::CreatorMod,
    list: String,
    key: String,
) -> Result<creator::ItemLua> {
    run_blocking_result(move || creator::item_lua(&r#mod, &list, &key)).await
}

#[tauri::command]
async fn creator_check_lua(code: String, slot: creator::CodeSlot) -> Vec<creator::LuaProblem> {
    tauri::async_runtime::spawn_blocking(move || creator::check_lua(&code, slot))
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn creator_install(state: State<'_, AppState>, id: String) -> Result<creator::InstallResult> {
    let st = state.inner().clone();
    let game_dir = st.paths().game_dir;
    st.run_mods_blocking(move |mods| {
        creator::Store::from_config().install_at(&id, &mods, game_dir.as_deref())
    })
    .await
}

/// Install the creation, write the one-shot test-run helper, start the game.
#[tauri::command]
async fn creator_test_run(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    plan: creator::TestPlan,
) -> Result<creator::InstallResult> {
    let st = state.inner().clone();
    let game_dir = st.paths().game_dir;
    let result = st
        .run_mods_blocking(move |mods| {
            creator::Store::from_config().prepare_test_run(&id, &plan, &mods, game_dir.as_deref())
        })
        .await?;
    let url = launch_game_url(false);
    run_blocking_result(move || {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| Error::msg(e.to_string()))
    })
    .await?;
    Ok(result)
}

#[tauri::command]
async fn creator_uninstall(state: State<'_, AppState>, id: String) -> Result<()> {
    let st = state.inner().clone();
    st.run_mods_blocking(move |mods| creator::Store::from_config().uninstall(&id, &mods))
        .await
}

#[tauri::command]
async fn creator_status(state: State<'_, AppState>, id: String) -> Result<creator::CreatorStatus> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let mods = st.mods_dir().ok();
        creator::Store::from_config().status(&id, mods.as_deref())
    })
    .await
}

#[tauri::command]
async fn creator_set_sound(id: String, key: String, data: String, ext: String) -> Result<()> {
    run_blocking_result(move || creator::Store::from_config().set_sound(&id, &key, &data, &ext))
        .await
}

#[tauri::command]
async fn creator_get_sound(id: String, key: String) -> Result<Option<String>> {
    run_blocking_result(move || creator::Store::from_config().get_sound(&id, &key)).await
}

#[tauri::command]
async fn creator_list_atlases(state: State<'_, AppState>) -> Result<Vec<creator::AtlasInfo>> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let game = st.paths().game_dir;
        creator::list_atlases(game.as_deref())
    })
    .await
}

#[tauri::command]
async fn creator_atlas_image(state: State<'_, AppState>, key: String) -> Result<String> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let game = st.paths().game_dir;
        creator::atlas_image(game.as_deref(), &key)
    })
    .await
}

#[tauri::command]
async fn creator_export(app: AppHandle, id: String) -> Result<creator::ExportResult> {
    run_blocking_result(move || {
        let path = creator::Store::from_config().export(&id)?;
        let _ = app.opener().reveal_item_in_dir(&path);
        Ok(creator::ExportResult {
            path: path.to_string_lossy().into_owned(),
        })
    })
    .await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new(Settings::load());
    let prewarm_state = state.clone();
    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        // a second launch (e.g. from a balatro-mod-menu:// link) focuses this window instead
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            // tauri-plugin-deep-link only inspects single-arg launches (argv.len() == 2);
            // forward validated deep links when extra CLI args/flags are present too.
            if argv.len() > 2 {
                let links = extract_deep_links_from_argv(&argv);
                if !links.is_empty() {
                    if let Some(state) = app.try_state::<AppState>() {
                        for link in &links {
                            state.push_pending_deep_link(link);
                        }
                    }
                    let _ = app.emit("deep-link://new-url", links);
                }
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }));
        builder = builder
            .plugin(tauri_plugin_updater::Builder::new().build())
            .plugin(tauri_plugin_process::init());
    }
    builder
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(move |app| {
            // linux and windows dev builds need the link scheme registered at runtime
            #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
            {
                let _ = app.deep_link().register_all();
            }
            // Buffer startup deep links before the webview mounts its listener.
            let state = app.state::<AppState>();
            if let Ok(Some(urls)) = app.deep_link().get_current() {
                for url in urls {
                    state.push_pending_deep_link(url.as_str());
                }
            }
            let args: Vec<String> = std::env::args().collect();
            for url in extract_deep_links_from_argv(&args) {
                state.push_pending_deep_link(&url);
            }
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| {
                let state = handle.state::<AppState>();
                for url in event.urls() {
                    state.push_pending_deep_link(url.as_str());
                }
            });
            prewarm_state.prewarm();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            load_cached_index,
            status,
            get_settings,
            save_settings,
            load_index,
            get_description,
            list_installed,
            install_mod,
            install_from_url,
            set_enabled,
            uninstall,
            bulk_set_enabled,
            bulk_uninstall,
            install_lovely,
            lovely_latest,
            uninstall_lovely,
            open_mods_folder,
            open_folder,
            open_url,
            launch_game,
            packs_list,
            pack_save,
            pack_delete,
            pack_from_installed,
            pack_from_folders,
            pack_code,
            pack_parse,
            pack_install,
            pack_export_file,
            backups_list,
            backup_now,
            backup_restore,
            setup_backup_export,
            setup_backup_inspect,
            setup_backup_restore,
            profiles_list,
            profile_create,
            profile_switch,
            profile_delete,
            mod_config_get,
            mod_config_set,
            mod_changelog,
            mod_page,
            last_crash,
            conflicts_before_install,
            take_pending_deep_links,
            run_diagnostics,
            clean_duplicate_lovely,
            perf_status,
            perf_apply,
            perf_undo,
            perf_set_amulet_anims,
            creator_list,
            creator_save,
            creator_delete,
            creator_set_art,
            creator_get_art,
            creator_set_sound,
            creator_get_sound,
            creator_list_atlases,
            creator_atlas_image,
            creator_build,
            creator_item_lua,
            creator_check_lua,
            creator_install,
            creator_test_run,
            creator_uninstall,
            creator_status,
            creator_export,
            share_cmds::share_status,
            share_cmds::share_github_device_start,
            share_cmds::share_github_device_poll,
            share_cmds::share_github_token,
            share_cmds::share_github_sign_out,
            share_cmds::share_publish,
            share_cmds::share_thunderstore_sign_in,
            share_cmds::share_thunderstore_sign_out,
            share_cmds::share_thunderstore_export,
            share_cmds::share_thunderstore_publish,
            share_cmds::share_remix,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;
    use mm_core::model::Source;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static COUNTER: AtomicU64 = AtomicU64::new(0);
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let p = std::env::temp_dir().join(format!(
                "bmm-tauri-test-{}-{}-{n}",
                label,
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("create temp test dir");
            Self(p)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn make_fake_game_exe(game_dir: &Path) {
        if cfg!(target_os = "macos") {
            std::fs::create_dir_all(game_dir.join("Balatro.app")).unwrap();
        } else {
            std::fs::write(game_dir.join("Balatro.exe"), b"stub").unwrap();
        }
    }

    fn synthetic_index(count: usize, generated_at: i64) -> ModIndex {
        let mods = (0..count)
            .map(|i| ModEntry {
                id: format!("bmi:Author{i}@Mod{i}"),
                source: Source::Bmi,
                title: format!("Mod {i}"),
                author: format!("Author {i}"),
                summary: format!("Summary text for mod number {i} in the Balatro catalog."),
                categories: vec!["Content".into(), "Joker".into()],
                version: format!("1.{}.0", i % 20),
                download_url: format!("https://example.com/mods/mod-{i}.zip"),
                repo: Some(format!("https://github.com/author{i}/mod{i}")),
                thumbnail_url: Some(format!("https://example.com/thumbs/{i}.jpg")),
                updated_at: Some(generated_at - (i as i64) * 60),
                downloads: Some((count - i) as u64 * 10),
                requires: vec!["bmi:Steamodded@smods".into()],
                ..Default::default()
            })
            .collect();
        ModIndex { generated_at, mods }
    }

    #[test]
    fn cached_index_o1_lookup_matches_linear() {
        let mut idx = synthetic_index(1000, now_unix());
        let mut dup = idx.mods[0].clone();
        dup.title = "Duplicate Later Entry".into();
        idx.mods.push(dup);
        let cached = CachedIndex::new(idx.clone());

        for probe in [
            "bmi:Author0@Mod0",
            "bmi:Author500@Mod500",
            "bmi:Author999@Mod999",
            "bmi:Missing@Nope",
        ] {
            assert_eq!(cached.get(probe), idx.get(probe));
        }
        assert_eq!(cached.get("bmi:Author0@Mod0").unwrap().title, "Mod 0");
    }

    #[test]
    fn settings_selective_cache_invalidation() {
        let tmp = TempDir::new("invalidation");
        let mods_dir = tmp.path().join("Mods");
        std::fs::create_dir_all(&mods_dir).unwrap();

        let initial = Settings {
            game_dir: Some(tmp.path().to_path_buf()),
            mods_dir: Some(mods_dir.clone()),
            ..Settings::default()
        };
        let state = AppState::new(initial.clone());

        let p0 = state.paths();
        assert_eq!(p0.mods_dir.as_deref(), Some(mods_dir.as_path()));
        assert!(state.try_cached_paths().is_some());

        let idx_arc = state
            .set_index(synthetic_index(10, now_unix()))
            .index
            .clone();
        let desc_key = ("bmi:Author0@Mod0".to_string(), "1.0.0".to_string());
        state.put_cached_description(desc_key.clone(), "# README".into());

        let s1 = state.settings();
        let s2 = state.settings();
        assert!(Arc::ptr_eq(&s1, &s2));

        let mut fav_only = initial.clone();
        fav_only.favorites.push("bmi:Author0@Mod0".into());
        fav_only.auto_update_mods = true;
        state.apply_saved_settings(fav_only.clone());

        assert!(state.try_cached_paths().is_some());
        assert!(state.is_current_index(&idx_arc));
        assert_eq!(
            state.get_cached_description(&desc_key).as_deref(),
            Some("# README")
        );

        let mut new_paths = fav_only.clone();
        new_paths.mods_dir = Some(tmp.path().join("OtherMods"));
        state.apply_saved_settings(new_paths.clone());

        assert!(state.try_cached_paths().is_none());
        assert!(state.is_current_index(&idx_arc));
        assert_eq!(
            state.get_cached_description(&desc_key).as_deref(),
            Some("# README")
        );

        let mut new_sources = new_paths;
        new_sources.use_thunderstore = !new_sources.use_thunderstore;
        state.apply_saved_settings(new_sources);

        assert!(state.cached_index().is_none());
        assert!(state.get_cached_description(&desc_key).is_none());
    }

    #[test]
    fn compute_status_detects_vanished_game_dir() {
        let tmp = TempDir::new("status-vanish");
        let game_dir = tmp.path().join("Balatro");
        let mods_dir = tmp.path().join("Mods");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::create_dir_all(&mods_dir).unwrap();
        make_fake_game_exe(&game_dir);

        let state = AppState::new(Settings {
            game_dir: Some(game_dir.clone()),
            mods_dir: Some(mods_dir),
            ..Settings::default()
        });

        let paths = state.paths();
        let st1 = state.compute_status(paths.clone());
        assert!(st1.game_found);

        if cfg!(target_os = "macos") {
            std::fs::remove_dir_all(game_dir.join("Balatro.app")).unwrap();
        } else {
            std::fs::remove_file(game_dir.join("Balatro.exe")).unwrap();
        }
        let st2 = state.compute_status(paths);
        assert!(!st2.game_found);
    }

    #[test]
    fn description_cache_keys_by_version_and_bounds_size() {
        let state = AppState::new(Settings::default());
        let k1 = ("ts:Owner-Mod".to_string(), "1.0.0".to_string());
        let k2 = ("ts:Owner-Mod".to_string(), "2.0.0".to_string());
        state.put_cached_description(k1.clone(), "v1 docs".into());

        assert_eq!(
            state.get_cached_description(&k1).as_deref(),
            Some("v1 docs")
        );
        assert_eq!(state.get_cached_description(&k2), None);

        for i in 0..=MAX_CACHED_DESCRIPTIONS {
            state.put_cached_description((format!("mod-{i}"), "1.0".into()), "body".into());
        }
        let len = state
            .inner
            .descriptions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len();
        assert!(len <= MAX_CACHED_DESCRIPTIONS);
    }

    #[test]
    fn mod_page_cache_keys_by_version_expires_errors_sooner_and_bounds_size() {
        let state = AppState::new(Settings::default());
        let k1 = ("ts:Owner-Mod".to_string(), "1.0.0".to_string());
        let k2 = ("ts:Owner-Mod".to_string(), "2.0.0".to_string());
        state.put_cached_mod_page(k1.clone(), Arc::new(ModPage::default()));
        assert!(state.get_cached_mod_page(&k1).is_some());
        assert!(state.get_cached_mod_page(&k2).is_none());

        // A page with a notice is only reused for the short retry window.
        let with_notice = Arc::new(ModPage {
            notices: vec!["rate limited".into()],
            ..ModPage::default()
        });
        state.inner.mod_pages.lock().unwrap().insert(
            k2.clone(),
            (
                with_notice,
                Instant::now() - MOD_PAGE_RETRY_TTL - Duration::from_secs(1),
            ),
        );
        assert!(state.get_cached_mod_page(&k2).is_none());

        for i in 0..=MAX_MOD_PAGES {
            state.put_cached_mod_page(
                (format!("mod-{i}"), "1.0".into()),
                Arc::new(ModPage::default()),
            );
        }
        assert!(state.inner.mod_pages.lock().unwrap().len() <= MAX_MOD_PAGES);
    }

    #[test]
    fn lovely_latest_and_backup_recency_caches() {
        let state = AppState::new(Settings::default());
        assert_eq!(state.cached_lovely_latest(), None);
        state.set_lovely_latest("v0.9.0".into());
        assert_eq!(state.cached_lovely_latest().as_deref(), Some("v0.9.0"));

        let now = now_unix();
        assert!(!state.has_recent_backup_cached(now));
        state.record_backup_at(now);
        assert!(state.has_recent_backup_cached(now + 10));
        assert!(!state.has_recent_backup_cached(now + AUTO_BACKUP_COOLDOWN_SECS + 1));

        state.record_backup_at(now - 5000);
        assert!(state.has_recent_backup_cached(now + 10));

        // A far-future stamp must not replace a real backup or count as recent.
        state.record_backup_at(now + 10_000);
        assert!(state.has_recent_backup_cached(now + 10));
        let future_only = AppState::new(Settings::default());
        future_only.record_backup_at(now + 10_000);
        assert!(!future_only.has_recent_backup_cached(now));
        future_only.record_backup_at(now + 60);
        assert!(future_only.has_recent_backup_cached(now));
    }

    #[test]
    fn is_current_index_detects_superseded_writes() {
        let state = AppState::new(Settings::default());
        let arc_a = state
            .set_index(synthetic_index(5, now_unix()))
            .index
            .clone();
        assert!(state.is_current_index(&arc_a));

        let arc_b = state
            .set_index(synthetic_index(6, now_unix()))
            .index
            .clone();
        assert!(!state.is_current_index(&arc_a));
        assert!(state.is_current_index(&arc_b));
    }

    #[test]
    fn bootstrap_inner_batches_state_and_matches_ipc_contract() {
        let tmp = TempDir::new("bootstrap");
        let game_dir = tmp.path().join("Balatro");
        let mods_dir = tmp.path().join("Mods");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::create_dir_all(mods_dir.join("ModAlpha")).unwrap();
        std::fs::create_dir_all(mods_dir.join("ModBeta")).unwrap();
        std::fs::write(mods_dir.join("ModBeta").join(install::IGNORE), b"").unwrap();
        make_fake_game_exe(&game_dir);

        let state = AppState::new(Settings {
            game_dir: Some(game_dir),
            mods_dir: Some(mods_dir),
            ..Settings::default()
        });
        let fresh_arc = state
            .set_index(synthetic_index(25, now_unix()))
            .index
            .clone();

        let data = tauri::async_runtime::block_on(bootstrap_inner(state.clone())).unwrap();
        assert!(data.status.game_found);
        assert_eq!(data.installed.len(), 2);
        assert!(
            data.installed
                .iter()
                .any(|m| m.folder == "ModAlpha" && m.enabled)
        );
        assert!(
            data.installed
                .iter()
                .any(|m| m.folder == "ModBeta" && !m.enabled)
        );
        assert!(data.index_fresh);
        assert!(Arc::ptr_eq(data.cached_index.as_ref().unwrap(), &fresh_arc));
        assert!(Arc::ptr_eq(&data.settings, &state.settings()));

        let json = serde_json::to_value(&data).unwrap();
        for key in [
            "status",
            "settings",
            "installed",
            "profiles",
            "crash",
            "cached_index",
            "index_fresh",
        ] {
            assert!(json.get(key).is_some(), "missing BootstrapData key {key}");
        }

        let stale_ts = now_unix() - INDEX_MAX_AGE_SECS - 120;
        let stale_arc = state.set_index(synthetic_index(25, stale_ts)).index.clone();
        let stale_data = tauri::async_runtime::block_on(bootstrap_inner(state)).unwrap();
        assert!(!stale_data.index_fresh);
        assert!(Arc::ptr_eq(
            stale_data.cached_index.as_ref().unwrap(),
            &stale_arc
        ));
    }

    #[test]
    fn run_blocking_offloads_work_and_propagates_errors() {
        let ok: usize = tauri::async_runtime::block_on(run_blocking(|| 21 * 2)).unwrap();
        assert_eq!(ok, 42);

        let err: Result<()> =
            tauri::async_runtime::block_on(run_blocking_result(|| Err(Error::msg("boom"))));
        assert!(err.is_err());
    }

    #[test]
    fn perf_before_vs_after_benchmarks() {
        let tmp = TempDir::new("bench");
        let game_dir = tmp.path().join("Balatro");
        let mods_dir = tmp.path().join("Mods");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::create_dir_all(&mods_dir).unwrap();
        make_fake_game_exe(&game_dir);
        for i in 0..20 {
            let d = mods_dir.join(format!("InstalledMod{i:02}"));
            std::fs::create_dir_all(&d).unwrap();
            if i % 3 == 0 {
                std::fs::write(d.join(install::IGNORE), b"").unwrap();
            }
        }

        let state_auto = AppState::new(Settings::default());
        let t0 = Instant::now();
        for _ in 0..100 {
            let _ = std::hint::black_box(game::detect(None, None));
        }
        let detect_before = t0.elapsed();

        let _ = state_auto.paths();
        let t0 = Instant::now();
        for _ in 0..100 {
            let _ = std::hint::black_box(state_auto.paths());
        }
        let detect_after = t0.elapsed();

        let idx = synthetic_index(1000, now_unix());
        let cached_idx = CachedIndex::new(idx.clone());
        let probes: Vec<String> = (0..100)
            .map(|i| format!("bmi:Author{}@Mod{}", i * 10 + 9, i * 10 + 9))
            .collect();

        let t0 = Instant::now();
        for _ in 0..100 {
            for p in &probes {
                let _ = std::hint::black_box(idx.get(p));
            }
        }
        let lookup_before = t0.elapsed();

        let t0 = Instant::now();
        for _ in 0..100 {
            for p in &probes {
                let _ = std::hint::black_box(cached_idx.get(p));
            }
        }
        let lookup_after = t0.elapsed();

        let mut big_settings = Settings {
            game_dir: Some(game_dir),
            mods_dir: Some(mods_dir),
            ..Settings::default()
        };
        big_settings.favorites = (0..100).map(|i| format!("bmi:Author{i}@Mod{i}")).collect();
        let state = AppState::new(big_settings.clone());

        let t0 = Instant::now();
        for _ in 0..10_000 {
            let _ = std::hint::black_box(big_settings.clone());
        }
        let settings_before = t0.elapsed();

        let t0 = Instant::now();
        for _ in 0..10_000 {
            let _ = std::hint::black_box(state.settings());
        }
        let settings_after = t0.elapsed();

        let t0 = Instant::now();
        for _ in 0..20 {
            let s = big_settings.clone();
            let p1 = game::detect(s.game_dir.as_deref(), s.mods_dir.as_deref());
            let _status = state.compute_status(p1);
            let p2 = game::detect(s.game_dir.as_deref(), s.mods_dir.as_deref());
            let _installed = p2.mods_dir.as_deref().map(install::list_installed);
            let p3 = game::detect(s.game_dir.as_deref(), s.mods_dir.as_deref());
            let _crash = p3.mods_dir.as_deref().map(saves::last_crash);
            let _profiles = read_profiles_info();
            let _idx = std::hint::black_box(idx.clone());
        }
        let startup_before = t0.elapsed();

        let _ = state.set_index(idx.clone());
        let _ = state.paths();
        let t0 = Instant::now();
        tauri::async_runtime::block_on(async {
            for _ in 0..20 {
                let d = bootstrap_inner(state.clone()).await.unwrap();
                let _ = std::hint::black_box(d);
            }
        });
        let startup_after = t0.elapsed();

        let t0 = Instant::now();
        for _ in 0..100 {
            let _ = std::hint::black_box(saves::list_backups());
        }
        let backup_check_before = t0.elapsed();

        let now = now_unix();
        state.record_backup_at(now);
        let t0 = Instant::now();
        for _ in 0..100 {
            let _ = std::hint::black_box(state.has_recent_backup_cached(now + 5));
        }
        let backup_check_after = t0.elapsed();

        let t0 = Instant::now();
        let bytes = serde_json::to_vec(&idx).unwrap();
        let serialize_1000 = t0.elapsed();

        println!(
            "\n=== tauri-ipc BEFORE -> AFTER benchmarks ===\n\
             paths() x100:          {:>9.3?} -> {:>9.3?}\n\
             lookup(1k) x10k:       {:>9.3?} -> {:>9.3?}\n\
             settings() x10k:       {:>9.3?} -> {:>9.3?}\n\
             startup x20 (20 mods): {:>9.3?} -> {:>9.3?}\n\
             backup check x100:     {:>9.3?} -> {:>9.3?}\n\
             offloaded save_cache JSON ({} KB): {:>9.3?} -> 0ms on load_index return path",
            detect_before,
            detect_after,
            lookup_before,
            lookup_after,
            settings_before,
            settings_after,
            startup_before,
            startup_after,
            backup_check_before,
            backup_check_after,
            bytes.len() / 1024,
            serialize_1000,
        );

        assert!(detect_after < detect_before);
        assert!(lookup_after < lookup_before);
        assert!(settings_after < settings_before);
        assert!(backup_check_after < backup_check_before);
    }

    #[test]
    fn external_url_allows_only_safe_https_urls() {
        assert_eq!(
            validate_external_url("https://github.com/Steamodded/smods").unwrap(),
            "https://github.com/Steamodded/smods"
        );
        assert_eq!(
            validate_external_url("  https://example.com/mod.zip?v=1#top  ").unwrap(),
            "https://example.com/mod.zip?v=1#top"
        );
        assert!(validate_external_url("steam://uninstall/2379780").is_err());
        assert!(validate_external_url("steam://run/2379780//--evil").is_err());
        assert!(validate_external_url("http://example.com/mod.zip").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("https://").is_err());
        assert!(validate_external_url("https://.zip").is_err());
        assert!(validate_external_url("https://user:pass@example.com/mod.zip").is_err());
        assert!(validate_external_url("https://user@example.com/mod.zip").is_err());
        assert!(validate_external_url("https://example.com/mod\n.zip").is_err());
        assert!(validate_external_url("https://example.com/mod\0.zip").is_err());
    }

    #[test]
    fn launch_game_url_uses_steam_protocol_directly() {
        assert_eq!(launch_game_url(false), "steam://rungameid/2379780");
        assert_eq!(
            launch_game_url(true),
            "steam://run/2379780//--disable-mods/"
        );
    }

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "bmm-tauri-test-{}-{}-{}",
                label,
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn mod_folder_validation_blocks_reserved_hidden_and_traversal() {
        let tmp = TestDir::new("mod-folder");
        let mods = tmp.path();
        for dir in [
            "Cryptid",
            "lovely",
            "Lovely",
            ".mm-tmp",
            ".git",
            "Space Mod 日本語",
        ] {
            std::fs::create_dir_all(mods.join(dir)).unwrap();
        }
        assert!(validate_mod_folder(mods, "Cryptid").is_ok());
        assert!(validate_mod_folder(mods, "Space Mod 日本語").is_ok());
        assert!(validate_mod_folder(mods, "lovely").is_err());
        assert!(validate_mod_folder(mods, "Lovely").is_err());
        assert!(validate_mod_folder(mods, ".mm-tmp").is_err());
        assert!(validate_mod_folder(mods, ".git").is_err());
        assert!(validate_mod_folder(mods, "..").is_err());
        assert!(validate_mod_folder(mods, ".").is_err());
        assert!(validate_mod_folder(mods, "Cryptid/../lovely").is_err());
        assert!(validate_mod_folder(mods, "C:Cryptid").is_err());
        assert!(validate_mod_folder(mods, "Cryptid\0").is_err());
    }

    #[test]
    fn lovelyignore_handles_dir_and_file_edge_cases() {
        let tmp = TestDir::new("lovelyignore");
        let mod_dir = tmp.path().join("MyMod");
        std::fs::create_dir_all(&mod_dir).unwrap();

        toggle_lovelyignore(&mod_dir, false).unwrap();
        assert!(mod_dir.join(install::IGNORE).is_file());
        toggle_lovelyignore(&mod_dir, true).unwrap();
        assert!(!mod_dir.join(install::IGNORE).exists());
        toggle_lovelyignore(&mod_dir, true).unwrap();

        std::fs::create_dir_all(mod_dir.join(install::IGNORE).join("nested")).unwrap();
        toggle_lovelyignore(&mod_dir, true).unwrap();
        assert!(!mod_dir.join(install::IGNORE).exists());

        std::fs::create_dir_all(mod_dir.join(install::IGNORE)).unwrap();
        toggle_lovelyignore(&mod_dir, false).unwrap();
        assert!(mod_dir.join(install::IGNORE).is_file());

        let victim = tmp.path().join("victim.txt");
        std::fs::write(&victim, "keep me").unwrap();
        let ignore = mod_dir.join(install::IGNORE);
        std::fs::remove_file(&ignore).unwrap();
        #[cfg(unix)]
        let sym_res = std::os::unix::fs::symlink(&victim, &ignore);
        #[cfg(windows)]
        let sym_res = std::os::windows::fs::symlink_file(&victim, &ignore);
        if sym_res.is_ok() {
            toggle_lovelyignore(&mod_dir, false).unwrap();
            assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me");
            assert!(
                !std::fs::symlink_metadata(&ignore)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );

            std::fs::remove_file(&ignore).unwrap();
            let missing = tmp.path().join("does-not-exist");
            #[cfg(unix)]
            std::os::unix::fs::symlink(&missing, &ignore).unwrap();
            #[cfg(windows)]
            std::os::windows::fs::symlink_file(&missing, &ignore).unwrap();
            toggle_lovelyignore(&mod_dir, true).unwrap();
            assert!(std::fs::symlink_metadata(&ignore).is_err());
        }
    }

    #[test]
    fn command_parameter_validators_block_traversal_and_reserved_names() {
        assert!(validate_backup_file("1700000000_manual.zip").is_ok());
        assert!(validate_backup_file("C:evil.zip").is_err());
        assert!(validate_backup_file("../evil.zip").is_err());
        assert!(validate_backup_file("foo\0.zip").is_err());
        assert!(validate_backup_file("notazip.txt").is_err());

        assert!(validate_mod_id("Cryptid").is_ok());
        assert!(validate_mod_id("my_mod-1").is_ok());
        assert!(validate_mod_id("author.mod").is_ok());
        assert!(validate_mod_id(".hidden").is_err());
        assert!(validate_mod_id("trail.").is_err());
        assert!(validate_mod_id("a..b").is_err());
        assert!(validate_mod_id(" lead").is_err());
        assert!(validate_mod_id("trail ").is_err());
        assert!(validate_mod_id("CON").is_err());
        assert!(validate_mod_id("C:evil").is_err());
        assert!(validate_mod_id("foo:bar").is_err());
        assert!(validate_mod_id("../evil").is_err());
        assert!(validate_mod_id("a\0b").is_err());

        assert!(validate_pack_name("Cryptid Run").is_ok());
        assert!(validate_pack_name("").is_err());
        assert!(validate_pack_name("   ").is_err());
        assert!(validate_pack_name("../escape").is_err());
        assert!(validate_pack_name("a/b").is_err());

        assert!(validate_profile_name("Modded Run").is_ok());
        assert!(validate_profile_name("").is_err());
        assert!(validate_profile_name("   ").is_err());
        assert!(validate_profile_name("..").is_err());
        assert!(validate_profile_name("a/b").is_err());
        assert!(validate_profile_name("C:evil").is_err());
        assert!(validate_profile_name("CON").is_err());
        assert!(validate_profile_name("nul").is_err());
    }

    #[test]
    fn require_game_dir_rejects_non_game_directory() {
        let tmp = TestDir::new("gamedir");
        let empty = GamePaths {
            platform: game::Platform::current(),
            game_dir: Some(tmp.path().to_path_buf()),
            mods_dir: None,
            proton: false,
        };
        assert!(require_game_dir(&empty).is_err());

        let exe_name = if cfg!(target_os = "macos") {
            "Balatro.app"
        } else {
            "Balatro.exe"
        };
        std::fs::write(tmp.path().join(exe_name), b"").unwrap();
        assert_eq!(require_game_dir(&empty).unwrap(), tmp.path());
    }

    #[test]
    fn freshness_and_backup_recency_handle_skew_and_overflow() {
        let now = 1_700_000_000;
        assert!(is_index_fresh(now - 10, now));
        assert!(!is_index_fresh(now - INDEX_MAX_AGE_SECS, now));
        assert!(!is_index_fresh(i64::MIN, now));
        assert!(!is_index_fresh(now + 10_000, now));

        assert!(is_backup_recent(now - 60, now));
        assert!(!is_backup_recent(now - 600, now));
        assert!(!is_backup_recent(i64::MIN, now));
        assert!(!is_backup_recent(now + 10_000, now));
    }

    #[test]
    fn settings_validation_normalizes_paths_and_rejects_bad_sources() {
        let s = Settings {
            game_dir: Some(PathBuf::from("   ")),
            mods_dir: Some(PathBuf::from("  /tmp/Mods  ")),
            index_url: "https://raw.githubusercontent.com/ayedat/balatro-mod-menu/index/index.json"
                .into(),
            bmi_repo: "skyline69/balatro-mod-index".into(),
            ..Default::default()
        };
        let clean = normalize_and_validate_settings(s).unwrap();
        assert!(clean.game_dir.is_none());
        assert_eq!(clean.mods_dir, Some(PathBuf::from("/tmp/Mods")));

        let bad_url = Settings {
            index_url: "http://insecure.example.com/index.json".into(),
            ..Default::default()
        };
        assert!(normalize_and_validate_settings(bad_url).is_err());

        let bad_repo = Settings {
            bmi_repo: "../../etc/passwd".into(),
            ..Default::default()
        };
        assert!(normalize_and_validate_settings(bad_repo).is_err());

        let old = Settings::default();
        let changed = Settings {
            use_thunderstore: !old.use_thunderstore,
            ..Default::default()
        };
        assert!(index_sources_changed(&old, &changed));
    }

    #[test]
    fn load_index_stale_disk_fallback_populates_memory_state() {
        let state = AppState::new(Settings::default());
        let stale = ModIndex {
            generated_at: 1,
            mods: vec![],
        };
        let got = tauri::async_runtime::block_on(state.load_index_with(
            false,
            || Some(stale.clone()),
            |_| {},
            |_| async { Err(Error::msg("offline")) },
        ))
        .unwrap();
        assert_eq!(got.generated_at, 1);
        assert!(state.cached_index().is_some());
    }

    #[test]
    fn load_index_coalesces_concurrent_fetches_and_respects_settings_change() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let state = Arc::new(AppState::new(Settings::default()));
        let fetches = Arc::new(AtomicUsize::new(0));
        let s1 = state.clone();
        let s2 = state.clone();
        let f1 = fetches.clone();
        let f2 = fetches.clone();

        tauri::async_runtime::block_on(async move {
            let h1 = tauri::async_runtime::spawn(async move {
                s1.load_index_with(
                    false,
                    || None,
                    |_| {},
                    move |_| async move {
                        f1.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(40));
                        Ok(ModIndex {
                            generated_at: now_unix(),
                            mods: vec![],
                        })
                    },
                )
                .await
            });
            let h2 = tauri::async_runtime::spawn(async move {
                std::thread::sleep(std::time::Duration::from_millis(10));
                s2.load_index_with(
                    false,
                    || None,
                    |_| {},
                    move |_| async move {
                        f2.fetch_add(1, Ordering::SeqCst);
                        Ok(ModIndex {
                            generated_at: now_unix(),
                            mods: vec![],
                        })
                    },
                )
                .await
            });
            h1.await.unwrap().unwrap();
            h2.await.unwrap().unwrap();
        });
        assert_eq!(fetches.load(Ordering::SeqCst), 1);

        state.clear_index();
        let saved = Arc::new(AtomicUsize::new(0));
        let saved_c = saved.clone();
        let state_ref = state.clone();
        tauri::async_runtime::block_on(state.load_index_with(
            true,
            || None,
            move |_| {
                saved_c.fetch_add(1, Ordering::SeqCst);
            },
            move |_| async move {
                let mut guard = state_ref
                    .inner
                    .settings
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let mut next = (**guard).clone();
                next.use_thunderstore = false;
                *guard = Arc::new(next);
                Ok(ModIndex {
                    generated_at: now_unix(),
                    mods: vec![],
                })
            },
        ))
        .unwrap();
        assert_eq!(saved.load(Ordering::SeqCst), 0);
        assert!(state.cached_index().is_none());
    }

    #[test]
    fn fs_mutations_are_strictly_serialized() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let state = Arc::new(AppState::new(Settings::default()));
        let active = Arc::new(AtomicUsize::new(0));
        let max_active = Arc::new(AtomicUsize::new(0));

        tauri::async_runtime::block_on(async {
            let mut handles = Vec::new();
            for _ in 0..4 {
                let st = state.clone();
                let act = active.clone();
                let max = max_active.clone();
                handles.push(tauri::async_runtime::spawn(async move {
                    st.run_fs_op(|| async move {
                        let cur = act.fetch_add(1, Ordering::SeqCst) + 1;
                        max.fetch_max(cur, Ordering::SeqCst);
                        std::thread::sleep(std::time::Duration::from_millis(25));
                        act.fetch_sub(1, Ordering::SeqCst);
                        Ok(())
                    })
                    .await
                }));
            }
            for h in handles {
                h.await.unwrap().unwrap();
            }
        });
        assert_eq!(max_active.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn percent_decode_handles_valid_and_malformed_inputs() {
        assert_eq!(
            percent_decode_utf8("https%3A%2F%2Fgithub.com%2Ffoo%2Fbar").unwrap(),
            "https://github.com/foo/bar"
        );
        assert_eq!(percent_decode_utf8("plain+text").unwrap(), "plain+text");
        assert_eq!(
            percent_decode_utf8("mod%20%E6%97%A5%E6%9C%AC%E8%AA%9E").unwrap(),
            "mod 日本語"
        );
        assert!(percent_decode_utf8("abc%").is_err());
        assert!(percent_decode_utf8("abc%2").is_err());
        assert!(percent_decode_utf8("abc%ZZ").is_err());
        assert!(percent_decode_utf8("%FF%FE").is_err());
    }

    #[test]
    fn deep_link_validation_accepts_supported_formats_and_rejects_unsafe_urls() {
        assert!(
            validate_deep_link(
                "balatro-mod-menu://install?url=https%3A%2F%2Fgithub.com%2Ffoo%2Fbar"
            )
            .is_ok()
        );
        assert!(
            validate_deep_link(
                "balatro-mod-menu://install/?url=https%3A%2F%2Fexample.com%2Fmod.zip"
            )
            .is_ok()
        );
        assert!(validate_deep_link("balatro-mod-menu://install/bmi:Steamodded@smods").is_ok());
        assert!(
            validate_deep_link("balatro-mod-menu://link/https%3A%2F%2Fgithub.com%2Ffoo%2Fbar")
                .is_ok()
        );
        assert!(
            validate_deep_link("balatro-mod-menu://link/https://example.com/mod.zip?v=1").is_ok()
        );
        assert!(validate_deep_link("balatro-mod-menu://pack/BMM1-abc123").is_ok());
        assert!(validate_deep_link("BALATRO-MOD-MENU://install/bmi:Foo@Bar").is_ok());
        assert!(validate_deep_link("balatro-mod-menu:///install/bmi:Foo@Bar").is_ok());
        assert!(
            validate_deep_link("balatro-mod-menu://install?utm=1&url=https://github.com/foo/bar")
                .is_ok()
        );
        assert!(validate_deep_link("balatro-mod-menu://install?id=bmi:Steamodded@smods").is_ok());
        assert!(validate_deep_link("balatro-mod-menu://install/?id=bmi%3AFoo%40Bar").is_ok());
        assert!(
            validate_deep_link("balatro-mod-menu://link?url=https%3A%2F%2Fgithub.com%2Ffoo%2Fbar")
                .is_ok()
        );
        assert!(validate_deep_link("balatro-mod-menu://pack?code=BMM1-abc123").is_ok());
        assert!(
            validate_deep_link("balatro-mod-menu://link/https://example.com/mod%2520v1.zip")
                .is_ok()
        );
        assert!(
            validate_deep_link("balatro-mod-menu://link/https://example.com/mod.zip?raw=%FF")
                .is_ok()
        );

        assert!(validate_deep_link("balatro-mod-menu://link?url=javascript:alert(1)").is_err());
        assert!(validate_deep_link("balatro-mod-menu://link?url=http://evil.com/a.zip").is_err());
        assert!(validate_deep_link("balatro-mod-menu://install?id=").is_err());
        assert!(validate_deep_link("balatro-mod-menu://pack?code=").is_err());
        assert!(
            validate_deep_link(
                "balatro-mod-menu://install?id=bmi:A@B&url=https://github.com/foo/bar"
            )
            .is_err()
        );
        assert!(validate_deep_link("balatro-mod-menu://link/http://evil.com/a.zip").is_err());
        assert!(validate_deep_link("https://example.com/mod.zip").is_err());
        assert!(validate_deep_link("javascript:alert(1)").is_err());
        assert!(validate_deep_link("balatro-mod-menu://install?url=javascript:alert(1)").is_err());
        assert!(validate_deep_link("balatro-mod-menu://install?url=file:///etc/passwd").is_err());
        assert!(
            validate_deep_link("balatro-mod-menu://install?url=http://evil.com/mod.zip").is_err()
        );
        assert!(
            validate_deep_link("balatro-mod-menu://install?url=steam://uninstall/2379780").is_err()
        );
        assert!(
            validate_deep_link("balatro-mod-menu://install?url=https://user:pass@evil.com/a.zip")
                .is_err()
        );
        assert!(validate_deep_link("balatro-mod-menu://install?url=").is_err());
        assert!(
            validate_deep_link(
                "balatro-mod-menu://install?url=https://a.com/a.zip&url=https://b.com/b.zip"
            )
            .is_err()
        );
        assert!(validate_deep_link("balatro-mod-menu://link/javascript%3Aalert(1)").is_err());
        assert!(
            validate_deep_link("balatro-mod-menu://link/http%3A%2F%2Fevil.com%2Fa.zip").is_err()
        );
        assert!(validate_deep_link("balatro-mod-menu://install/").is_err());
        assert!(validate_deep_link("balatro-mod-menu://pack/").is_err());
        assert!(validate_deep_link("balatro-mod-menu://unknown/foo").is_err());
        assert!(validate_deep_link("balatro-mod-menu://install/bmi:a\nfoo").is_err());
        assert!(validate_deep_link("balatro-mod-menu://install/bmi%ZZ").is_err());
    }

    #[test]
    fn extract_deep_links_handles_multi_arg_cli_and_filters_invalid() {
        let argv = [
            "balatro-mod-menu.exe",
            "--",
            "balatro-mod-menu://install?url=https%3A%2F%2Fgithub.com%2Ffoo%2Fbar",
            "balatro-mod-menu://install?url=javascript:alert(1)",
            "not-a-link",
            "balatro-mod-menu://pack/BMM1-xyz",
            "balatro-mod-menu://pack/BMM1-xyz",
        ];
        let links = extract_deep_links_from_argv(&argv);
        assert_eq!(
            links,
            vec![
                "balatro-mod-menu://install?url=https%3A%2F%2Fgithub.com%2Ffoo%2Fbar",
                "balatro-mod-menu://pack/BMM1-xyz",
            ]
        );
    }

    #[test]
    fn pending_deep_links_buffers_until_ready_dedups_and_stops_after_drain() {
        let mut q = PendingDeepLinks::default();
        assert!(q.push("balatro-mod-menu://install/bmi:A@B"));
        assert!(!q.push("balatro-mod-menu://install/bmi:A@B"));
        assert!(!q.push("balatro-mod-menu://install?url=javascript:alert(1)"));
        assert!(q.push("balatro-mod-menu://pack/BMM1-abc"));

        let drained = q.drain_and_mark_ready();
        assert_eq!(
            drained,
            vec![
                "balatro-mod-menu://install/bmi:A@B",
                "balatro-mod-menu://pack/BMM1-abc",
            ]
        );
        assert!(q.drain_and_mark_ready().is_empty());
        assert!(!q.push("balatro-mod-menu://install/bmi:C@D"));
        assert!(q.drain_and_mark_ready().is_empty());
    }
}
