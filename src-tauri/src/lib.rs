//! Tauri commands. All the real work lives in `mm-core`; this file just wires it
//! up to the UI and keeps a bit of state (settings, the loaded mod list).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mm_core::config::Settings;
use mm_core::game::{self, GamePaths};
use mm_core::install::{self, InstallReport, InstalledMod};
use mm_core::lovely::{self, LovelyStatus};
use mm_core::model::{ModIndex, now_unix};
use mm_core::{Error, Result, index};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

/// Refetch the mod list after this long.
const INDEX_MAX_AGE_SECS: i64 = 60 * 60;

struct AppState {
    client: reqwest::Client,
    settings: Mutex<Settings>,
    index: Mutex<Option<Arc<ModIndex>>>,
}

impl AppState {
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
    fn cached_index(&self) -> Option<Arc<ModIndex>> {
        self.index.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    fn set_index(&self, idx: ModIndex) -> Arc<ModIndex> {
        let idx = Arc::new(idx);
        *self.index.lock().unwrap_or_else(|e| e.into_inner()) = Some(idx.clone());
        idx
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
    settings.save()?;
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings;
    Ok(())
}

/// The mod list. Uses memory, then the disk cache, then the network.
/// If the network fails we still hand back a stale copy when there is one.
#[tauri::command]
async fn load_index(state: State<'_, AppState>, force: bool) -> Result<Arc<ModIndex>> {
    let fresh = |i: &ModIndex| now_unix() - i.generated_at < INDEX_MAX_AGE_SECS;
    if !force {
        if let Some(i) = state.cached_index().filter(|i| fresh(i)) {
            return Ok(i);
        }
        if let Some(i) = index::load_cache().filter(fresh) {
            return Ok(state.set_index(i));
        }
    }
    match index::fetch_all(&state.client, &state.settings()).await {
        Ok(i) => {
            let _ = index::save_cache(&i);
            Ok(state.set_index(i))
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

/// Install (or update) a mod plus everything it depends on that isn't there yet.
#[tauri::command]
async fn install_mod(state: State<'_, AppState>, id: String) -> Result<InstallReport> {
    let mods_dir = state.mods_dir()?;
    let idx = state
        .cached_index()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let m = idx
        .get(&id)
        .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
    install::install_with_deps(&state.client, &mods_dir, &idx, m).await
}

/// Install from a github repo link or a direct .zip link.
#[tauri::command]
async fn install_from_url(state: State<'_, AppState>, url: String) -> Result<InstallReport> {
    let mods_dir = state.mods_dir()?;
    let idx = state.cached_index().unwrap_or_default();
    let m = install::entry_from_url(&url)?;
    install::install_with_deps(&state.client, &mods_dir, &idx, &m).await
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
    lovely::install(&state.client, paths.platform, &dir).await
}

/// Newest lovely version on github (None when offline).
#[tauri::command]
async fn lovely_latest(state: State<'_, AppState>) -> Result<Option<String>> {
    Ok(lovely::latest_version(&state.client).await.ok())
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

#[tauri::command]
fn launch_game(app: AppHandle) -> Result<()> {
    open_url(app, format!("steam://rungameid/{}", game::STEAM_APP_ID))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState {
        client: mm_core::http_client(),
        settings: Mutex::new(Settings::load()),
        index: Mutex::new(None),
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
