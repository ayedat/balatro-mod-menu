//! Tauri commands for sharing Create-tab mods (see `mm_core::share`).

use mm_core::creator;
use mm_core::model::{ModEntry, ModIndex};
use mm_core::share::{
    self, DeviceCode, DevicePoll, PublishRequest, PublishResult, ShareState, ShareStatus,
    ThunderstoreAuth, ThunderstoreRequest, ThunderstoreResult,
};
use mm_core::{Error, Result};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use super::{AppState, run_blocking_result};

const GITHUB_WEB: &str = "https://github.com";
const THUNDERSTORE: &str = "https://thunderstore.io";

/// Serializes reads and writes of `sharing.json`.
static STATE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn update_state<T>(f: impl FnOnce(&mut ShareState) -> T) -> Result<T> {
    let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = ShareState::load();
    let out = f(&mut st);
    st.save()?;
    Ok(out)
}

fn read_state() -> ShareState {
    let _g = STATE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ShareState::load()
}

pub(crate) async fn live_creations(client: reqwest::Client) -> Option<Vec<ModEntry>> {
    share::fetch_live_creations(&client, share::GITHUB_API)
        .await
        .ok()
}

pub(crate) fn merge_live(index: &mut ModIndex, live: Option<Vec<ModEntry>>) {
    if let Some(live) = live {
        share::merge_live(index, live);
    }
}

fn progress(app: &AppHandle) -> impl Fn(&str) + Send + Sync + use<> {
    let app = app.clone();
    move |s: &str| {
        let _ = app.emit("share-progress", s.to_string());
    }
}

#[tauri::command]
pub async fn share_status(id: Option<String>) -> Result<ShareStatus> {
    run_blocking_result(move || Ok(share::status(&read_state(), id.as_deref()))).await
}

#[tauri::command]
pub async fn share_github_device_start(state: State<'_, AppState>) -> Result<DeviceCode> {
    let client_id = share::github_client_id().ok_or_else(|| {
        Error::msg("this build can't sign in with a code. paste a token instead.")
    })?;
    share::device_start(&state.inner.client, GITHUB_WEB, client_id).await
}

#[tauri::command]
pub async fn share_github_device_poll(
    state: State<'_, AppState>,
    device_code: String,
) -> Result<DevicePoll> {
    let client_id = share::github_client_id()
        .ok_or_else(|| Error::msg("this build can't sign in with a code"))?;
    let (poll, auth) = share::device_poll(
        &state.inner.client,
        GITHUB_WEB,
        share::GITHUB_API,
        client_id,
        &device_code,
    )
    .await?;
    if let Some(auth) = auth {
        run_blocking_result(move || update_state(|s| s.github = Some(auth))).await?;
    }
    Ok(poll)
}

#[tauri::command]
pub async fn share_github_token(state: State<'_, AppState>, token: String) -> Result<ShareStatus> {
    let auth = share::check_token(&state.inner.client, share::GITHUB_API, &token).await?;
    run_blocking_result(move || {
        update_state(|s| {
            s.github = Some(auth);
            share::status(s, None)
        })
    })
    .await
}

#[tauri::command]
pub async fn share_github_sign_out() -> Result<()> {
    run_blocking_result(|| update_state(|s| s.github = None)).await
}

#[tauri::command]
pub async fn share_publish(
    app: AppHandle,
    state: State<'_, AppState>,
    req: PublishRequest,
) -> Result<PublishResult> {
    let auth = read_state()
        .github
        .ok_or_else(|| Error::msg("sign in to github first"))?;
    let gh = share::GhApi::github(state.inner.client.clone(), auth.token.clone());
    let store = creator::Store::from_config();
    let report = progress(&app);
    let res = share::publish(&gh, &store, &auth.login, &req, &report).await;
    if let Err(Error::Msg(m)) = &res
        && m.contains("sign-in expired")
    {
        let _ = run_blocking_result(|| update_state(|s| s.github = None)).await;
    }
    let res = res?;
    let (id, url, version) = (req.id.clone(), res.repo_url.clone(), res.version.clone());
    run_blocking_result(move || {
        update_state(|s| {
            let e = s.shared.entry(id).or_default();
            e.github_repo = Some(url);
            e.github_version = Some(version);
        })
    })
    .await?;
    Ok(res)
}

#[tauri::command]
pub async fn share_thunderstore_sign_in(team: String, token: String) -> Result<ShareStatus> {
    let (team, token) = (team.trim().to_string(), token.trim().to_string());
    if team.is_empty() || token.is_empty() {
        return Err(Error::msg("fill in the team name and the token"));
    }
    run_blocking_result(move || {
        update_state(|s| {
            s.thunderstore = Some(ThunderstoreAuth { team, token });
            share::status(s, None)
        })
    })
    .await
}

#[tauri::command]
pub async fn share_thunderstore_sign_out() -> Result<()> {
    run_blocking_result(|| update_state(|s| s.thunderstore = None)).await
}

#[tauri::command]
pub async fn share_thunderstore_export(
    app: AppHandle,
    req: ThunderstoreRequest,
) -> Result<creator::ExportResult> {
    run_blocking_result(move || {
        let dir = mm_core::snapshot::default_export_dir()?;
        let path = share::export_thunderstore(&creator::Store::from_config(), &req, &dir)?;
        let _ = app.opener().reveal_item_in_dir(&path);
        Ok(creator::ExportResult {
            path: path.to_string_lossy().into_owned(),
        })
    })
    .await
}

#[tauri::command]
pub async fn share_thunderstore_publish(
    app: AppHandle,
    state: State<'_, AppState>,
    req: ThunderstoreRequest,
) -> Result<ThunderstoreResult> {
    let auth = read_state()
        .thunderstore
        .ok_or_else(|| Error::msg("add your thunderstore team and token first"))?;
    let req_bg = req.clone();
    let zip = run_blocking_result(move || {
        share::thunderstore_zip(&creator::Store::from_config(), &req_bg).map(|(_, z)| z)
    })
    .await?;
    let report = progress(&app);
    let res = share::thunderstore_upload(
        &state.inner.client,
        THUNDERSTORE,
        &auth,
        &req.name,
        &zip,
        &report,
    )
    .await?;
    let (id, pkg, version) = (
        req.id.clone(),
        format!("{}-{}", auth.team, req.name),
        res.version.clone(),
    );
    run_blocking_result(move || {
        update_state(|s| {
            let e = s.shared.entry(id).or_default();
            e.thunderstore_package = Some(pkg);
            e.thunderstore_version = Some(version);
        })
    })
    .await?;
    Ok(res)
}

#[tauri::command]
pub async fn share_remix(state: State<'_, AppState>, repo: String) -> Result<creator::CreatorMod> {
    let store = creator::Store::from_config();
    share::remix(&state.inner.client, &store, &repo).await
}
