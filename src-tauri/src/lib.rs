//! Tauri commands. All the real work lives in `mm-core`; this file just wires it
//! up to the UI and keeps a bit of state (settings, the loaded mod list).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mm_core::config::Settings;
use mm_core::game::{self, GamePaths};
use mm_core::install::{self, InstallReport, InstalledMod, PackReport};
use mm_core::lovely::{self, LovelyStatus};
use mm_core::luatable::Lua;
use mm_core::model::{ModEntry, ModIndex, now_unix};
use mm_core::modpack::{self, Modpack};
use mm_core::saves::{self, Backup, Crash, ModConfig, Profile, Profiles};
use mm_core::{Error, Result, index};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

/// Refetch the mod list after this long.
const INDEX_MAX_AGE_SECS: i64 = 60 * 60;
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

fn is_index_fresh(i: &ModIndex) -> bool {
    now_unix() - i.generated_at < INDEX_MAX_AGE_SECS
}

struct CachedIndex {
    index: Arc<ModIndex>,
    /// O(1) lookup from mod `id` to its position in `index.mods`.
    by_id: HashMap<String, usize>,
}

impl CachedIndex {
    fn new(index: ModIndex) -> Self {
        let by_id = index
            .mods
            .iter()
            .enumerate()
            .map(|(i, m)| (m.id.clone(), i))
            .collect();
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

#[derive(Clone)]
struct AppState {
    inner: Arc<StateInner>,
}

struct StateInner {
    client: reqwest::Client,
    settings: Mutex<Arc<Settings>>,
    /// Incremented whenever `game_dir` or `mods_dir` overrides change so
    /// in-flight path detections don't overwrite newer settings.
    paths_gen: AtomicU64,
    paths_cache: Mutex<Option<CachedPaths>>,
    /// Serializes cold Steam path detection so concurrent callers share one scan.
    paths_detect_lock: Mutex<()>,
    index: Mutex<Option<Arc<CachedIndex>>>,
    /// In-memory cache for remote mod descriptions keyed by `(mod_id, version)`.
    descriptions: Mutex<HashMap<(String, String), String>>,
    /// Cached latest lovely release tag + fetch timestamp.
    lovely_latest: Mutex<Option<(String, Instant)>>,
    /// Timestamp of the most recent backup observed/created in this session,
    /// avoiding directory scans inside the 10-minute auto-backup window.
    last_backup_at: Mutex<Option<i64>>,
}

impl AppState {
    fn new(settings: Settings) -> Self {
        Self {
            inner: Arc::new(StateInner {
                client: mm_core::http_client(),
                settings: Mutex::new(Arc::new(settings)),
                paths_gen: AtomicU64::new(0),
                paths_cache: Mutex::new(None),
                paths_detect_lock: Mutex::new(()),
                index: Mutex::new(None),
                descriptions: Mutex::new(HashMap::new()),
                lovely_latest: Mutex::new(None),
                last_backup_at: Mutex::new(None),
            }),
        }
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
        // Only cache if settings didn't change while we were scanning disk.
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
        let mut guard = self
            .inner
            .last_backup_at
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.is_none_or(|prev| ts > prev) {
            *guard = Some(ts);
        }
    }

    fn has_recent_backup_cached(&self, now: i64) -> bool {
        self.inner
            .last_backup_at
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some_and(|ts| now - ts < AUTO_BACKUP_COOLDOWN_SECS)
    }

    /// Quietly back up saves before something risky, at most every 10 minutes.
    fn auto_backup_in(&self, mods_dir: &Path, label: &str) {
        let now = now_unix();
        if self.has_recent_backup_cached(now) {
            return;
        }
        if let Some(latest) = saves::list_backups().first() {
            self.record_backup_at(latest.created_at);
            if now - latest.created_at < AUTO_BACKUP_COOLDOWN_SECS {
                return;
            }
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

    fn set_index(&self, idx: ModIndex) -> Arc<CachedIndex> {
        let cached = Arc::new(CachedIndex::new(idx));
        *self.inner.index.lock().unwrap_or_else(|e| e.into_inner()) = Some(cached.clone());
        cached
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
        let sources_changed = guard.index_url != settings.index_url
            || guard.bmi_repo != settings.bmi_repo
            || guard.use_thunderstore != settings.use_thunderstore;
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
            *self.inner.index.lock().unwrap_or_else(|e| e.into_inner()) = None;
            self.clear_descriptions();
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
    state.compute_status(paths)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Arc<Settings> {
    state.settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<()> {
    settings.save()?;
    state.apply_saved_settings(settings);
    Ok(())
}

/// The mod list. Uses memory, then the disk cache, then the network.
/// If the network fails we still hand back a stale copy when there is one.
#[tauri::command]
async fn load_index(state: State<'_, AppState>, force: bool) -> Result<Arc<ModIndex>> {
    if !force {
        if let Some(i) = state.cached_index().filter(|i| is_index_fresh(i)) {
            return Ok(i);
        }
        if let Some(i) = index::load_cache().filter(is_index_fresh) {
            return Ok(state.set_index(i).index.clone());
        }
    }
    let settings = state.settings();
    match index::fetch_all(&state.inner.client, &settings).await {
        Ok(i) => {
            if force {
                state.clear_descriptions();
            }
            let _ = index::save_cache(&i);
            Ok(state.set_index(i).index.clone())
        }
        Err(e) => match state
            .cached_index()
            .or_else(|| index::load_cache().map(Arc::new))
        {
            Some(stale) => Ok(stale),
            None => Err(e),
        },
    }
}

#[tauri::command]
async fn get_description(state: State<'_, AppState>, id: String) -> Result<String> {
    let cached = state
        .cached_index_entry()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let m = cached.get(&id).ok_or_else(|| Error::msg("unknown mod"))?;
    if let Some(d) = &m.description {
        return Ok(d.clone());
    }
    let key = (m.id.clone(), m.version.clone());
    if let Some(hit) = state.get_cached_description(&key) {
        return Ok(hit);
    }
    let settings = state.settings();
    let desc = index::fetch_description(&state.inner.client, &settings, m).await?;
    state.put_cached_description(key, desc.clone());
    Ok(desc)
}

#[tauri::command]
fn list_installed(state: State<'_, AppState>) -> Result<Vec<InstalledMod>> {
    match state.paths().mods_dir {
        Some(d) => install::list_installed(&d),
        None => Ok(vec![]),
    }
}

/// Install (or update) a mod plus everything it depends on that isn't there yet.
#[tauri::command]
async fn install_mod(state: State<'_, AppState>, id: String) -> Result<InstallReport> {
    let mods_dir = state.mods_dir()?;
    let cached = state
        .cached_index_entry()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let m = cached
        .get(&id)
        .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
    state.auto_backup_in(&mods_dir, &format!("before installing {}", m.title));
    install::install_with_deps(&state.inner.client, &mods_dir, &cached.index, m).await
}

/// Install from a github repo link or a direct .zip link.
#[tauri::command]
async fn install_from_url(state: State<'_, AppState>, url: String) -> Result<InstallReport> {
    let mods_dir = state.mods_dir()?;
    state.auto_backup_in(&mods_dir, "before installing from a link");
    let idx = state.cached_index().unwrap_or_default();
    let m = install::entry_from_url(&url)?;
    install::install_with_deps(&state.inner.client, &mods_dir, &idx, &m).await
}

#[tauri::command]
fn set_enabled(state: State<'_, AppState>, folder: String, enabled: bool) -> Result<()> {
    install::set_enabled(&state.mods_dir()?, &folder, enabled)
}

#[tauri::command]
fn uninstall(state: State<'_, AppState>, folder: String) -> Result<()> {
    install::uninstall(&state.mods_dir()?, &folder)
}

#[tauri::command]
async fn install_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let paths = state.paths();
    let dir = paths
        .game_dir
        .ok_or_else(|| Error::msg("can't find the game. set its folder in settings."))?;
    lovely::install(&state.inner.client, paths.platform, &dir).await
}

/// Newest lovely version on github (None when offline).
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
fn uninstall_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let paths = state.paths();
    let dir = paths
        .game_dir
        .ok_or_else(|| Error::msg("can't find the game."))?;
    lovely::uninstall(paths.platform, &dir)
}

#[tauri::command]
fn open_mods_folder(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let dir = state.mods_dir()?;
    std::fs::create_dir_all(&dir)?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| Error::msg(e.to_string()))
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<()> {
    if !(url.starts_with("https://") || url.starts_with("steam://")) {
        return Err(Error::msg("refusing to open that link"));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| Error::msg(e.to_string()))
}

/// Start the game through steam. `vanilla` tells lovely to skip all mods for
/// this run without changing anything on disk.
#[tauri::command]
fn launch_game(app: AppHandle, vanilla: Option<bool>) -> Result<()> {
    let url = if vanilla.unwrap_or(false) {
        format!("steam://run/{}//--disable-mods/", game::STEAM_APP_ID)
    } else {
        format!("steam://rungameid/{}", game::STEAM_APP_ID)
    };
    open_url(app, url)
}

// ----- modpacks -----

#[tauri::command]
fn packs_list() -> Vec<Modpack> {
    modpack::list_in(&modpack::packs_dir())
}

#[tauri::command]
fn pack_save(pack: Modpack) -> Result<()> {
    modpack::save_in(&modpack::packs_dir(), &pack).map(|_| ())
}

#[tauri::command]
fn pack_delete(name: String) -> Result<()> {
    modpack::delete_in(&modpack::packs_dir(), &name)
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
    let mods_dir = state.mods_dir()?;
    let idx = state.cached_index().unwrap_or_default();
    if let Ok(b) = saves::backup(
        &mods_dir,
        &format!("before installing modpack {}", pack.name),
    ) {
        state.record_backup_at(b.created_at);
    }
    install::install_pack(&state.inner.client, &mods_dir, &idx, &pack, exclusive).await
}

#[tauri::command]
fn pack_export_file(app: AppHandle, pack: Modpack) -> Result<String> {
    let p = modpack::export_file(&pack)?;
    let _ = app.opener().reveal_item_in_dir(&p);
    Ok(p.to_string_lossy().into_owned())
}

// ----- backups -----

#[tauri::command]
fn backups_list() -> Vec<Backup> {
    saves::list_backups()
}

#[tauri::command]
fn backup_now(state: State<'_, AppState>) -> Result<Backup> {
    let b = saves::backup(&state.mods_dir()?, "made by hand")?;
    state.record_backup_at(b.created_at);
    Ok(b)
}

#[tauri::command]
fn backup_restore(state: State<'_, AppState>, file: String) -> Result<()> {
    saves::restore(&state.mods_dir()?, &file)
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
fn profile_create(state: State<'_, AppState>, name: String) -> Result<Profile> {
    let mods_dir = state.mods_dir()?;
    let p = Profiles::default();
    // stash the one we're leaving first so nothing is lost
    p.save_current(&mods_dir)?;
    p.create(&mods_dir, &name)
}

#[tauri::command]
fn profile_switch(state: State<'_, AppState>, name: String) -> Result<Vec<String>> {
    Profiles::default().switch(&state.mods_dir()?, &name)
}

#[tauri::command]
fn profile_delete(name: String) -> Result<()> {
    Profiles::default().delete(&name)
}

// ----- mod settings + crashes -----

#[tauri::command]
fn mod_config_get(state: State<'_, AppState>, folder: String) -> Result<ModConfig> {
    let mods_dir = state.mods_dir()?;
    let m = install::list_installed(&mods_dir)?
        .into_iter()
        .find(|m| m.folder == folder)
        .ok_or_else(|| Error::msg("that mod isn't installed"))?;
    saves::read_config(&mods_dir, &m)
}

#[tauri::command]
fn mod_config_set(state: State<'_, AppState>, mod_id: String, value: Lua) -> Result<()> {
    saves::write_config(&state.mods_dir()?, &mod_id, &value)
}

#[tauri::command]
fn last_crash(state: State<'_, AppState>) -> Result<Option<Crash>> {
    match state.mods_dir() {
        Ok(d) => saves::last_crash(&d),
        Err(_) => Ok(None),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new(Settings::load());
    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        // a second launch (e.g. from a balatro-mod-menu:// link) focuses this window instead
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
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
        .setup(|_app| {
            // linux and windows dev builds need the link scheme registered at runtime
            #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let _ = _app.deep_link().register_all();
            }
            Ok(())
        })
        .manage(state)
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
