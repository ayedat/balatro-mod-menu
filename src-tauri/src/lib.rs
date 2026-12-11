//! Tauri commands. All the real work lives in `mm-core`; this file just wires it
//! up to the UI and keeps a bit of state (settings, the loaded mod list).

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use mm_core::config::Settings;
use mm_core::game::{self, GamePaths};
use mm_core::install::{self, InstallReport, InstalledMod, PackReport};
use mm_core::lovely::{self, LovelyStatus};
use mm_core::luatable::Lua;
use mm_core::model::{ModIndex, now_unix};
use mm_core::modpack::{self, Modpack};
use mm_core::saves::{self, Backup, Crash, ModConfig, Profile, Profiles};
use mm_core::{Error, Result, index};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_opener::OpenerExt;

/// Refetch the mod list after this long.
const INDEX_MAX_AGE_SECS: i64 = 60 * 60;

/// Allow a small amount of clock skew (5 minutes) for cached index timestamps.
const INDEX_MAX_FUTURE_SKEW_SECS: i64 = 300;

fn is_index_fresh(generated_at: i64, now: i64) -> bool {
    let age = now.saturating_sub(generated_at);
    (-INDEX_MAX_FUTURE_SKEW_SECS..INDEX_MAX_AGE_SECS).contains(&age)
}

fn is_backup_recent(created_at: i64, now: i64) -> bool {
    let age = now.saturating_sub(created_at);
    (0..600).contains(&age)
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
        return Err(Error::msg(
            "mod index repo must look like owner/repository",
        ));
    }
    settings.bmi_repo = bmi_repo;
    Ok(settings)
}

fn index_sources_changed(old: &Settings, new: &Settings) -> bool {
    old.index_url != new.index_url
        || old.bmi_repo != new.bmi_repo
        || old.use_thunderstore != new.use_thunderstore
}

const MAX_PENDING_DEEP_LINKS: usize = 32;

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
    s.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://"))
        || s.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://"))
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

struct AppState {
    client: reqwest::Client,
    settings: Mutex<Settings>,
    index: Mutex<Option<Arc<ModIndex>>>,
    index_lock: tauri::async_runtime::Mutex<()>,
    /// Serializes mutations to Mods, saves, backups, profiles, and mod configs.
    fs_lock: tauri::async_runtime::Mutex<()>,
    /// Serializes Lovely install/uninstall mutations in the game directory.
    lovely_lock: tauri::async_runtime::Mutex<()>,
    /// Serializes saved modpack file writes/deletes.
    packs_lock: tauri::async_runtime::Mutex<()>,
    /// Startup / pre-listener deep links buffered until frontend drains them.
    pending_deep_links: Mutex<PendingDeepLinks>,
}

impl AppState {
    fn new(settings: Settings) -> Self {
        Self {
            client: mm_core::http_client(),
            settings: Mutex::new(settings),
            index: Mutex::new(None),
            index_lock: tauri::async_runtime::Mutex::new(()),
            fs_lock: tauri::async_runtime::Mutex::new(()),
            lovely_lock: tauri::async_runtime::Mutex::new(()),
            packs_lock: tauri::async_runtime::Mutex::new(()),
            pending_deep_links: Mutex::new(PendingDeepLinks::default()),
        }
    }
    fn push_pending_deep_link(&self, url: &str) {
        self.pending_deep_links
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(url);
    }
    fn settings(&self) -> Settings {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    fn paths(&self) -> GamePaths {
        let s = self.settings();
        game::detect(s.game_dir.as_deref(), s.mods_dir.as_deref())
    }
    fn mods_dir(&self) -> Result<PathBuf> {
        self.paths()
            .mods_dir
            .ok_or_else(|| Error::msg("can't find your Mods folder. set it in settings."))
    }
    /// Quietly back up saves before something risky, at most every 10 minutes.
    fn auto_backup(mods_dir: &Path, label: &str) {
        let now = now_unix();
        let recent = saves::list_backups()
            .first()
            .is_some_and(|b| is_backup_recent(b.created_at, now));
        if !recent {
            let _ = saves::backup(mods_dir, label);
        }
    }
    fn installed_folder(mods_dir: &Path, folder: &str) -> Result<InstalledMod> {
        validate_mod_folder(mods_dir, folder)?;
        install::list_installed(mods_dir)?
            .into_iter()
            .find(|m| m.folder == folder)
            .ok_or_else(|| Error::msg("that mod isn't installed"))
    }
    fn cached_index(&self) -> Option<Arc<ModIndex>> {
        self.index.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn index_or_disk_cache(&self) -> Arc<ModIndex> {
        if let Some(idx) = self.cached_index() {
            return idx;
        }
        if let Some(disk) = index::load_cache() {
            return self.set_index(disk);
        }
        Arc::new(ModIndex::default())
    }
    fn set_index(&self, idx: ModIndex) -> Arc<ModIndex> {
        let idx = Arc::new(idx);
        *self.index.lock().unwrap_or_else(|e| e.into_inner()) = Some(idx.clone());
        idx
    }
    fn clear_index(&self) {
        *self.index.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    async fn run_fs_op<F, Fut, T>(&self, op: F) -> Result<T>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<T>>,
    {
        let _guard = self.fs_lock.lock().await;
        op().await
    }
    async fn run_fs_blocking<F, T>(&self, op: F) -> Result<T>
    where
        F: FnOnce() -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let _guard = self.fs_lock.lock().await;
        spawn_io(op).await
    }
    async fn run_mods_blocking<F, T>(&self, op: F) -> Result<T>
    where
        F: FnOnce(PathBuf) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let _guard = self.fs_lock.lock().await;
        let mods_dir = self.mods_dir()?;
        spawn_io(move || op(mods_dir)).await
    }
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
        let _guard = self.index_lock.lock().await;
        let fresh = |i: &ModIndex| is_index_fresh(i.generated_at, now_unix());
        if !force {
            if let Some(i) = self.cached_index().filter(|i| fresh(i)) {
                return Ok(i);
            }
            if let Some(i) = load_cache().filter(fresh) {
                return Ok(self.set_index(i));
            }
        }
        let snapshot = self.settings();
        match fetch(snapshot.clone()).await {
            Ok(i) => {
                // Only update cache if index source settings didn't change mid-fetch
                if !index_sources_changed(&snapshot, &self.settings()) {
                    save_cache(&i);
                    Ok(self.set_index(i))
                } else {
                    Ok(Arc::new(i))
                }
            }
            Err(e) => {
                if let Some(stale) = self.cached_index() {
                    Ok(stale)
                } else if let Some(stale) = load_cache() {
                    Ok(self.set_index(stale))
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
fn status(state: State<'_, AppState>) -> Status {
    let paths = state.paths();
    let game_found = paths
        .game_dir
        .as_deref()
        .is_some_and(game::looks_like_game_dir);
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

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<()> {
    let settings = normalize_and_validate_settings(settings)?;
    let clear_index = {
        let mut guard = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        settings.save()?;
        let changed = index_sources_changed(&guard, &settings);
        *guard = settings;
        changed
    };
    if clear_index {
        state.clear_index();
    }
    Ok(())
}

/// The mod list. Uses memory, then the disk cache, then the network.
/// If the network fails we still hand back a stale copy when there is one.
#[tauri::command]
async fn load_index(state: State<'_, AppState>, force: bool) -> Result<Arc<ModIndex>> {
    let client = state.client.clone();
    state
        .load_index_with(
            force,
            index::load_cache,
            |i| {
                let _ = index::save_cache(i);
            },
            |settings| async move { index::fetch_all(&client, &settings).await },
        )
        .await
}

#[tauri::command]
async fn get_description(state: State<'_, AppState>, id: String) -> Result<String> {
    let idx = state
        .cached_index()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let m = idx.get(&id).ok_or_else(|| Error::msg("unknown mod"))?;
    index::fetch_description(&state.client, &state.settings(), m).await
}

#[tauri::command]
fn list_installed(state: State<'_, AppState>) -> Result<Vec<InstalledMod>> {
    match state.paths().mods_dir {
        Some(d) => install::list_installed(&d),
        None => Ok(vec![]),
    }
}

async fn spawn_io<F, T>(op: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(op)
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

/// Install (or update) a mod plus everything it depends on that isn't there yet.
#[tauri::command]
async fn install_mod(state: State<'_, AppState>, id: String) -> Result<InstallReport> {
    state
        .run_fs_op(|| async {
            let mods_dir = state.mods_dir()?;
            let idx = state
                .cached_index()
                .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
            let m = idx
                .get(&id)
                .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
            let backup_dir = mods_dir.clone();
            let backup_label = format!("before installing {}", m.title);
            let _ = tauri::async_runtime::spawn_blocking(move || {
                AppState::auto_backup(&backup_dir, &backup_label);
            })
            .await;
            install::install_with_deps(&state.client, &mods_dir, &idx, m).await
        })
        .await
}

/// Install from a github repo link or a direct .zip link.
#[tauri::command]
async fn install_from_url(state: State<'_, AppState>, url: String) -> Result<InstallReport> {
    let url = validate_external_url(&url)?;
    let m = install::entry_from_url(&url)?;
    state
        .run_fs_op(|| async {
            let mods_dir = state.mods_dir()?;
            let backup_dir = mods_dir.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                AppState::auto_backup(&backup_dir, "before installing from a link");
            })
            .await;
            let idx = state.index_or_disk_cache();
            install::install_with_deps(&state.client, &mods_dir, &idx, &m).await
        })
        .await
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

fn remove_ignore_entry(path: &Path, meta: &std::fs::Metadata) -> std::io::Result<()> {
    if meta.file_type().is_dir() {
        match std::fs::remove_dir_all(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    } else if meta.file_type().is_symlink() {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            #[cfg(windows)]
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                match std::fs::remove_dir(path) {
                    Ok(()) => Ok(()),
                    Err(e2) if e2.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(e2) => Err(e2),
                }
            }
            Err(e) => Err(e),
        }
    } else {
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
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
async fn install_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let _guard = state.lovely_lock.lock().await;
    let paths = state.paths();
    let dir = require_game_dir(&paths)?;
    lovely::install(&state.client, paths.platform, &dir).await
}

/// Newest lovely version on github (None when offline).
#[tauri::command]
async fn lovely_latest(state: State<'_, AppState>) -> Result<Option<String>> {
    Ok(lovely::latest_version(&state.client).await.ok())
}

#[tauri::command]
async fn uninstall_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let _guard = state.lovely_lock.lock().await;
    let paths = state.paths();
    let dir = require_game_dir(&paths)?;
    let platform = paths.platform;
    spawn_io(move || lovely::uninstall(platform, &dir)).await
}

#[tauri::command]
fn open_mods_folder(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let dir = state.mods_dir()?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| Error::msg(e.to_string()))
}

fn validate_external_url(url: &str) -> Result<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_ascii_control()) {
        return Err(Error::msg("refusing to open that link"));
    }
    let parsed = reqwest::Url::parse(trimmed).map_err(|_| Error::msg("refusing to open that link"))?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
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

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<()> {
    let url = validate_external_url(&url)?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| Error::msg(e.to_string()))
}

/// Start the game through steam. `vanilla` tells lovely to skip all mods for
/// this run without changing anything on disk.
#[tauri::command]
fn launch_game(app: AppHandle, vanilla: Option<bool>) -> Result<()> {
    let url = launch_game_url(vanilla.unwrap_or(false));
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| Error::msg(e.to_string()))
}

// ----- modpacks -----

#[tauri::command]
fn packs_list() -> Vec<Modpack> {
    modpack::list_in(&modpack::packs_dir())
}

#[tauri::command]
async fn pack_save(state: State<'_, AppState>, pack: Modpack) -> Result<()> {
    validate_pack_name(&pack.name)?;
    let _guard = state.packs_lock.lock().await;
    spawn_io(move || modpack::save_in(&modpack::packs_dir(), &pack).map(|_| ())).await
}

#[tauri::command]
async fn pack_delete(state: State<'_, AppState>, name: String) -> Result<()> {
    validate_pack_name(&name)?;
    let _guard = state.packs_lock.lock().await;
    spawn_io(move || modpack::delete_in(&modpack::packs_dir(), &name)).await
}

#[derive(Serialize)]
struct DraftPack {
    pack: Modpack,
    /// Hand-installed mods that can't go in a pack.
    skipped: Vec<String>,
}

#[tauri::command]
fn pack_from_installed(
    state: State<'_, AppState>,
    name: String,
    only_enabled: bool,
) -> Result<DraftPack> {
    let installed = install::list_installed(&state.mods_dir()?)?;
    let (pack, skipped) = modpack::from_installed(&name, &installed, only_enabled);
    Ok(DraftPack { pack, skipped })
}

#[tauri::command]
fn pack_code(pack: Modpack) -> Result<String> {
    modpack::to_code(&pack)
}

#[tauri::command]
fn pack_parse(text: String) -> Result<Modpack> {
    modpack::parse(&text)
}

#[tauri::command]
async fn pack_install(
    state: State<'_, AppState>,
    pack: Modpack,
    exclusive: bool,
) -> Result<PackReport> {
    state
        .run_fs_op(|| async {
            let mods_dir = state.mods_dir()?;
            let idx = state.index_or_disk_cache();
            let backup_dir = mods_dir.clone();
            let backup_label = format!("before installing modpack {}", pack.name);
            let _ = tauri::async_runtime::spawn_blocking(move || {
                let _ = saves::backup(&backup_dir, &backup_label);
            })
            .await;
            install::install_pack(&state.client, &mods_dir, &idx, &pack, exclusive).await
        })
        .await
}

#[tauri::command]
async fn pack_export_file(
    app: AppHandle,
    state: State<'_, AppState>,
    pack: Modpack,
) -> Result<String> {
    let _guard = state.packs_lock.lock().await;
    let p = spawn_io(move || modpack::export_file(&pack)).await?;
    let _ = app.opener().reveal_item_in_dir(&p);
    Ok(p.to_string_lossy().into_owned())
}

// ----- backups -----

#[tauri::command]
fn backups_list() -> Vec<Backup> {
    saves::list_backups()
}

#[tauri::command]
async fn backup_now(state: State<'_, AppState>) -> Result<Backup> {
    state
        .run_mods_blocking(|mods_dir| saves::backup(&mods_dir, "made by hand"))
        .await
}

#[tauri::command]
async fn backup_restore(state: State<'_, AppState>, file: String) -> Result<()> {
    validate_backup_file(&file)?;
    state
        .run_mods_blocking(move |mods_dir| saves::restore(&mods_dir, &file))
        .await
}

// ----- profiles -----

#[derive(Serialize)]
struct ProfilesInfo {
    profiles: Vec<Profile>,
    active: Option<String>,
}

#[tauri::command]
fn profiles_list() -> ProfilesInfo {
    let p = Profiles::default();
    ProfilesInfo {
        profiles: p.list(),
        active: p.active(),
    }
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
    state
        .run_mods_blocking(move |mods_dir| Profiles::default().switch(&mods_dir, &name))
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
fn mod_config_get(state: State<'_, AppState>, folder: String) -> Result<ModConfig> {
    let mods_dir = state.mods_dir()?;
    let m = AppState::installed_folder(&mods_dir, &folder)?;
    saves::read_config(&mods_dir, &m)
}

#[tauri::command]
async fn mod_config_set(state: State<'_, AppState>, mod_id: String, value: Lua) -> Result<()> {
    validate_mod_id(&mod_id)?;
    state
        .run_mods_blocking(move |mods_dir| saves::write_config(&mods_dir, &mod_id, &value))
        .await
}

#[tauri::command]
fn last_crash(state: State<'_, AppState>) -> Result<Option<Crash>> {
    match state.mods_dir() {
        Ok(d) => saves::last_crash(&d),
        Err(_) => Ok(None),
    }
}

/// Drain any validated deep links received before the frontend mounted its listener.
#[tauri::command]
fn take_pending_deep_links(state: State<'_, AppState>) -> Vec<String> {
    state
        .pending_deep_links
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain_and_mark_ready()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new(Settings::load());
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
        .setup(|app| {
            // linux and windows dev builds need the link scheme registered at runtime
            #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
            {
                let _ = app.deep_link().register_all();
            }
            // Buffer startup deep links (both plugin-detected and multi-arg CLI) until the
            // frontend registers its listener and drains them via take_pending_deep_links.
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
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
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
            install_lovely,
            lovely_latest,
            uninstall_lovely,
            open_mods_folder,
            open_url,
            launch_game,
            packs_list,
            pack_save,
            pack_delete,
            pack_from_installed,
            pack_code,
            pack_parse,
            pack_install,
            pack_export_file,
            backups_list,
            backup_now,
            backup_restore,
            profiles_list,
            profile_create,
            profile_switch,
            profile_delete,
            mod_config_get,
            mod_config_set,
            last_crash,
            take_pending_deep_links,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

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
        // Untrusted descriptions must not be able to invoke steam:// or other schemes
        assert!(validate_external_url("steam://uninstall/2379780").is_err());
        assert!(validate_external_url("steam://run/2379780//--evil").is_err());
        assert!(validate_external_url("http://example.com/mod.zip").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
        // Malformed / missing host / embedded credentials / control chars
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
            use std::sync::atomic::{AtomicU64, Ordering};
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
        for dir in ["Cryptid", "lovely", "Lovely", ".mm-tmp", ".git", "Space Mod 日本語"] {
            std::fs::create_dir_all(mods.join(dir)).unwrap();
        }
        assert!(validate_mod_folder(mods, "Cryptid").is_ok());
        assert!(validate_mod_folder(mods, "Space Mod 日本語").is_ok());
        // Must reject lovely, hidden dot folders, traversal, drive prefixes, and control chars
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

        // Standard disable -> enable -> idempotent enable
        toggle_lovelyignore(&mod_dir, false).unwrap();
        assert!(mod_dir.join(install::IGNORE).is_file());
        toggle_lovelyignore(&mod_dir, true).unwrap();
        assert!(!mod_dir.join(install::IGNORE).exists());
        toggle_lovelyignore(&mod_dir, true).unwrap();

        // .lovelyignore as a directory: both enable and disable must succeed
        std::fs::create_dir_all(mod_dir.join(install::IGNORE).join("nested")).unwrap();
        toggle_lovelyignore(&mod_dir, true).unwrap();
        assert!(!mod_dir.join(install::IGNORE).exists());

        std::fs::create_dir_all(mod_dir.join(install::IGNORE)).unwrap();
        toggle_lovelyignore(&mod_dir, false).unwrap();
        assert!(mod_dir.join(install::IGNORE).is_file());

        // Symlink edge cases: disabling must NOT follow/truncate symlink target; enabling must remove dangling symlink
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
            assert!(!std::fs::symlink_metadata(&ignore)
                .unwrap()
                .file_type()
                .is_symlink());

            // Dangling symlink must be removed on enable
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
        // Backup filenames
        assert!(validate_backup_file("1700000000_manual.zip").is_ok());
        assert!(validate_backup_file("C:evil.zip").is_err());
        assert!(validate_backup_file("../evil.zip").is_err());
        assert!(validate_backup_file("foo\0.zip").is_err());
        assert!(validate_backup_file("notazip.txt").is_err());

        // Mod IDs for config write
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

        // Modpack names
        assert!(validate_pack_name("Cryptid Run").is_ok());
        assert!(validate_pack_name("").is_err());
        assert!(validate_pack_name("   ").is_err());
        assert!(validate_pack_name("../escape").is_err());
        assert!(validate_pack_name("a/b").is_err());

        // Profile names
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
        // Must reject a folder that doesn't contain Balatro.exe / Balatro.app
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
        // Extreme negative timestamp must not overflow/panic
        assert!(!is_index_fresh(i64::MIN, now));
        // Wildly future corrupt timestamp must not pin stale cache forever
        assert!(!is_index_fresh(now + 10_000, now));

        assert!(is_backup_recent(now - 60, now));
        assert!(!is_backup_recent(now - 600, now));
        assert!(!is_backup_recent(i64::MIN, now));
        // Future backup timestamp must not suppress backups forever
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
            generated_at: 1, // stale (> 1h old)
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
        // Must populate state.index so get_description / install_mod work offline!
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

        // If index source settings change while fetch is in flight, do not poison cache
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
                state_ref
                    .settings
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .use_thunderstore = false;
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
        // Truncated, invalid hex, and invalid UTF-8 sequences must fail cleanly without panicking
        assert!(percent_decode_utf8("abc%").is_err());
        assert!(percent_decode_utf8("abc%2").is_err());
        assert!(percent_decode_utf8("abc%ZZ").is_err());
        assert!(percent_decode_utf8("%FF%FE").is_err());
    }

    #[test]
    fn deep_link_validation_accepts_supported_formats_and_rejects_unsafe_urls() {
        // Supported formats
        assert!(validate_deep_link(
            "balatro-mod-menu://install?url=https%3A%2F%2Fgithub.com%2Ffoo%2Fbar"
        )
        .is_ok());
        assert!(validate_deep_link(
            "balatro-mod-menu://install/?url=https%3A%2F%2Fexample.com%2Fmod.zip"
        )
        .is_ok());
        assert!(validate_deep_link("balatro-mod-menu://install/bmi:Steamodded@smods").is_ok());
        assert!(validate_deep_link(
            "balatro-mod-menu://link/https%3A%2F%2Fgithub.com%2Ffoo%2Fbar"
        )
        .is_ok());
        assert!(
            validate_deep_link("balatro-mod-menu://link/https://example.com/mod.zip?v=1").is_ok()
        );
        assert!(validate_deep_link("balatro-mod-menu://pack/BMM1-abc123").is_ok());
        assert!(validate_deep_link("BALATRO-MOD-MENU://install/bmi:Foo@Bar").is_ok());
        assert!(validate_deep_link("balatro-mod-menu:///install/bmi:Foo@Bar").is_ok());
        assert!(validate_deep_link(
            "balatro-mod-menu://install?utm=1&url=https://github.com/foo/bar"
        )
        .is_ok());
        // Query-param forms matching frontend deeplink.ts
        assert!(validate_deep_link("balatro-mod-menu://install?id=bmi:Steamodded@smods").is_ok());
        assert!(validate_deep_link("balatro-mod-menu://install/?id=bmi%3AFoo%40Bar").is_ok());
        assert!(validate_deep_link(
            "balatro-mod-menu://link?url=https%3A%2F%2Fgithub.com%2Ffoo%2Fbar"
        )
        .is_ok());
        assert!(validate_deep_link("balatro-mod-menu://pack?code=BMM1-abc123").is_ok());
        // Unencoded https:// link path must not double-decode embedded % sequences (e.g. %25, %FF)
        assert!(validate_deep_link(
            "balatro-mod-menu://link/https://example.com/mod%2520v1.zip"
        )
        .is_ok());
        assert!(validate_deep_link(
            "balatro-mod-menu://link/https://example.com/mod.zip?raw=%FF"
        )
        .is_ok());

        // Unsafe / malformed deep links must be rejected
        assert!(validate_deep_link("balatro-mod-menu://link?url=javascript:alert(1)").is_err());
        assert!(validate_deep_link("balatro-mod-menu://link?url=http://evil.com/a.zip").is_err());
        assert!(validate_deep_link("balatro-mod-menu://install?id=").is_err());
        assert!(validate_deep_link("balatro-mod-menu://pack?code=").is_err());
        assert!(validate_deep_link(
            "balatro-mod-menu://install?id=bmi:A@B&url=https://github.com/foo/bar"
        )
        .is_err());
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
        assert!(validate_deep_link("balatro-mod-menu://link/http%3A%2F%2Fevil.com%2Fa.zip").is_err());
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
        // Duplicate startup link is ignored
        assert!(!q.push("balatro-mod-menu://install/bmi:A@B"));
        // Unsafe link is rejected
        assert!(!q.push("balatro-mod-menu://install?url=javascript:alert(1)"));
        // Second distinct link before frontend ready is preserved in FIFO order
        assert!(q.push("balatro-mod-menu://pack/BMM1-abc"));

        let drained = q.drain_and_mark_ready();
        assert_eq!(
            drained,
            vec![
                "balatro-mod-menu://install/bmi:A@B",
                "balatro-mod-menu://pack/BMM1-abc",
            ]
        );
        // Second drain returns empty (reload does not re-trigger)
        assert!(q.drain_and_mark_ready().is_empty());
        // After frontend is ready, live events are not re-queued
        assert!(!q.push("balatro-mod-menu://install/bmi:C@D"));
        assert!(q.drain_and_mark_ready().is_empty());
    }
}
