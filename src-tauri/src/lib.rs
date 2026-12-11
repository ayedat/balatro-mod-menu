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

#[derive(Clone)]
struct AppState {
    inner: Arc<StateInner>,
}

struct StateInner {
    client: reqwest::Client,
    settings: Mutex<Arc<Settings>>,
    /// Serializes `save_settings` disk writes + in-memory updates so rapid
    /// concurrent saves (e.g. toggling favorites) never race on disk or order.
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
                settings_save_lock: Mutex::new(()),
                paths_gen: AtomicU64::new(0),
                paths_cache: Mutex::new(None),
                paths_detect_lock: Mutex::new(()),
                index: Mutex::new(None),
                index_disk_lock: Mutex::new(()),
                index_fetch_lock: tauri::async_runtime::Mutex::new(()),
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

    fn is_current_index(&self, arc: &Arc<ModIndex>) -> bool {
        self.cached_index_entry()
            .is_some_and(|c| Arc::ptr_eq(&c.index, arc))
    }

    /// Load the disk-cached mod index into memory if nothing is loaded yet.
    /// Serialized via `index_disk_lock` so startup pre-warm and `load_index`
    /// never read/parse `index.json` twice.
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
        index::load_cache().map(|i| self.set_index(i))
    }

    /// Persist a newly fetched index to disk on the blocking pool so `load_index`
    /// returns to the UI immediately. Skips superseded writes via `Arc::ptr_eq`.
    fn save_index_cache_background(&self, arc: Arc<ModIndex>) {
        let st = self.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let _guard = st
                .inner
                .index_disk_lock
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if st.is_current_index(&arc) {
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
/// If the network fails we still hand back a stale copy when there is one.
#[tauri::command]
async fn load_index(state: State<'_, AppState>, force: bool) -> Result<Arc<ModIndex>> {
    let st = state.inner().clone();
    // Fast path: warm fresh index in memory without touching the async fetch lock.
    if !force
        && let Some(i) = st.cached_index().filter(|i| is_index_fresh(i))
    {
        return Ok(i);
    }

    // Deduplicate concurrent cold/stale/forced fetches.
    let _fetch_guard = st.inner.index_fetch_lock.lock().await;
    if !force {
        if let Some(i) = st.cached_index().filter(|i| is_index_fresh(i)) {
            return Ok(i);
        }
        let st_disk = st.clone();
        if let Some(cached) = run_blocking(move || st_disk.load_disk_cache_blocking()).await?
            && is_index_fresh(&cached.index)
        {
            return Ok(cached.index.clone());
        }
    }

    let settings = st.settings();
    match index::fetch_all(&st.inner.client, &settings).await {
        Ok(i) => {
            if force {
                st.clear_descriptions();
            }
            let cached = st.set_index(i);
            st.save_index_cache_background(cached.index.clone());
            Ok(cached.index.clone())
        }
        Err(e) => {
            if let Some(stale) = st.cached_index() {
                return Ok(stale);
            }
            let st_disk = st.clone();
            match run_blocking(move || st_disk.load_disk_cache_blocking()).await? {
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
    let mod_pos = cached
        .by_id
        .get(&id)
        .copied()
        .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
    let title = cached.index.mods[mod_pos].title.clone();
    let st_bg = st.clone();
    let mods_dir = run_blocking_result(move || {
        let mods_dir = st_bg.mods_dir()?;
        st_bg.auto_backup_in(&mods_dir, &format!("before installing {title}"));
        Ok(mods_dir)
    })
    .await?;
    let m = &cached.index.mods[mod_pos];
    install::install_with_deps(&st.inner.client, &mods_dir, &cached.index, m).await
}

/// Install from a github repo link or a direct .zip link.
#[tauri::command]
async fn install_from_url(state: State<'_, AppState>, url: String) -> Result<InstallReport> {
    let st = state.inner().clone();
    let st_bg = st.clone();
    let (mods_dir, m) = run_blocking_result(move || {
        let mods_dir = st_bg.mods_dir()?;
        let m = install::entry_from_url(&url)?;
        st_bg.auto_backup_in(&mods_dir, "before installing from a link");
        Ok((mods_dir, m))
    })
    .await?;
    let idx = st.cached_index().unwrap_or_default();
    install::install_with_deps(&st.inner.client, &mods_dir, &idx, &m).await
}

#[tauri::command]
async fn set_enabled(state: State<'_, AppState>, folder: String, enabled: bool) -> Result<()> {
    let st = state.inner().clone();
    run_blocking_result(move || install::set_enabled(&st.mods_dir()?, &folder, enabled)).await
}

#[tauri::command]
async fn uninstall(state: State<'_, AppState>, folder: String) -> Result<()> {
    let st = state.inner().clone();
    run_blocking_result(move || install::uninstall(&st.mods_dir()?, &folder)).await
}

#[tauri::command]
async fn install_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let st = state.inner().clone();
    let st_bg = st.clone();
    let (platform, dir) = run_blocking_result(move || {
        let paths = st_bg.paths();
        let dir = paths
            .game_dir
            .ok_or_else(|| Error::msg("can't find the game. set its folder in settings."))?;
        Ok((paths.platform, dir))
    })
    .await?;
    lovely::install(&st.inner.client, platform, &dir).await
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
async fn uninstall_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let paths = st.paths();
        let dir = paths
            .game_dir
            .ok_or_else(|| Error::msg("can't find the game."))?;
        lovely::uninstall(paths.platform, &dir)
    })
    .await
}

#[tauri::command]
async fn open_mods_folder(app: AppHandle, state: State<'_, AppState>) -> Result<()> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let dir = st.mods_dir()?;
        std::fs::create_dir_all(&dir)?;
        app.opener()
            .open_path(dir.to_string_lossy(), None::<&str>)
            .map_err(|e| Error::msg(e.to_string()))
    })
    .await
}

#[tauri::command]
async fn open_url(app: AppHandle, url: String) -> Result<()> {
    if !(url.starts_with("https://") || url.starts_with("steam://")) {
        return Err(Error::msg("refusing to open that link"));
    }
    run_blocking_result(move || {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|e| Error::msg(e.to_string()))
    })
    .await
}

/// Start the game through steam. `vanilla` tells lovely to skip all mods for
/// this run without changing anything on disk.
#[tauri::command]
async fn launch_game(app: AppHandle, vanilla: Option<bool>) -> Result<()> {
    let url = if vanilla.unwrap_or(false) {
        format!("steam://run/{}//--disable-mods/", game::STEAM_APP_ID)
    } else {
        format!("steam://rungameid/{}", game::STEAM_APP_ID)
    };
    open_url(app, url).await
}

// ----- modpacks -----

#[tauri::command]
async fn packs_list() -> Result<Vec<Modpack>> {
    run_blocking(|| modpack::list_in(&modpack::packs_dir())).await
}

#[tauri::command]
async fn pack_save(pack: Modpack) -> Result<()> {
    run_blocking_result(move || modpack::save_in(&modpack::packs_dir(), &pack).map(|_| ())).await
}

#[tauri::command]
async fn pack_delete(name: String) -> Result<()> {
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
    let st = state.inner().clone();
    run_blocking_result(move || {
        let installed = install::list_installed(&st.mods_dir()?)?;
        let (pack, skipped) = modpack::from_installed(&name, &installed, only_enabled);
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
    let st = state.inner().clone();
    let st_bg = st.clone();
    let pack_name = pack.name.clone();
    let mods_dir = run_blocking_result(move || {
        let mods_dir = st_bg.mods_dir()?;
        if let Ok(b) = saves::backup(&mods_dir, &format!("before installing modpack {pack_name}")) {
            st_bg.record_backup_at(b.created_at);
        }
        Ok(mods_dir)
    })
    .await?;
    let idx = st.cached_index().unwrap_or_default();
    install::install_pack(&st.inner.client, &mods_dir, &idx, &pack, exclusive).await
}

#[tauri::command]
async fn pack_export_file(app: AppHandle, pack: Modpack) -> Result<String> {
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
    run_blocking_result(move || {
        let b = saves::backup(&st.mods_dir()?, "made by hand")?;
        st.record_backup_at(b.created_at);
        Ok(b)
    })
    .await
}

#[tauri::command]
async fn backup_restore(state: State<'_, AppState>, file: String) -> Result<()> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        saves::restore(&st.mods_dir()?, &file)?;
        st.record_backup_at(now_unix());
        Ok(())
    })
    .await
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
    let st = state.inner().clone();
    run_blocking_result(move || {
        let mods_dir = st.mods_dir()?;
        let p = Profiles::default();
        // stash the one we're leaving first so nothing is lost
        p.save_current(&mods_dir)?;
        p.create(&mods_dir, &name)
    })
    .await
}

#[tauri::command]
async fn profile_switch(state: State<'_, AppState>, name: String) -> Result<Vec<String>> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let res = Profiles::default().switch(&st.mods_dir()?, &name)?;
        st.record_backup_at(now_unix());
        Ok(res)
    })
    .await
}

#[tauri::command]
async fn profile_delete(name: String) -> Result<()> {
    run_blocking_result(move || Profiles::default().delete(&name)).await
}

// ----- mod settings + crashes -----

#[tauri::command]
async fn mod_config_get(state: State<'_, AppState>, folder: String) -> Result<ModConfig> {
    let st = state.inner().clone();
    run_blocking_result(move || {
        let mods_dir = st.mods_dir()?;
        let m = install::list_installed(&mods_dir)?
            .into_iter()
            .find(|m| m.folder == folder)
            .ok_or_else(|| Error::msg("that mod isn't installed"))?;
        saves::read_config(&mods_dir, &m)
    })
    .await
}

#[tauri::command]
async fn mod_config_set(state: State<'_, AppState>, mod_id: String, value: Lua) -> Result<()> {
    let st = state.inner().clone();
    run_blocking_result(move || saves::write_config(&st.mods_dir()?, &mod_id, &value)).await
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

    // Everything that doesn't need game paths starts immediately in parallel.
    let h_index = {
        let st = st.clone();
        spawn_blocking(move || st.load_disk_cache_blocking())
    };
    let h_profiles = spawn_blocking(read_profiles_info);

    // If startup pre-warming already resolved paths, skip the extra hop so
    // status, installed-mod scanning, and crash lookup all start at t = 0 too.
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
        spawn_blocking(move || {
            mods_dir
                .and_then(|d| saves::last_crash(&d).ok())
                .flatten()
        })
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
        index_fresh: cached.as_ref().is_some_and(|c| is_index_fresh(&c.index)),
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new(Settings::load());
    let prewarm_state = state.clone();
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
        .setup(move |_app| {
            // linux and windows dev builds need the link scheme registered at runtime
            #[cfg(any(target_os = "linux", all(debug_assertions, windows)))]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let _ = _app.deep_link().register_all();
            }
            prewarm_state.prewarm();
            Ok(())
        })
        .manage(state)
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
        // Duplicate ID with different title must preserve first-match semantics.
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

        // Populate all caches.
        let p0 = state.paths();
        assert_eq!(p0.mods_dir.as_deref(), Some(mods_dir.as_path()));
        assert!(state.try_cached_paths().is_some());

        let idx_arc = state.set_index(synthetic_index(10, now_unix())).index.clone();
        let desc_key = ("bmi:Author0@Mod0".to_string(), "1.0.0".to_string());
        state.put_cached_description(desc_key.clone(), "# README".into());

        // Settings Arc is shared without cloning on reads.
        let s1 = state.settings();
        let s2 = state.settings();
        assert!(Arc::ptr_eq(&s1, &s2));

        // Changing favorites / auto_update_mods must NOT invalidate paths, index, or descriptions.
        let mut fav_only = initial.clone();
        fav_only.favorites.push("bmi:Author0@Mod0".into());
        fav_only.auto_update_mods = true;
        state.apply_saved_settings(fav_only.clone());

        assert!(state.try_cached_paths().is_some());
        assert!(state.is_current_index(&idx_arc));
        assert_eq!(state.get_cached_description(&desc_key).as_deref(), Some("# README"));

        // Changing mods_dir invalidates paths_cache only (keeps index + descriptions).
        let mut new_paths = fav_only.clone();
        new_paths.mods_dir = Some(tmp.path().join("OtherMods"));
        state.apply_saved_settings(new_paths.clone());

        assert!(state.try_cached_paths().is_none());
        assert!(state.is_current_index(&idx_arc));
        assert_eq!(state.get_cached_description(&desc_key).as_deref(), Some("# README"));

        // Changing index sources invalidates index + descriptions.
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

        // Remove game executable and verify compute_status catches it.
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

        assert_eq!(state.get_cached_description(&k1).as_deref(), Some("v1 docs"));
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

        // Older timestamps must not overwrite newer ones.
        state.record_backup_at(now - 5000);
        assert!(state.has_recent_backup_cached(now + 10));
    }

    #[test]
    fn is_current_index_detects_superseded_writes() {
        let state = AppState::new(Settings::default());
        let arc_a = state.set_index(synthetic_index(5, now_unix())).index.clone();
        assert!(state.is_current_index(&arc_a));

        let arc_b = state.set_index(synthetic_index(6, now_unix())).index.clone();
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
        let fresh_arc = state.set_index(synthetic_index(25, now_unix())).index.clone();

        let data = tauri::async_runtime::block_on(bootstrap_inner(state.clone())).unwrap();
        assert!(data.status.game_found);
        assert_eq!(data.installed.len(), 2);
        assert!(data.installed.iter().any(|m| m.folder == "ModAlpha" && m.enabled));
        assert!(data.installed.iter().any(|m| m.folder == "ModBeta" && !m.enabled));
        assert!(data.index_fresh);
        assert!(Arc::ptr_eq(data.cached_index.as_ref().unwrap(), &fresh_arc));
        assert!(Arc::ptr_eq(&data.settings, &state.settings()));

        // Verify exact serialized JSON keys expected by frontend BootstrapData contract.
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

        // Stale index must still be returned immediately with index_fresh == false.
        let stale_ts = now_unix() - INDEX_MAX_AGE_SECS - 120;
        let stale_arc = state.set_index(synthetic_index(25, stale_ts)).index.clone();
        let stale_data = tauri::async_runtime::block_on(bootstrap_inner(state)).unwrap();
        assert!(!stale_data.index_fresh);
        assert!(Arc::ptr_eq(stale_data.cached_index.as_ref().unwrap(), &stale_arc));
    }

    #[test]
    fn run_blocking_offloads_work_and_propagates_errors() {
        let ok: usize = tauri::async_runtime::block_on(run_blocking(|| 21 * 2)).unwrap();
        assert_eq!(ok, 42);

        let err: Result<()> = tauri::async_runtime::block_on(run_blocking_result(|| {
            Err(Error::msg("boom"))
        }));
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

        // 1. Repeated game::detect (100 calls) vs AppState::paths() cached
        let state_auto = AppState::new(Settings::default());
        let t0 = Instant::now();
        for _ in 0..100 {
            let _ = std::hint::black_box(game::detect(None, None));
        }
        let detect_before = t0.elapsed();

        let _ = state_auto.paths(); // warm cache once
        let t0 = Instant::now();
        for _ in 0..100 {
            let _ = std::hint::black_box(state_auto.paths());
        }
        let detect_after = t0.elapsed();

        // 2. 10,000 mod lookups in a 1,000-mod index (linear vs O(1) HashMap)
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

        // 3. 10,000 Settings reads with 100 favorites (deep clone vs Arc clone)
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

        // 4. Startup data assembly: sequential 6-call equivalent (3x detect + clone) vs parallel bootstrap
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
        let _ = state.paths(); // pre-warmed during .setup()
        let t0 = Instant::now();
        tauri::async_runtime::block_on(async {
            for _ in 0..20 {
                let d = bootstrap_inner(state.clone()).await.unwrap();
                let _ = std::hint::black_box(d);
            }
        });
        let startup_after = t0.elapsed();

        // 5. Auto-backup recency check (100 calls): disk dir scan vs in-memory timestamp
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

        // 6. Blocking JSON serialize of 1,000-mod index (removed from load_index return path)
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
}
