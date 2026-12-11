//! Tauri commands. All the real work lives in `mm-core`; this file just wires it
//! up to the UI and keeps a bit of state (settings, the loaded mod list).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use mm_core::bulk::{self, BulkReport, FolderTarget};
use mm_core::changelog::{self, ModChangelog};
use mm_core::config::Settings;
use mm_core::diagnostics::{self, DiagnosticReport};
use mm_core::game::{self, GamePaths};
use mm_core::install::{self, InstallReport, InstalledMod, PackReport};
use mm_core::lovely::{self, LovelyStatus};
use mm_core::luatable::Lua;
use mm_core::model::{ModIndex, now_unix};
use mm_core::modpack::{self, Modpack};
use mm_core::saves::{self, Backup, Crash, ModConfig, Profile, Profiles};
use mm_core::snapshot::{
    self, RestoreOptions, RestoreReport, SnapshotDirs, SnapshotExportResult, SnapshotPreview,
};
use mm_core::{Error, Result, index};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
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
    /// Quietly back up saves before something risky, at most every 10 minutes.
    fn auto_backup(&self, label: &str) {
        let Ok(mods_dir) = self.mods_dir() else {
            return;
        };
        let recent = saves::list_backups()
            .first()
            .is_some_and(|b| now_unix() - b.created_at < 600);
        if !recent {
            let _ = saves::backup(&mods_dir, label);
        }
    }
    fn installed_folder(&self, folder: &str) -> Result<InstalledMod> {
        install::list_installed(&self.mods_dir()?)?
            .into_iter()
            .find(|m| m.folder == folder)
            .ok_or_else(|| Error::msg("that mod isn't installed"))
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
    state.auto_backup(&format!("before installing {}", m.title));
    install::install_with_deps(&state.client, &mods_dir, &idx, m).await
}

/// Install from a github repo link or a direct .zip link.
#[tauri::command]
async fn install_from_url(state: State<'_, AppState>, url: String) -> Result<InstallReport> {
    let mods_dir = state.mods_dir()?;
    state.auto_backup("before installing from a link");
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
fn bulk_set_enabled(
    state: State<'_, AppState>,
    folders: Vec<String>,
    enabled: bool,
) -> Result<BulkReport> {
    Ok(bulk::bulk_set_enabled(&state.mods_dir()?, &folders, enabled))
}

#[tauri::command]
fn bulk_uninstall(state: State<'_, AppState>, folders: Vec<String>) -> Result<BulkReport> {
    Ok(bulk::bulk_uninstall(&state.mods_dir()?, &folders))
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
fn open_folder(app: AppHandle, state: State<'_, AppState>, target: FolderTarget) -> Result<()> {
    let dir = bulk::resolve_folder(&state.paths(), &target)?;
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
fn pack_from_folders(
    state: State<'_, AppState>,
    name: String,
    folders: Vec<String>,
) -> Result<DraftPack> {
    let (pack, skipped) = bulk::pack_from_folders(&state.mods_dir()?, &name, &folders)?;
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
    let _ = saves::backup(
        &mods_dir,
        &format!("before installing modpack {}", pack.name),
    );
    install::install_pack(&state.client, &mods_dir, &idx, &pack, exclusive).await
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
    saves::backup(&state.mods_dir()?, "made by hand")
}

#[tauri::command]
fn backup_restore(state: State<'_, AppState>, file: String) -> Result<()> {
    saves::restore(&state.mods_dir()?, &file)
}

// ----- full setup backups (.bmmbackup) -----

#[tauri::command]
fn setup_backup_export(
    include_saves: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SnapshotExportResult> {
    let mods_dir = state.mods_dir()?;
    let dirs = SnapshotDirs::for_app(mods_dir);
    let settings = state.settings();
    let idx = state.cached_index().unwrap_or_default();
    let dest = snapshot::default_export_dir()?;
    let res = snapshot::export_snapshot_to_file(&dirs, &settings, &idx, include_saves, &dest)?;
    let _ = app.opener().reveal_item_in_dir(std::path::Path::new(&res.path));
    Ok(res)
}

#[tauri::command]
fn setup_backup_inspect(data_b64: String, state: State<'_, AppState>) -> Result<SnapshotPreview> {
    let bytes = snapshot::decode_base64(&data_b64)?;
    let idx = state.cached_index().unwrap_or_default();
    let installed = match state.paths().mods_dir {
        Some(d) => install::list_installed(&d)?,
        None => vec![],
    };
    snapshot::inspect_snapshot(&bytes, &idx, &installed)
}

#[tauri::command]
async fn setup_backup_restore(
    data_b64: String,
    options: RestoreOptions,
    state: State<'_, AppState>,
) -> Result<RestoreReport> {
    let bytes = snapshot::decode_base64(&data_b64)?;
    let dirs = SnapshotDirs::for_app(state.mods_dir()?);
    let idx = state.cached_index().unwrap_or_default();
    let current_settings = state.settings();
    let (report, updated_settings) =
        snapshot::restore_snapshot(&state.client, &bytes, &dirs, &idx, &current_settings, &options)
            .await?;
    if report.settings_restored {
        updated_settings.save()?;
        *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = updated_settings;
    }
    Ok(report)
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
    let m = state.installed_folder(&folder)?;
    saves::read_config(&state.mods_dir()?, &m)
}

#[tauri::command]
fn mod_config_set(state: State<'_, AppState>, mod_id: String, value: Lua) -> Result<()> {
    saves::write_config(&state.mods_dir()?, &mod_id, &value)
}

/// Release notes (or recent commits) between the installed version and what's
/// on GitHub. Talks only to api.github.com.
#[tauri::command]
async fn mod_changelog(state: State<'_, AppState>, id: String) -> Result<ModChangelog> {
    let idx = state
        .cached_index()
        .ok_or_else(|| Error::msg("mod list isn't loaded yet"))?;
    let entry = idx
        .get(&id)
        .ok_or_else(|| Error::msg("unknown mod"))?
        .clone();
    let installed_version = state.paths().mods_dir.and_then(|dir| {
        install::list_installed(&dir).ok().and_then(|mods| {
            mods.into_iter().find_map(|m| {
                let marker = m.marker?;
                (marker.id == id).then_some(marker.version)
            })
        })
    });
    changelog::fetch_changelog(&state.client, &entry, installed_version.as_deref()).await
}

#[tauri::command]
fn last_crash(state: State<'_, AppState>) -> Result<Option<Crash>> {
    match state.mods_dir() {
        Ok(d) => saves::last_crash(&d),
        Err(_) => Ok(None),
    }
}

/// Scan the current setup for missing deps, conflicts, broken folders, and an
/// outdated or duplicate Lovely install. `lovely_latest` is the version the UI
/// already fetched, so this stays offline.
#[tauri::command]
fn run_diagnostics(
    lovely_latest: Option<String>,
    state: State<'_, AppState>,
) -> Result<DiagnosticReport> {
    let paths = state.paths();
    let idx = state
        .cached_index()
        .or_else(|| index::load_cache().map(Arc::new))
        .unwrap_or_default();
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
}

/// Drop the extra Lovely DLL when both `winmm.dll` and `version.dll` are present.
#[tauri::command]
fn clean_duplicate_lovely(state: State<'_, AppState>) -> Result<LovelyStatus> {
    diagnostics::clean_duplicate_lovely(&state.paths())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState {
        client: mm_core::http_client(),
        settings: Mutex::new(Settings::load()),
        index: Mutex::new(None),
    };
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
            last_crash,
            run_diagnostics,
            clean_duplicate_lovely,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
