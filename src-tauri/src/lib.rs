//! Tauri commands. All the real work lives in `mm-core`; this file just wires it
//! up to the UI and keeps a bit of state (settings, the loaded mod list).

use std::path::PathBuf;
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
    let url = validate_external_url(&url)?;
    let m = install::entry_from_url(&url)?;
    let mods_dir = state.mods_dir()?;
    state.auto_backup("before installing from a link");
    let idx = state.cached_index().unwrap_or_default();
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

#[tauri::command]
fn last_crash(state: State<'_, AppState>) -> Result<Option<Crash>> {
    match state.mods_dir() {
        Ok(d) => saves::last_crash(&d),
        Err(_) => Ok(None),
    }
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
}
