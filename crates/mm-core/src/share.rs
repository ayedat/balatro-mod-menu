//! Sharing mods made in the Create tab.
//!
//! - GitHub: sign in with the device flow (or a pasted token), then one click
//!   makes (or updates) a public repo in the usual Steamodded layout, tags it
//!   with [`CREATION_TOPIC`] so our index builder finds it, and cuts a release
//!   with an installable zip. The repo also carries the creator project
//!   ([`PROJECT_FILE`]) so anyone can open it in their own Create tab (remix).
//! - The app shows creations that aren't in the prebuilt index yet with one
//!   github search ([`fetch_live_creations`]).
//! - Thunderstore: build a package zip in Thunderstore's format, and upload it
//!   with a team service-account token (same API calls as thunderstore-cli).

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::creator::{CreatorMod, STEAMODDED_DEPENDENCY, Store};
use crate::model::{ModEntry, Source};
use crate::{Error, Result};

/// GitHub topic every shared creation gets. The index builder searches it.
pub const CREATION_TOPIC: &str = "made-with-balatro-mod-menu";
/// Creator project (the Create tab's `project.json`) in a shared repo.
pub const PROJECT_FILE: &str = "balatro-mod-menu.json";
/// First line of a README we wrote. Without it we leave the README alone.
pub const README_MARK: &str = "<!-- made with balatro mod menu: this file is rewritten on every publish; delete this line to keep your own -->";
const OTHER_TOPICS: &[&str] = &["balatro", "balatro-mod", "steamodded"];
/// Scope for the device flow: make and push to public repos only.
pub const GITHUB_SCOPE: &str = "public_repo";
pub const GITHUB_API: &str = "https://api.github.com";
const API: &str = GITHUB_API;
const UPLOADS: &str = "https://uploads.github.com";
const TIMEOUT: Duration = Duration::from_secs(60);
const APP_URL: &str = "https://github.com/ayedat/balatro-mod-menu";

/// OAuth app id for the device flow, baked in at build time
/// (`BMM_GITHUB_CLIENT_ID`). Without it the app asks for a pasted token.
pub fn github_client_id() -> Option<&'static str> {
    option_env!("BMM_GITHUB_CLIENT_ID").filter(|s| !s.trim().is_empty())
}

// ---------------------------------------------------------------------------
// Saved sign-ins and what was published where
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct GithubAuth {
    pub token: String,
    pub login: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct ThunderstoreAuth {
    /// Team (namespace) the token belongs to.
    pub team: String,
    pub token: String,
}

/// Where a creator project was last shared.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct SharedTo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thunderstore_package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thunderstore_version: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ShareState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github: Option<GithubAuth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thunderstore: Option<ThunderstoreAuth>,
    /// Creator project id -> where it went.
    #[serde(default)]
    pub shared: HashMap<String, SharedTo>,
}

impl ShareState {
    pub fn path_in(dir: &Path) -> PathBuf {
        dir.join("sharing.json")
    }

    pub fn load_from(dir: &Path) -> Self {
        std::fs::read(Self::path_in(dir))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, dir: &Path) -> Result<()> {
        let path = Self::path_in(dir);
        crate::write_atomic(&path, &serde_json::to_vec_pretty(self)?)?;
        // tokens live here: keep it private to this user
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    pub fn load() -> Self {
        Self::load_from(&crate::config::app_config_dir())
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&crate::config::app_config_dir())
    }
}

/// What the UI may see: never the tokens.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ShareStatus {
    pub github_login: Option<String>,
    /// Device flow is built in; otherwise the UI asks for a token.
    pub device_flow: bool,
    pub thunderstore_team: Option<String>,
    pub shared: Option<SharedTo>,
}

pub fn status(state: &ShareState, project_id: Option<&str>) -> ShareStatus {
    ShareStatus {
        github_login: state.github.as_ref().map(|g| g.login.clone()),
        device_flow: github_client_id().is_some(),
        thunderstore_team: state.thunderstore.as_ref().map(|t| t.team.clone()),
        shared: project_id.and_then(|id| state.shared.get(id).cloned()),
    }
}

// ---------------------------------------------------------------------------
// GitHub device flow
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum DevicePoll {
    Pending,
    /// Wait this many seconds between polls from now on.
    SlowDown {
        interval: u64,
    },
    Done {
        login: String,
    },
    Expired,
    Denied,
}

#[derive(Deserialize)]
struct TokenReply {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
    #[serde(default)]
    interval: Option<u64>,
}

pub async fn device_start(
    client: &reqwest::Client,
    base: &str,
    client_id: &str,
) -> Result<DeviceCode> {
    let resp = client
        .post(format!("{base}/login/device/code"))
        .timeout(TIMEOUT)
        .header("Accept", "application/json")
        .json(&json!({ "client_id": client_id, "scope": GITHUB_SCOPE }))
        .send()
        .await?
        .error_for_status()?;
    Ok(resp.json().await?)
}

/// One poll. On success the token is checked and returned with the login.
pub async fn device_poll(
    client: &reqwest::Client,
    base: &str,
    api: &str,
    client_id: &str,
    device_code: &str,
) -> Result<(DevicePoll, Option<GithubAuth>)> {
    let reply: TokenReply = client
        .post(format!("{base}/login/oauth/access_token"))
        .timeout(TIMEOUT)
        .header("Accept", "application/json")
        .json(&json!({
            "client_id": client_id,
            "device_code": device_code,
            "grant_type": "urn:ietf:params:oauth:grant-type:device_code",
        }))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    if let Some(token) = reply.access_token.filter(|t| !t.is_empty()) {
        let login = GhApi::new(client.clone(), token.clone(), api, UPLOADS)
            .login()
            .await?;
        return Ok((
            DevicePoll::Done {
                login: login.clone(),
            },
            Some(GithubAuth { token, login }),
        ));
    }
    let poll = match reply.error.as_deref() {
        Some("authorization_pending") | None => DevicePoll::Pending,
        Some("slow_down") => DevicePoll::SlowDown {
            interval: reply.interval.unwrap_or(10),
        },
        Some("expired_token") => DevicePoll::Expired,
        Some("access_denied") => DevicePoll::Denied,
        Some(other) => {
            return Err(Error::msg(format!(
                "github sign-in failed: {}",
                reply.error_description.as_deref().unwrap_or(other)
            )));
        }
    };
    Ok((poll, None))
}

/// Check a pasted token and find out whose it is.
pub async fn check_token(client: &reqwest::Client, api: &str, token: &str) -> Result<GithubAuth> {
    let token = token.trim().to_string();
    if token.is_empty() {
        return Err(Error::msg("paste a github token first"));
    }
    let login = GhApi::new(client.clone(), token.clone(), api, UPLOADS)
        .login()
        .await?;
    Ok(GithubAuth { token, login })
}

// ---------------------------------------------------------------------------
// GitHub API (writes)
// ---------------------------------------------------------------------------

pub struct GhApi {
    client: reqwest::Client,
    token: String,
    api: String,
    uploads: String,
}

#[derive(Deserialize)]
struct RepoInfo {
    html_url: String,
    default_branch: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
struct Sha {
    sha: String,
}

#[derive(Deserialize)]
struct RefInfo {
    object: Sha,
}

#[derive(Deserialize)]
struct CommitInfo {
    tree: Sha,
}

#[derive(Deserialize)]
struct TreeInfo {
    sha: String,
    #[serde(default)]
    tree: Vec<TreeItem>,
}

#[derive(Deserialize)]
struct TreeItem {
    path: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct ReleaseInfo {
    id: u64,
    html_url: String,
}

#[derive(Deserialize)]
struct UserInfo {
    login: String,
}

enum Body<'a> {
    None,
    Json(serde_json::Value),
    Bytes(&'a [u8], &'a str),
}

impl GhApi {
    pub fn new(client: reqwest::Client, token: String, api: &str, uploads: &str) -> Self {
        Self {
            client,
            token,
            api: api.trim_end_matches('/').to_string(),
            uploads: uploads.trim_end_matches('/').to_string(),
        }
    }

    pub fn github(client: reqwest::Client, token: String) -> Self {
        Self::new(client, token, API, UPLOADS)
    }

    /// Returns `Ok(None)` on 404.
    async fn call(
        &self,
        method: reqwest::Method,
        url: &str,
        body: Body<'_>,
    ) -> Result<Option<reqwest::Response>> {
        let url = if url.starts_with("http") {
            url.to_string()
        } else {
            format!("{}/{}", self.api, url.trim_start_matches('/'))
        };
        let mut req = self
            .client
            .request(method, &url)
            .timeout(TIMEOUT)
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        req = match body {
            Body::None => req,
            Body::Json(v) => req.json(&v),
            Body::Bytes(b, ct) => req.header("Content-Type", ct).body(b.to_vec()),
        };
        let resp = req.send().await?;
        let status = resp.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(Error::msg(github_error(status.as_u16(), &text)));
        }
        Ok(Some(resp))
    }

    async fn get<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<Option<T>> {
        match self.call(reqwest::Method::GET, path, Body::None).await? {
            Some(r) => Ok(Some(r.json().await?)),
            None => Ok(None),
        }
    }

    async fn send<T: for<'de> Deserialize<'de>>(
        &self,
        method: reqwest::Method,
        path: &str,
        body: serde_json::Value,
    ) -> Result<T> {
        let what = format!("{method} {path}");
        match self.call(method, path, Body::Json(body)).await? {
            Some(r) => Ok(r.json().await?),
            None => Err(Error::msg(format!("github says not found ({what})"))),
        }
    }

    pub async fn login(&self) -> Result<String> {
        let u: UserInfo = self
            .get("user")
            .await?
            .ok_or_else(|| Error::msg("github didn't accept that sign-in"))?;
        Ok(u.login)
    }
}

fn github_error(status: u16, body: &str) -> String {
    let msg = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| {
            let base = v.get("message")?.as_str()?.to_string();
            let detail = v
                .get("errors")
                .and_then(|e| e.as_array())
                .and_then(|e| e.first())
                .and_then(|e| e.get("message").and_then(|m| m.as_str()))
                .map(|d| format!(" ({d})"))
                .unwrap_or_default();
            Some(base + &detail)
        })
        .unwrap_or_else(|| body.chars().take(200).collect());
    match status {
        401 => "github sign-in expired. sign in again.".into(),
        403 if msg.to_lowercase().contains("rate limit") => {
            "github rate limit hit. try again in a few minutes.".into()
        }
        403 => format!("github said no: {msg}. the sign-in may be missing repo access."),
        _ => format!("github error {status}: {msg}"),
    }
}

// ---------------------------------------------------------------------------
// Publish to GitHub
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Debug)]
pub struct PublishRequest {
    pub id: String,
    /// Repo name under the signed-in account.
    pub repo: String,
    /// 640x360-ish PNG (base64, optional `data:` prefix) for cards in Browse.
    #[serde(default)]
    pub thumbnail_png: Option<String>,
    /// Release notes for this version.
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct PublishResult {
    pub repo_url: String,
    pub release_url: String,
    pub version: String,
    /// The repo was made by this publish.
    pub created: bool,
    /// Nothing in the files changed since last time.
    pub unchanged: bool,
}

pub fn valid_repo_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name != "."
        && name != ".."
        && !name.to_ascii_lowercase().ends_with(".git")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// `My Cool Jokers!` -> `my-cool-jokers`.
pub fn suggest_repo_name(mod_name: &str) -> String {
    let mut out = String::new();
    for c in mod_name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_matches('-').to_string();
    let mut out: String = out.chars().take(80).collect();
    if out.is_empty() {
        out = "balatro-mod".into();
    }
    out
}

/// Drop Balatro text formatting (`{C:mult}+4{}` -> `+4`).
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '{' => depth += 1,
            '}' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn md_escape(s: &str) -> String {
    s.replace('|', "\\|")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// README for a shared creation: art + text for every item, install steps.
pub fn readme(m: &CreatorMod, owner: &str, repo: &str, has_thumb: bool) -> String {
    let mut s = String::new();
    s.push_str(README_MARK);
    s.push_str("\n\n");
    s.push_str(&format!("# {}\n\n", md_escape(m.name.trim())));
    if has_thumb {
        s.push_str("![](thumbnail.png)\n\n");
    }
    let desc = m.description.trim();
    if !desc.is_empty() {
        s.push_str(&md_escape(desc));
        s.push_str("\n\n");
    }
    if !m.author.trim().is_empty() {
        s.push_str(&format!(
            "By **{}** · version {}\n\n",
            md_escape(m.author.trim()),
            m.version
        ));
    }
    let mut section = |title: &str, rows: Vec<(String, String, String)>| {
        if rows.is_empty() {
            return;
        }
        s.push_str(&format!("## {title}\n\n| | |\n|---|---|\n"));
        for (img, name, text) in rows {
            s.push_str(&format!(
                "| <img src=\"{img}\" width=\"95\" alt=\"{}\"> | **{}**<br>{} |\n",
                md_escape(&name),
                md_escape(&name),
                text
            ));
        }
        s.push('\n');
    };
    let jokers = m
        .jokers
        .iter()
        .map(|j| {
            let text = j
                .description
                .iter()
                .map(|l| md_escape(&plain(l)))
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("<br>");
            (format!("assets/2x/j_{}.png", j.key), j.name.clone(), text)
        })
        .collect();
    section("Jokers", jokers);
    let cards = m
        .consumables
        .iter()
        .map(|c| {
            let text = c
                .description
                .iter()
                .map(|l| md_escape(&plain(l)))
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("<br>");
            (format!("assets/2x/c_{}.png", c.key), c.name.clone(), text)
        })
        .collect();
    section("Cards", cards);
    s.push_str("## Install\n\n");
    s.push_str(&format!(
        "- **With [Balatro Mod Menu]({APP_URL})**: open Browse, pick **Community creations** and install it. \
         It sets up Steamodded for you.\n\
         - **By hand**: install [Steamodded](https://github.com/Steamodded/smods), then download `{repo}.zip` from \
         [Releases](https://github.com/{owner}/{repo}/releases/latest) and unzip it into your `Mods` folder.\n\n"
    ));
    s.push_str(&format!(
        "## Remix it\n\nMade with the Create tab in [Balatro Mod Menu]({APP_URL}). \
         `{PROJECT_FILE}` is the project: open this repo's mod page in the app and press **Remix** to get your own copy to edit.\n"
    ));
    s
}

fn strip_data_url(s: &str) -> &str {
    s.split_once("base64,").map(|(_, b)| b).unwrap_or(s)
}

fn decode_png(label: &str, b64: &str) -> Result<Vec<u8>> {
    let clean: String = strip_data_url(b64)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let bytes = BASE64
        .decode(clean)
        .map_err(|_| Error::msg(format!("{label} isn't valid image data")))?;
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(Error::msg(format!("{label} must be a png")));
    }
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(Error::msg(format!("{label} is too big")));
    }
    Ok(bytes)
}

fn png_size(png: &[u8]) -> Option<(u32, u32)> {
    if png.len() < 24 || &png[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(png[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(png[20..24].try_into().ok()?);
    Some((w, h))
}

/// Zip of the mod in one top folder, the way the installer and Steamodded like.
pub fn mod_zip(folder: &str, files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (rel, bytes) in files {
            z.start_file(format!("{folder}/{rel}"), opts)?;
            z.write_all(bytes)?;
        }
        z.finish()?;
    }
    Ok(buf.into_inner())
}

/// Files by path, relative to the mod folder or repo root.
pub type Files = Vec<(String, Vec<u8>)>;

/// Every file that goes into the repo, by path.
pub fn repo_files(
    store: &Store,
    req: &PublishRequest,
    owner: &str,
    keep_readme: bool,
) -> Result<(CreatorMod, Files, Vec<u8>)> {
    let (m, mut files) = store.shareable_files(&req.id)?;
    let zip = mod_zip(&req.repo, &files)?;
    let project = serde_json::to_vec_pretty(&m)?;
    files.push((PROJECT_FILE.into(), project));
    let thumb = match req
        .thumbnail_png
        .as_deref()
        .filter(|t| !t.trim().is_empty())
    {
        Some(t) => Some(decode_png("thumbnail", t)?),
        None => None,
    };
    let has_thumb = thumb.is_some();
    if let Some(t) = thumb {
        files.push(("thumbnail.png".into(), t));
    }
    if !keep_readme {
        files.push((
            "README.md".into(),
            readme(&m, owner, &req.repo, has_thumb).into_bytes(),
        ));
    }
    Ok((m, files, zip))
}

#[derive(Clone, Copy)]
struct NewRelease<'a> {
    tag: &'a str,
    sha: &'a str,
    name: &'a str,
    body: &'a str,
    asset: &'a str,
    zip: &'a [u8],
}

/// Files a publish owns and may delete when they're no longer generated.
fn managed(path: &str) -> bool {
    path == "main.lua"
        || path == "thumbnail.png"
        || path.starts_with("assets/1x/")
        || path.starts_with("assets/2x/")
}

impl GhApi {
    async fn repo(&self, owner: &str, repo: &str) -> Result<Option<RepoInfo>> {
        self.get(&format!("repos/{owner}/{repo}")).await
    }

    async fn raw_file(&self, owner: &str, repo: &str, path: &str) -> Result<Option<String>> {
        #[derive(Deserialize)]
        struct Content {
            #[serde(default)]
            content: String,
        }
        let Some(c) = self
            .get::<Content>(&format!("repos/{owner}/{repo}/contents/{path}"))
            .await?
        else {
            return Ok(None);
        };
        let clean: String = c.content.chars().filter(|c| !c.is_whitespace()).collect();
        let bytes = BASE64.decode(clean).unwrap_or_default();
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    }

    async fn head(&self, owner: &str, repo: &str, branch: &str) -> Result<Option<String>> {
        Ok(self
            .get::<RefInfo>(&format!("repos/{owner}/{repo}/git/ref/heads/{branch}"))
            .await?
            .map(|r| r.object.sha))
    }

    /// One commit that writes `files` (and drops stale generated files).
    /// Returns the new head, or `None` when nothing changed.
    async fn commit_files(
        &self,
        owner: &str,
        repo: &str,
        branch: &str,
        files: &[(String, Vec<u8>)],
        message: &str,
    ) -> Result<(String, bool)> {
        let mut parent = None;
        for attempt in 0..6 {
            parent = self.head(owner, repo, branch).await?;
            if parent.is_some() {
                break;
            }
            // a repo made a moment ago can take a beat to get its first commit
            tokio::time::sleep(Duration::from_millis(700 * (attempt + 1))).await;
        }
        let parent = parent.ok_or_else(|| {
            Error::msg("the new repo has no first commit yet. try again in a minute.")
        })?;
        let base: CommitInfo = self
            .get(&format!("repos/{owner}/{repo}/git/commits/{parent}"))
            .await?
            .ok_or_else(|| Error::msg("couldn't read the repo's last commit"))?;
        let old_tree: TreeInfo = self
            .get(&format!(
                "repos/{owner}/{repo}/git/trees/{}?recursive=1",
                base.tree.sha
            ))
            .await?
            .ok_or_else(|| Error::msg("couldn't read the repo's files"))?;
        let new_paths: HashSet<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        let mut entries = Vec::new();
        for (path, bytes) in files {
            let blob: Sha = self
                .send(
                    reqwest::Method::POST,
                    &format!("repos/{owner}/{repo}/git/blobs"),
                    json!({ "content": BASE64.encode(bytes), "encoding": "base64" }),
                )
                .await?;
            entries
                .push(json!({ "path": path, "mode": "100644", "type": "blob", "sha": blob.sha }));
        }
        for item in &old_tree.tree {
            if item.kind == "blob" && managed(&item.path) && !new_paths.contains(item.path.as_str())
            {
                entries.push(
                    json!({ "path": item.path, "mode": "100644", "type": "blob", "sha": null }),
                );
            }
        }
        let tree: Sha = self
            .send(
                reqwest::Method::POST,
                &format!("repos/{owner}/{repo}/git/trees"),
                json!({ "base_tree": base.tree.sha, "tree": entries }),
            )
            .await?;
        if tree.sha == old_tree.sha {
            return Ok((parent, false));
        }
        let commit: Sha = self
            .send(
                reqwest::Method::POST,
                &format!("repos/{owner}/{repo}/git/commits"),
                json!({ "message": message, "tree": tree.sha, "parents": [parent] }),
            )
            .await?;
        let _: serde_json::Value = self
            .send(
                reqwest::Method::PATCH,
                &format!("repos/{owner}/{repo}/git/refs/heads/{branch}"),
                json!({ "sha": commit.sha }),
            )
            .await?;
        Ok((commit.sha, true))
    }

    /// Make (or remake) the release for `r.tag` at `r.sha` with the zip attached.
    async fn release(&self, owner: &str, repo: &str, r: &NewRelease<'_>) -> Result<String> {
        let NewRelease {
            tag,
            sha,
            name,
            body,
            asset,
            zip,
        } = *r;
        if let Some(old) = self
            .get::<ReleaseInfo>(&format!("repos/{owner}/{repo}/releases/tags/{tag}"))
            .await?
        {
            self.call(
                reqwest::Method::DELETE,
                &format!("repos/{owner}/{repo}/releases/{}", old.id),
                Body::None,
            )
            .await?;
        }
        // the tag may outlive its release; point it at the new commit
        self.call(
            reqwest::Method::DELETE,
            &format!("repos/{owner}/{repo}/git/refs/tags/{tag}"),
            Body::None,
        )
        .await?;
        let rel: ReleaseInfo = self
            .send(
                reqwest::Method::POST,
                &format!("repos/{owner}/{repo}/releases"),
                json!({
                    "tag_name": tag,
                    "target_commitish": sha,
                    "name": name,
                    "body": body,
                    "make_latest": "true",
                }),
            )
            .await?;
        let url = format!(
            "{}/repos/{owner}/{repo}/releases/{}/assets?name={asset}",
            self.uploads, rel.id
        );
        self.call(
            reqwest::Method::POST,
            &url,
            Body::Bytes(zip, "application/zip"),
        )
        .await?
        .ok_or_else(|| Error::msg("couldn't attach the zip to the release"))?;
        Ok(rel.html_url)
    }
}

/// Publish (or update) a creator project as a public github repo.
/// `progress` gets short lines for the UI.
pub async fn publish(
    gh: &GhApi,
    store: &Store,
    login: &str,
    req: &PublishRequest,
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<PublishResult> {
    if !valid_repo_name(&req.repo) {
        return Err(Error::msg(
            "repo names can use letters, numbers, - _ and . (up to 100)",
        ));
    }
    let owner = login;
    let repo = req.repo.as_str();
    let (m, _) = store.shareable_files(&req.id)?;

    progress("Checking github");
    let mut created = false;
    let info = match gh.repo(owner, repo).await? {
        Some(info) => {
            // only update repos this app made for this project
            let project = gh.raw_file(owner, repo, PROJECT_FILE).await?;
            let ours = project
                .as_deref()
                .and_then(|p| serde_json::from_str::<serde_json::Value>(p).ok())
                .and_then(|v| v.get("id").and_then(|i| i.as_str()).map(String::from))
                .is_some_and(|id| id == m.id);
            if !ours && info.size > 0 {
                return Err(Error::msg(format!(
                    "you already have a repo called {repo} that isn't this mod. pick another name."
                )));
            }
            info
        }
        None => {
            progress("Making the repo");
            created = true;
            let desc: String = m.description.trim().chars().take(300).collect();
            gh.send::<RepoInfo>(
                reqwest::Method::POST,
                "user/repos",
                json!({
                    "name": repo,
                    "description": if desc.is_empty() { format!("{} (a Balatro mod)", m.name) } else { desc },
                    "private": false,
                    "auto_init": true,
                    "has_wiki": false,
                    "has_projects": false,
                }),
            )
            .await?
        }
    };
    let _: serde_json::Value = gh
        .send(
            reqwest::Method::PUT,
            &format!("repos/{owner}/{repo}/topics"),
            json!({ "names": topics() }),
        )
        .await?;

    let keep_readme = if created {
        false
    } else {
        gh.raw_file(owner, repo, "README.md")
            .await?
            .is_some_and(|r| !r.starts_with(README_MARK))
    };
    let (m, files, zip) = repo_files(store, req, owner, keep_readme)?;

    progress("Uploading files");
    let (sha, changed) = gh
        .commit_files(
            owner,
            repo,
            &info.default_branch,
            &files,
            &format!("{} {}", m.name, m.version),
        )
        .await?;

    progress("Making the release");
    let tag = format!("v{}", m.version);
    let notes = req
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(String::from)
        .unwrap_or_else(|| format!("{} {}", m.name, m.version));
    let body = format!(
        "{notes}\n\nInstall: download `{repo}.zip` below and unzip it into your Mods folder (needs Steamodded), \
         or get it from Browse > Community creations in [Balatro Mod Menu]({APP_URL})."
    );
    let release_url = gh
        .release(
            owner,
            repo,
            &NewRelease {
                tag: &tag,
                sha: &sha,
                name: &format!("{} {}", m.name, m.version),
                body: &body,
                asset: &format!("{repo}.zip"),
                zip: &zip,
            },
        )
        .await?;
    Ok(PublishResult {
        repo_url: info.html_url,
        release_url,
        version: m.version,
        created,
        unchanged: !changed,
    })
}

fn topics() -> Vec<&'static str> {
    let mut t = vec![CREATION_TOPIC];
    t.extend_from_slice(OTHER_TOPICS);
    t
}

// ---------------------------------------------------------------------------
// Community creations not in the prebuilt index yet
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct SearchRepos {
    items: Vec<SearchRepo>,
}

#[derive(Deserialize)]
struct SearchRepo {
    full_name: String,
    name: String,
    html_url: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    pushed_at: Option<String>,
    #[serde(default)]
    archived: bool,
    #[serde(default)]
    fork: bool,
    owner: SearchOwner,
}

#[derive(Deserialize)]
struct SearchOwner {
    login: String,
}

fn title_case(repo: &str) -> String {
    repo.split(['-', '_', '.'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn live_entry(r: SearchRepo) -> ModEntry {
    let (owner, name) = (r.owner.login, r.name);
    ModEntry {
        id: format!("gh:{}", r.full_name),
        source: Source::Github,
        title: title_case(&name),
        author: owner.clone(),
        summary: r.description.unwrap_or_default(),
        categories: vec!["Joker".into()],
        // the installer records this; the index builder swaps in the tag later
        version: "latest".into(),
        download_url: format!(
            "https://github.com/{owner}/{name}/releases/latest/download/{name}.zip"
        ),
        repo: Some(r.html_url),
        thumbnail_url: Some(format!(
            "https://raw.githubusercontent.com/{owner}/{name}/HEAD/thumbnail.png"
        )),
        folder_name: Some(name),
        updated_at: r.pushed_at.as_deref().and_then(crate::index::parse_date),
        deps: vec![STEAMODDED_DEPENDENCY.into()],
        made_with_app: true,
        ..Default::default()
    }
}

/// Shared creations straight from github search (newest first). One call,
/// no token needed. Used to show creations before the index builder runs.
pub async fn fetch_live_creations(client: &reqwest::Client, api: &str) -> Result<Vec<ModEntry>> {
    let url = format!(
        "{}/search/repositories?q=topic:{CREATION_TOPIC}+fork:false+archived:false&sort=updated&order=desc&per_page=60",
        api.trim_end_matches('/')
    );
    let s: SearchRepos = client
        .get(url)
        .timeout(Duration::from_secs(8))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    Ok(s.items
        .into_iter()
        .filter(|r| !r.archived && !r.fork)
        .map(live_entry)
        .collect())
}

/// Add live creations the index doesn't know yet (matched by repo).
pub fn merge_live(index: &mut crate::model::ModIndex, live: Vec<ModEntry>) -> usize {
    let known: HashSet<String> = index
        .mods
        .iter()
        .filter_map(|m| m.repo.as_deref().and_then(crate::github::repo_key))
        .chain(index.mods.iter().map(|m| m.id.to_lowercase()))
        .collect();
    let mut added = 0;
    for e in live {
        let key = e.repo.as_deref().and_then(crate::github::repo_key);
        if known.contains(&e.id.to_lowercase()) || key.is_some_and(|k| known.contains(&k)) {
            continue;
        }
        index.mods.push(e);
        added += 1;
    }
    added
}

// ---------------------------------------------------------------------------
// Remix: copy a shared creation into this user's Create tab
// ---------------------------------------------------------------------------

/// Download a shared creation's project and art into a new local project.
pub async fn remix(client: &reqwest::Client, store: &Store, repo_url: &str) -> Result<CreatorMod> {
    remix_from(client, store, "https://raw.githubusercontent.com", repo_url).await
}

async fn remix_from(
    client: &reqwest::Client,
    store: &Store,
    raw_base: &str,
    repo_url: &str,
) -> Result<CreatorMod> {
    let (owner, repo) = crate::github::parse_repo(repo_url)
        .ok_or_else(|| Error::msg("that isn't a github repo link"))?;
    let raw = |path: &str| format!("{raw_base}/{owner}/{repo}/HEAD/{path}");
    let get = |url: String| async move {
        let r = client.get(url).timeout(TIMEOUT).send().await?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok::<_, Error>(None);
        }
        Ok(Some(r.error_for_status()?.bytes().await?.to_vec()))
    };
    let project = get(raw(PROJECT_FILE)).await?.ok_or_else(|| {
        Error::msg("this mod wasn't made in the Create tab, so there's nothing to remix")
    })?;
    let mut m: CreatorMod = serde_json::from_slice(&project).map_err(|e| {
        Error::msg(format!(
            "couldn't read that project (made with a newer app?): {e}"
        ))
    })?;
    let taken: HashSet<String> = store.list()?.into_iter().map(|p| p.id).collect();
    let base: String = format!("{}_remix", m.id).chars().take(26).collect();
    let mut id = base.clone();
    let mut n = 2;
    while taken.contains(&id) {
        id = format!("{base}{n}");
        n += 1;
    }
    m.id = id;
    m.name = format!("{} (remix)", m.name.trim());
    // its own Steamodded prefix, so it can sit next to the original
    let old_prefix = m.prefix.clone();
    let new_prefix = m.prefix.chars().take(8).collect::<String>() + "rx";
    // hand-written code that names the old prefix follows it
    crate::creator::rename_prefix(&mut m, &old_prefix, &new_prefix);
    m.prefix = new_prefix;
    m.created_at = 0;
    // art comes back below; save() would otherwise look for it locally
    let arts: Vec<(String, String)> = m
        .jokers
        .iter()
        .filter(|j| j.has_art)
        .map(|j| (j.key.clone(), format!("j_{}", j.key)))
        .chain(
            m.consumables
                .iter()
                .filter(|c| c.has_art)
                .map(|c| (c.key.clone(), format!("c_{}", c.key))),
        )
        .collect();
    let saved = store.save(m)?;
    for (key, file) in arts {
        let one = get(raw(&format!("assets/1x/{file}.png"))).await?;
        let two = get(raw(&format!("assets/2x/{file}.png"))).await?;
        if let (Some(a), Some(b)) = (one, two) {
            // art that doesn't fit falls back to the placeholder
            let _ = store.set_art(&saved.id, &key, &BASE64.encode(a), &BASE64.encode(b));
        }
    }
    store.load(&saved.id)
}

// ---------------------------------------------------------------------------
// Thunderstore
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Debug)]
pub struct ThunderstoreRequest {
    pub id: String,
    /// Package name: letters, numbers and `_`.
    pub name: String,
    /// 256x256 PNG, base64.
    pub icon_png: String,
    #[serde(default)]
    pub website_url: String,
    /// `Owner-Name-1.2.3` strings. Steamodded goes here.
    #[serde(default)]
    pub dependencies: Vec<String>,
}

pub fn valid_ts_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn ts_version(v: &str) -> Option<String> {
    let core = v.split(['-', '+', '~']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    (parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
    .then(|| parts.join("."))
}

/// `My Jokers!` -> `My_Jokers`.
pub fn suggest_ts_name(mod_name: &str) -> String {
    let mut out = String::new();
    for c in mod_name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_matches('_').to_string();
    if out.is_empty() {
        "Balatro_Mod".into()
    } else {
        out.chars().take(128).collect()
    }
}

/// Package zip in Thunderstore's layout: manifest.json, icon.png and
/// README.md at the top, the mod's own files beside them.
pub fn thunderstore_zip(store: &Store, req: &ThunderstoreRequest) -> Result<(CreatorMod, Vec<u8>)> {
    if !valid_ts_name(&req.name) {
        return Err(Error::msg(
            "thunderstore names can only use letters, numbers and _",
        ));
    }
    let (m, files) = store.shareable_files(&req.id)?;
    let version = ts_version(&m.version)
        .ok_or_else(|| Error::msg("thunderstore needs a plain version like 1.0.0"))?;
    let icon = decode_png("icon", &req.icon_png)?;
    if png_size(&icon) != Some((256, 256)) {
        return Err(Error::msg("the thunderstore icon must be 256x256"));
    }
    for d in &req.dependencies {
        if d.split('-').count() < 3 {
            return Err(Error::msg(format!(
                "{d} isn't a thunderstore dependency (Owner-Name-1.0.0)"
            )));
        }
    }
    let website = req.website_url.trim();
    if !website.is_empty() && !website.starts_with("https://") {
        return Err(Error::msg("the website link must start with https://"));
    }
    let mut desc: String = m.description.trim().chars().take(250).collect();
    if desc.is_empty() {
        desc = format!("{} for Balatro", m.name.trim());
    }
    let manifest = json!({
        "name": req.name,
        "version_number": version,
        "website_url": website,
        "description": desc,
        "dependencies": req.dependencies,
    });
    let owner_repo = website
        .strip_prefix("https://github.com/")
        .and_then(|r| r.split_once('/'))
        .map(|(o, r)| (o.to_string(), r.trim_end_matches('/').to_string()));
    let readme_text = match &owner_repo {
        Some((o, r)) => readme(&m, o, r, false),
        None => readme(&m, "", &req.name, false),
    };
    // thunderstore shows the README on its own page: drop the github-only mark
    // and use absolute art links when we know the repo
    let mut readme_text = readme_text.replacen(&format!("{README_MARK}\n\n"), "", 1);
    if let Some((o, r)) = &owner_repo {
        readme_text = readme_text.replace(
            "src=\"assets/",
            &format!("src=\"https://raw.githubusercontent.com/{o}/{r}/HEAD/assets/"),
        );
    } else {
        readme_text = readme_text
            .lines()
            .map(drop_local_img)
            .collect::<Vec<_>>()
            .join("\n");
    }
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        z.start_file("manifest.json", opts)?;
        z.write_all(&serde_json::to_vec_pretty(&manifest)?)?;
        z.start_file("icon.png", opts)?;
        z.write_all(&icon)?;
        z.start_file("README.md", opts)?;
        z.write_all(readme_text.as_bytes())?;
        for (rel, bytes) in &files {
            z.start_file(rel.as_str(), opts)?;
            z.write_all(bytes)?;
        }
        z.finish()?;
    }
    Ok((m, buf.into_inner()))
}

/// `| <img src="assets/..."> | text |` -> `| | text |`.
fn drop_local_img(line: &str) -> String {
    if let Some(start) = line.find("<img src=\"assets/")
        && let Some(len) = line[start..].find('>')
    {
        return format!("{}{}", &line[..start], &line[start + len + 1..]);
    }
    line.to_string()
}

/// Write the Thunderstore zip next to the other exports.
pub fn export_thunderstore(
    store: &Store,
    req: &ThunderstoreRequest,
    dest_dir: &Path,
) -> Result<PathBuf> {
    let (m, zip) = thunderstore_zip(store, req)?;
    std::fs::create_dir_all(dest_dir)?;
    let version = ts_version(&m.version).unwrap_or_default();
    let mut path = dest_dir.join(format!("{}-{version}-thunderstore.zip", req.name));
    let mut n = 2;
    while path.exists() {
        path = dest_dir.join(format!("{}-{version}-thunderstore ({n}).zip", req.name));
        n += 1;
    }
    std::fs::write(&path, zip)?;
    Ok(path)
}

#[derive(Deserialize)]
struct TsInitiate {
    user_media: TsMedia,
    upload_urls: Vec<TsPart>,
}

#[derive(Deserialize)]
struct TsMedia {
    uuid: String,
}

#[derive(Deserialize)]
struct TsPart {
    part_number: u32,
    url: String,
    offset: u64,
    length: u64,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct ThunderstoreResult {
    pub package_url: String,
    pub version: String,
}

fn ts_error(step: &str, status: u16, body: &str) -> Error {
    let detail: String = body.chars().take(300).collect();
    match status {
        401 | 403 => Error::msg(format!(
            "thunderstore didn't accept the token while {step}. make a new service account token for your team."
        )),
        _ => Error::msg(format!(
            "thunderstore error while {step} ({status}): {detail}"
        )),
    }
}

/// Upload a package zip and submit it to the Balatro community.
/// Same calls as thunderstore-cli's `publish`.
pub async fn thunderstore_upload(
    client: &reqwest::Client,
    base: &str,
    auth: &ThunderstoreAuth,
    package_name: &str,
    zip: &[u8],
    progress: &(dyn Fn(&str) + Send + Sync),
) -> Result<ThunderstoreResult> {
    use md5::{Digest, Md5};
    let base = base.trim_end_matches('/');
    let bearer = format!("Bearer {}", auth.token.trim());
    progress("Starting the upload");
    let resp = client
        .post(format!(
            "{base}/api/experimental/usermedia/initiate-upload/"
        ))
        .timeout(TIMEOUT)
        .header("Authorization", &bearer)
        .json(&json!({ "filename": format!("{package_name}.zip"), "file_size_bytes": zip.len() }))
        .send()
        .await?;
    let status = resp.status().as_u16();
    if status != 201 && status != 200 {
        return Err(ts_error(
            "starting the upload",
            status,
            &resp.text().await.unwrap_or_default(),
        ));
    }
    let init: TsInitiate = resp.json().await?;
    let uuid = init.user_media.uuid.clone();
    progress("Uploading");
    let mut parts = Vec::new();
    for p in &init.upload_urls {
        let start = p.offset as usize;
        let end = (p.offset + p.length) as usize;
        let chunk = zip.get(start..end).ok_or_else(|| {
            Error::msg("thunderstore asked for a part of the file that doesn't exist")
        })?;
        let md5 = BASE64.encode(Md5::digest(chunk));
        let r = client
            .put(&p.url)
            .timeout(Duration::from_secs(300))
            .header("Content-MD5", md5)
            .header("Content-Length", chunk.len())
            .body(chunk.to_vec())
            .send()
            .await?;
        if !r.status().is_success() {
            let s = r.status().as_u16();
            let _ = client
                .post(format!(
                    "{base}/api/experimental/usermedia/{uuid}/abort-upload/"
                ))
                .header("Authorization", &bearer)
                .send()
                .await;
            return Err(ts_error(
                "uploading",
                s,
                &r.text().await.unwrap_or_default(),
            ));
        }
        let etag = r
            .headers()
            .get("etag")
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| Error::msg("thunderstore's upload didn't answer with an ETag"))?
            .to_string();
        parts.push(json!({ "ETag": etag, "PartNumber": p.part_number }));
    }
    let r = client
        .post(format!(
            "{base}/api/experimental/usermedia/{uuid}/finish-upload/"
        ))
        .timeout(TIMEOUT)
        .header("Authorization", &bearer)
        .json(&json!({ "parts": parts }))
        .send()
        .await?;
    if !r.status().is_success() {
        let s = r.status().as_u16();
        return Err(ts_error(
            "finishing the upload",
            s,
            &r.text().await.unwrap_or_default(),
        ));
    }
    progress("Submitting to the Balatro community");
    let r = client
        .post(format!("{base}/api/experimental/submission/submit/"))
        .timeout(TIMEOUT)
        .header("Authorization", &bearer)
        .json(&json!({
            "author_name": auth.team.trim(),
            "communities": ["balatro"],
            "community_categories": {},
            "categories": [],
            "has_nsfw_content": false,
            "upload_uuid": uuid,
        }))
        .send()
        .await?;
    let s = r.status().as_u16();
    let text = r.text().await.unwrap_or_default();
    if !(200..300).contains(&s) {
        return Err(ts_error("submitting", s, &text));
    }
    let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
    let version = v
        .pointer("/package_version/version_number")
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string();
    let package_url = v
        .pointer("/available_communities/0/url")
        .and_then(|x| x.as_str())
        .map(String::from)
        .unwrap_or_else(|| {
            format!(
                "https://thunderstore.io/c/balatro/p/{}/{package_name}/",
                auth.team.trim()
            )
        });
    Ok(ThunderstoreResult {
        package_url,
        version,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    fn sample(id: &str) -> CreatorMod {
        serde_json::from_value(json!({
            "id": id,
            "name": "My Jokers",
            "author": "alice",
            "description": "Two jokers | one idea",
            "version": "1.0.0",
            "prefix": "myjokers",
            "badge_colour": "e5484d",
            "jokers": [{
                "key": "lucky_fan",
                "name": "Lucky Fan",
                "rarity": 1,
                "cost": 5,
                "blueprint_compat": true,
                "eternal_compat": true,
                "perishable_compat": true,
                "description": ["{C:mult}+4{} Mult", "when {C:attention}lucky{}"],
                "description_auto": false,
                "placeholder": { "bg": "1A1A1A", "fg": "E5484D", "glyph": "*" },
                "has_art": false,
                "stored": {},
                "rules": []
            }],
            "created_at": 10,
            "updated_at": 10
        }))
        .unwrap()
    }

    fn store_with(m: CreatorMod) -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::new(dir.path());
        store.save(m).unwrap();
        (dir, store)
    }

    #[test]
    fn names() {
        assert_eq!(suggest_repo_name("My Cool Jokers!"), "my-cool-jokers");
        assert_eq!(suggest_repo_name("!!!"), "balatro-mod");
        assert!(valid_repo_name("my-jokers.v2"));
        assert!(!valid_repo_name("my jokers"));
        assert!(!valid_repo_name(".."));
        assert!(!valid_repo_name("x.git"));
        assert_eq!(suggest_ts_name("My Cool Jokers!"), "My_Cool_Jokers");
        assert!(valid_ts_name("My_Jokers"));
        assert!(!valid_ts_name("My-Jokers"));
        assert_eq!(ts_version("1.2.3~beta"), Some("1.2.3".into()));
        assert_eq!(ts_version("1.2"), None);
        assert_eq!(title_case("my-cool_jokers"), "My Cool Jokers");
    }

    #[test]
    fn readme_has_art_text_and_install_steps() {
        let r = readme(&sample("x"), "alice", "my-jokers", true);
        assert!(r.starts_with(README_MARK));
        assert!(r.contains("# My Jokers"));
        assert!(r.contains("Two jokers \\| one idea"));
        assert!(r.contains("assets/2x/j_lucky_fan.png"));
        assert!(r.contains("+4 Mult<br>when lucky"));
        assert!(r.contains("releases/latest"));
        assert!(r.contains("![](thumbnail.png)"));
        assert_eq!(
            drop_local_img("| <img src=\"assets/2x/j.png\" width=\"95\"> | **A** |"),
            "|  | **A** |"
        );
    }

    #[test]
    fn repo_files_skip_marker_and_add_project() {
        let (_d, store) = store_with(sample("myj"));
        let req = PublishRequest {
            id: "myj".into(),
            repo: "my-jokers".into(),
            thumbnail_png: None,
            notes: None,
        };
        let (_, files, zip) = repo_files(&store, &req, "alice", false).unwrap();
        let paths: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
        assert!(paths.contains(&"main.lua"));
        assert!(paths.contains(&"myj.json"));
        assert!(paths.contains(&PROJECT_FILE));
        assert!(paths.contains(&"README.md"));
        assert!(paths.contains(&"assets/2x/j_lucky_fan.png"));
        assert!(!paths.iter().any(|p| p.contains("bmm-creator")));
        let z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        assert!(
            z.file_names()
                .filter_map(|n| n.ok())
                .any(|n| n == "my-jokers/main.lua")
        );
        // the repo's project file isn't mistaken for a mod manifest
        assert!(crate::manifest::skip_json(PROJECT_FILE));
    }

    fn png(w: u32, h: u32) -> String {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0]);
        BASE64.encode(b)
    }

    #[test]
    fn thunderstore_zip_layout() {
        let (_d, store) = store_with(sample("myj"));
        let mut req = ThunderstoreRequest {
            id: "myj".into(),
            name: "My_Jokers".into(),
            icon_png: png(256, 256),
            website_url: "https://github.com/alice/my-jokers".into(),
            dependencies: vec!["Steamodded-smods-1.0.0".into()],
        };
        let (_, zip) = thunderstore_zip(&store, &req).unwrap();
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(zip)).unwrap();
        let names: Vec<String> = z
            .file_names()
            .filter_map(|n| n.ok().map(|n| n.into_owned()))
            .collect();
        for n in [
            "manifest.json",
            "icon.png",
            "README.md",
            "main.lua",
            "myj.json",
        ] {
            assert!(names.contains(&n.to_string()), "{n} missing: {names:?}");
        }
        let mut manifest = String::new();
        z.by_name("manifest.json")
            .unwrap()
            .read_to_string(&mut manifest)
            .unwrap();
        let v: serde_json::Value = serde_json::from_str(&manifest).unwrap();
        assert_eq!(v["name"], "My_Jokers");
        assert_eq!(v["version_number"], "1.0.0");
        assert_eq!(v["dependencies"][0], "Steamodded-smods-1.0.0");
        let mut readme = String::new();
        z.by_name("README.md")
            .unwrap()
            .read_to_string(&mut readme)
            .unwrap();
        assert!(!readme.contains(README_MARK));
        assert!(readme.contains(
            "https://raw.githubusercontent.com/alice/my-jokers/HEAD/assets/2x/j_lucky_fan.png"
        ));

        req.icon_png = png(128, 128);
        assert!(thunderstore_zip(&store, &req).is_err());
        req.icon_png = png(256, 256);
        req.name = "bad-name".into();
        assert!(thunderstore_zip(&store, &req).is_err());
    }

    #[test]
    fn live_creations_merge_by_repo() {
        let mut idx = crate::model::ModIndex {
            generated_at: 0,
            mods: vec![ModEntry {
                id: "bmi:Alice@Old".into(),
                repo: Some("https://github.com/alice/old-jokers".into()),
                ..Default::default()
            }],
        };
        let mk = |name: &str| {
            live_entry(SearchRepo {
                full_name: format!("alice/{name}"),
                name: name.into(),
                html_url: format!("https://github.com/alice/{name}"),
                description: Some("hi".into()),
                pushed_at: Some("2026-12-01T00:00:00Z".into()),
                archived: false,
                fork: false,
                owner: SearchOwner {
                    login: "alice".into(),
                },
            })
        };
        let added = merge_live(&mut idx, vec![mk("old-jokers"), mk("new-jokers")]);
        assert_eq!(added, 1);
        let e = idx.mods.last().unwrap();
        assert_eq!(e.id, "gh:alice/new-jokers");
        assert!(e.made_with_app);
        assert_eq!(e.deps, vec![STEAMODDED_DEPENDENCY.to_string()]);
        assert!(matches!(
            crate::github::classify_download(&e.download_url),
            crate::github::DownloadKind::LatestRelease { .. }
        ));
    }

    // -- a tiny fake github for the publish flow -----------------------------

    #[derive(Default)]
    struct Fake {
        exists: bool,
        foreign: bool,
        files: HashMap<String, Vec<u8>>,
        head: u32,
        blobs: HashMap<String, Vec<u8>>,
        trees: HashMap<String, HashMap<String, Vec<u8>>>,
        commits: HashMap<String, String>,
        next: u32,
        topics: Vec<String>,
        release: Option<u64>,
        assets: Vec<(String, usize)>,
        deleted_releases: usize,
    }

    fn tree_id(files: &HashMap<String, Vec<u8>>) -> String {
        let mut keys: Vec<_> = files.iter().collect();
        keys.sort();
        let mut h = sha2::Sha256::new();
        use sha2::Digest;
        for (k, v) in keys {
            h.update(k.as_bytes());
            h.update(v);
        }
        format!(
            "tree-{}",
            h.finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        )
    }

    fn handle(f: &mut Fake, method: &str, path: &str, body: &[u8]) -> (u16, String) {
        let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
        let repo = "/repos/alice/my-jokers";
        let ok = |j: serde_json::Value| (200, j.to_string());
        let nf = (404, json!({"message": "Not Found"}).to_string());
        match (method, path) {
            ("GET", "/user") => ok(json!({"login": "alice"})),
            ("GET", p) if p == repo => {
                if f.exists {
                    ok(
                        json!({"html_url": "https://github.com/alice/my-jokers", "default_branch": "main", "size": 3}),
                    )
                } else {
                    nf
                }
            }
            ("POST", "/user/repos") => {
                assert_eq!(v["name"], "my-jokers");
                assert_eq!(v["private"], false);
                f.exists = true;
                f.files.insert("README.md".into(), b"# my-jokers".to_vec());
                f.head = 1;
                let t = tree_id(&f.files);
                f.trees.insert(t.clone(), f.files.clone());
                f.commits.insert("commit-1".into(), t);
                (201, json!({"html_url": "https://github.com/alice/my-jokers", "default_branch": "main", "size": 0}).to_string())
            }
            ("PUT", p) if p == format!("{repo}/topics") => {
                f.topics = v["names"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_str().unwrap().to_string())
                    .collect();
                ok(v)
            }
            ("GET", p) if p.starts_with(&format!("{repo}/contents/")) => {
                let file = &p[repo.len() + 10..];
                if f.foreign && file == PROJECT_FILE {
                    return ok(json!({"content": BASE64.encode(br#"{"id":"someone_else"}"#)}));
                }
                match f.files.get(file) {
                    Some(b) => ok(json!({"content": BASE64.encode(b)})),
                    None => nf,
                }
            }
            ("GET", p) if p == format!("{repo}/git/ref/heads/main") => {
                ok(json!({"object": {"sha": format!("commit-{}", f.head)}}))
            }
            ("GET", p) if p.starts_with(&format!("{repo}/git/commits/")) => {
                let c = &p[repo.len() + 13..];
                ok(json!({"tree": {"sha": f.commits[c]}}))
            }
            ("GET", p) if p.starts_with(&format!("{repo}/git/trees/")) => {
                let t = p[repo.len() + 11..].split('?').next().unwrap();
                let files = &f.trees[t];
                let items: Vec<_> = files
                    .keys()
                    .map(|k| json!({"path": k, "type": "blob"}))
                    .collect();
                ok(json!({"sha": t, "tree": items}))
            }
            ("POST", p) if p == format!("{repo}/git/blobs") => {
                f.next += 1;
                let id = format!("blob-{}", f.next);
                let bytes = BASE64.decode(v["content"].as_str().unwrap()).unwrap();
                f.blobs.insert(id.clone(), bytes);
                (201, json!({"sha": id}).to_string())
            }
            ("POST", p) if p == format!("{repo}/git/trees") => {
                let mut files = f.trees[v["base_tree"].as_str().unwrap()].clone();
                for e in v["tree"].as_array().unwrap() {
                    let path = e["path"].as_str().unwrap().to_string();
                    match e["sha"].as_str() {
                        Some(b) => {
                            files.insert(path, f.blobs[b].clone());
                        }
                        None => {
                            files.remove(&path);
                        }
                    }
                }
                let t = tree_id(&files);
                f.trees.insert(t.clone(), files);
                (201, json!({"sha": t}).to_string())
            }
            ("POST", p) if p == format!("{repo}/git/commits") => {
                f.next += 1;
                let id = format!("commit-{}", f.next);
                f.commits
                    .insert(id.clone(), v["tree"].as_str().unwrap().into());
                (201, json!({"sha": id}).to_string())
            }
            ("PATCH", p) if p == format!("{repo}/git/refs/heads/main") => {
                let c = v["sha"].as_str().unwrap();
                f.head = c.trim_start_matches("commit-").parse().unwrap();
                f.files = f.trees[&f.commits[c]].clone();
                ok(json!({}))
            }
            ("GET", p) if p == format!("{repo}/releases/tags/v1.0.0") => match f.release {
                Some(id) => ok(
                    json!({"id": id, "html_url": "https://github.com/alice/my-jokers/releases/tag/v1.0.0"}),
                ),
                None => nf,
            },
            ("DELETE", p) if p.starts_with(&format!("{repo}/releases/")) => {
                f.release = None;
                f.deleted_releases += 1;
                (204, String::new())
            }
            ("DELETE", p) if p.starts_with(&format!("{repo}/git/refs/tags/")) => {
                (204, String::new())
            }
            ("POST", p) if p == format!("{repo}/releases") => {
                assert_eq!(v["tag_name"], "v1.0.0");
                f.next += 1;
                f.release = Some(f.next as u64);
                (201, json!({"id": f.next, "html_url": "https://github.com/alice/my-jokers/releases/tag/v1.0.0"}).to_string())
            }
            ("POST", p) if p.starts_with("/uploads/repos/alice/my-jokers/releases/") => {
                let name = p.split("name=").nth(1).unwrap().to_string();
                f.assets.push((name, body.len()));
                (201, json!({}).to_string())
            }
            ("GET", p) if p.starts_with("/raw/alice/my-jokers/HEAD/") => {
                match f.files.get(&p["/raw/alice/my-jokers/HEAD/".len()..]) {
                    Some(b) => (200, String::from_utf8_lossy(b).into_owned()),
                    None => nf,
                }
            }
            _ => panic!("unexpected {method} {path}"),
        }
    }

    fn serve(state: Arc<Mutex<Fake>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("").to_string();
                let mut len = 0usize;
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    if h == "\r\n" || h.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':')
                        && k.eq_ignore_ascii_case("content-length")
                    {
                        len = v.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; len];
                reader.read_exact(&mut body).unwrap();
                let (code, text) = handle(&mut state.lock().unwrap(), &method, &path, &body);
                let resp = format!(
                    "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                    text.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn publish_makes_repo_then_updates_it() {
        let (_d, store) = store_with(sample("myj"));
        let fake = Arc::new(Mutex::new(Fake::default()));
        let base = serve(fake.clone());
        let gh = GhApi::new(
            reqwest::Client::new(),
            "t".into(),
            &base,
            &format!("{base}/uploads"),
        );
        let req = PublishRequest {
            id: "myj".into(),
            repo: "my-jokers".into(),
            thumbnail_png: Some(format!("data:image/png;base64,{}", png(640, 360))),
            notes: Some("first!".into()),
        };
        let steps = Mutex::new(Vec::new());
        let progress = |s: &str| steps.lock().unwrap().push(s.to_string());

        let r = publish(&gh, &store, "alice", &req, &progress)
            .await
            .unwrap();
        assert!(r.created);
        assert!(!r.unchanged);
        assert_eq!(r.version, "1.0.0");
        {
            let f = fake.lock().unwrap();
            assert!(f.topics.contains(&CREATION_TOPIC.to_string()));
            for p in [
                "main.lua",
                "myj.json",
                PROJECT_FILE,
                "thumbnail.png",
                "assets/1x/j_lucky_fan.png",
            ] {
                assert!(f.files.contains_key(p), "{p} missing");
            }
            assert!(f.files["README.md"].starts_with(README_MARK.as_bytes()));
            assert_eq!(f.assets.len(), 1);
            assert_eq!(f.assets[0].0, "my-jokers.zip");
            assert!(f.assets[0].1 > 100);
        }
        assert!(
            steps
                .lock()
                .unwrap()
                .contains(&"Making the repo".to_string())
        );

        // same project again: nothing to commit, release is remade
        let r = publish(&gh, &store, "alice", &req, &progress)
            .await
            .unwrap();
        assert!(!r.created);
        assert!(r.unchanged);
        assert_eq!(fake.lock().unwrap().deleted_releases, 1);

        // renamed joker: old art goes, new art arrives; hand-written README stays
        let mut m = store.load("myj").unwrap();
        m.jokers[0].key = "fan".into();
        store.save(m).unwrap();
        {
            // the author edits the README on github
            let mut f = fake.lock().unwrap();
            f.files.insert("README.md".into(), b"my own words".to_vec());
            let files = f.files.clone();
            let t = tree_id(&files);
            f.trees.insert(t.clone(), files);
            f.next += 1;
            let c = format!("commit-{}", f.next);
            f.commits.insert(c, t);
            f.head = f.next;
        }
        let r = publish(&gh, &store, "alice", &req, &progress)
            .await
            .unwrap();
        assert!(!r.unchanged);
        let f = fake.lock().unwrap();
        assert!(f.files.contains_key("assets/2x/j_fan.png"));
        assert!(!f.files.contains_key("assets/2x/j_lucky_fan.png"));
        assert_eq!(f.files["README.md"], b"my own words");
    }

    #[tokio::test]
    async fn publish_refuses_someone_elses_repo() {
        let (_d, store) = store_with(sample("myj"));
        let fake = Arc::new(Mutex::new(Fake {
            exists: true,
            foreign: true,
            ..Default::default()
        }));
        let base = serve(fake);
        let gh = GhApi::new(
            reqwest::Client::new(),
            "t".into(),
            &base,
            &format!("{base}/uploads"),
        );
        let req = PublishRequest {
            id: "myj".into(),
            repo: "my-jokers".into(),
            thumbnail_png: None,
            notes: None,
        };
        let err = publish(&gh, &store, "alice", &req, &|_| {})
            .await
            .unwrap_err();
        assert!(err.to_string().contains("pick another name"), "{err}");
    }

    #[tokio::test]
    async fn remix_copies_a_shared_project() {
        let (_d, store) = store_with(sample("myj"));
        let fake = Arc::new(Mutex::new(Fake::default()));
        let base = serve(fake.clone());
        let project = serde_json::to_vec(&sample("myj")).unwrap();
        fake.lock()
            .unwrap()
            .files
            .insert(PROJECT_FILE.into(), project);
        let m = remix_from(
            &reqwest::Client::new(),
            &store,
            &format!("{base}/raw"),
            "https://github.com/alice/my-jokers",
        )
        .await
        .unwrap();
        assert_eq!(m.id, "myj_remix");
        assert_eq!(m.name, "My Jokers (remix)");
        assert_eq!(m.jokers.len(), 1);
        let again = remix_from(
            &reqwest::Client::new(),
            &store,
            &format!("{base}/raw"),
            "https://github.com/alice/my-jokers",
        )
        .await
        .unwrap();
        assert_eq!(again.id, "myj_remix2");
        fake.lock().unwrap().files.remove(PROJECT_FILE);
        let err = remix_from(
            &reqwest::Client::new(),
            &store,
            &format!("{base}/raw"),
            "https://github.com/alice/my-jokers",
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("nothing to remix"));
    }

    #[tokio::test]
    async fn remix_keeps_hand_written_code_and_moves_its_prefix() {
        let (_d, store) = store_with(sample("myj"));
        let fake = Arc::new(Mutex::new(Fake::default()));
        let base = serve(fake.clone());
        let mut shared = sample("myj");
        shared.custom_lua = "local r = \"myjokers_shiny\"".into();
        shared.jokers[0].code.fields = "in_pool = function() return true end,".into();
        shared.jokers[0].code.after = "obj.cost = 1".into();
        let project = serde_json::to_vec(&shared).unwrap();
        fake.lock()
            .unwrap()
            .files
            .insert(PROJECT_FILE.into(), project);
        let m = remix_from(
            &reqwest::Client::new(),
            &store,
            &format!("{base}/raw"),
            "https://github.com/alice/my-jokers",
        )
        .await
        .unwrap();
        assert_eq!(m.prefix, "myjokersrx");
        assert_eq!(m.custom_lua, "local r = \"myjokersrx_shiny\"");
        assert_eq!(m.jokers[0].code.fields, "in_pool = function() return true end,");
        assert_eq!(m.jokers[0].code.after, "obj.cost = 1");
        let lua = crate::creator::build(&m).unwrap().main_lua;
        assert!(lua.contains("local obj = SMODS.Joker"));
    }
}
