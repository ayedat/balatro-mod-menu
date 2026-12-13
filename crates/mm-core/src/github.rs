//! Github helpers. The link parsing is used by the app; the API parts are used
//! by the index builder in CI to keep versions fresh and find new mods.

use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use serde::Deserialize;

use crate::manifest::{self, Manifest};
use crate::model::{ModEntry, Source, now_unix};
use crate::{Error, Result};

const API_TIMEOUT: Duration = Duration::from_secs(30);

#[inline]
fn valid_repo_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn has_git_suffix(s: &str) -> bool {
    s.len() >= 4 && s.is_char_boundary(s.len() - 4) && s[s.len() - 4..].eq_ignore_ascii_case(".git")
}

fn strip_git_suffix(s: &str) -> &str {
    if has_git_suffix(s) {
        &s[..s.len() - 4]
    } else {
        s
    }
}

fn is_github_host(host: &str) -> bool {
    host.eq_ignore_ascii_case("github.com") || host.eq_ignore_ascii_case("www.github.com")
}

fn host_without_port(authority: &str) -> &str {
    match authority.rsplit_once(':') {
        Some((host, port))
            if !host.is_empty() && !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) =>
        {
            host
        }
        _ => authority,
    }
}

/// Path after the host, with query and fragment removed. Rejects non-http(s),
/// userinfo, and non-GitHub hosts. Borrows `url`.
fn github_request_path(url: &str) -> Option<&str> {
    let trimmed = url.trim();
    let (scheme, after_scheme) = trimmed.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let (authority, raw_path) = after_scheme.split_once('/')?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    if !is_github_host(host_without_port(authority)) {
        return None;
    }
    Some(raw_path.split(['?', '#']).next().unwrap_or(""))
}

struct GithubParts<'a> {
    owner: &'a str,
    /// Repo with one trailing `.git` removed.
    repo: &'a str,
    /// Repo segment before `.git` stripping.
    repo_raw: &'a str,
    /// Path after `owner/repo`, without query or fragment.
    rest: &'a str,
}

/// Zero-allocation GitHub URL split. Rejects `.` / `..` segments, credentials,
/// and bad hosts. Query and fragment are not part of the repo name.
fn github_parts(url: &str) -> Option<GithubParts<'_>> {
    let path = github_request_path(url)?;
    if path.split('/').any(|seg| seg == "." || seg == "..") {
        return None;
    }
    let mut parts = path.splitn(3, '/');
    let owner = parts.next()?.trim();
    let repo_raw = parts.next()?.trim();
    let rest = parts.next().unwrap_or("");
    let repo = strip_git_suffix(repo_raw);
    if !valid_repo_segment(owner) || !valid_repo_segment(repo) {
        return None;
    }
    Some(GithubParts {
        owner,
        repo,
        repo_raw,
        rest,
    })
}

/// `reqwest::Url` confirmation wrapped around [`parse_repo_str`].
/// Catches normalization (`%2e%2e`) that the borrowed splitter does not resolve.
fn parsed_repo_matches(url: &str, owner: &str, repo: &str) -> bool {
    let trimmed = url.trim();
    let Ok(parsed) = reqwest::Url::parse(trimmed) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    if !matches!(host, "github.com" | "www.github.com") {
        return false;
    }
    let Some((_, after_scheme)) = trimmed.split_once("://") else {
        return false;
    };
    let raw_path = after_scheme
        .split_once('/')
        .map(|(_, p)| p)
        .unwrap_or("")
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    if raw_path.split('/').any(|s| s == "." || s == "..") {
        return false;
    }
    let path = parsed.path().trim_start_matches('/');
    let mut segs = path.splitn(3, '/');
    let Some(p_owner) = segs.next() else {
        return false;
    };
    let Some(p_repo) = segs.next() else {
        return false;
    };
    p_owner == owner && strip_git_suffix(p_repo) == repo
}

/// Zero-allocation version of [`parse_repo`].
/// `https://github.com/Owner/Repo/anything` -> `("Owner", "Repo")`
pub fn parse_repo_str(url: &str) -> Option<(&str, &str)> {
    let parts = github_parts(url)?;
    Some((parts.owner, parts.repo))
}

/// `https://github.com/Owner/Repo/anything` -> `("Owner", "Repo")`
pub fn parse_repo(url: &str) -> Option<(String, String)> {
    let (owner, repo) = parse_repo_str(url)?;
    if !parsed_repo_matches(url, owner, repo) {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

pub fn repo_key(url: &str) -> Option<String> {
    let (o, r) = parse_repo_str(url)?;
    let mut out = String::with_capacity(o.len() + 1 + r.len());
    if o.is_ascii() && r.is_ascii() {
        for b in o.bytes() {
            out.push(b.to_ascii_lowercase() as char);
        }
        out.push('/');
        for b in r.bytes() {
            out.push(b.to_ascii_lowercase() as char);
        }
    } else {
        out.push_str(&o.to_lowercase());
        out.push('/');
        out.push_str(&r.to_lowercase());
    }
    Some(out)
}

#[derive(Debug, PartialEq)]
pub enum DownloadKind {
    /// `.../releases/download/<tag>/<file>`
    Release {
        owner: String,
        repo: String,
        file: String,
    },
    /// `.../releases/latest/download/<file>`: always the newest already
    LatestRelease {
        owner: String,
        repo: String,
    },
    /// `.../archive/refs/heads/<branch>.zip` (or `archive/<branch>.zip`)
    Branch {
        owner: String,
        repo: String,
        branch: String,
    },
    /// `.../archive/refs/tags/<tag>.zip`: pinned to a tag, moved to the newest release
    Tag {
        owner: String,
        repo: String,
    },
    Other,
}

fn strip_zip_suffix(s: &str) -> Option<&str> {
    if s.len() >= 4
        && s.is_char_boundary(s.len() - 4)
        && s[s.len() - 4..].eq_ignore_ascii_case(".zip")
    {
        Some(&s[..s.len() - 4])
    } else {
        None
    }
}

pub fn classify_download(url: &str) -> DownloadKind {
    let Some(parts) = github_parts(url) else {
        return DownloadKind::Other;
    };
    // `repo.git/archive/...` is not a clone URL; don't treat `.git` as a
    // strippable suffix once there is a download path after it.
    if has_git_suffix(parts.repo_raw) {
        return DownloadKind::Other;
    }
    let owner = parts.owner.to_string();
    let repo = parts.repo.to_string();
    let rest = parts.rest;
    if let Some(r) = rest.strip_prefix("releases/latest/download/")
        && !r.is_empty()
    {
        return DownloadKind::LatestRelease { owner, repo };
    }
    if let Some(r) = rest.strip_prefix("releases/download/")
        && let Some((tag, file)) = r.split_once('/')
        && !tag.is_empty()
        && !file.is_empty()
    {
        return DownloadKind::Release {
            owner,
            repo,
            file: file.to_string(),
        };
    }
    if let Some(tag) = rest.strip_prefix("archive/refs/tags/")
        && !tag.is_empty()
    {
        return DownloadKind::Tag { owner, repo };
    }
    let branch = rest
        .strip_prefix("archive/refs/heads/")
        .or_else(|| rest.strip_prefix("archive/"))
        .and_then(strip_zip_suffix);
    match branch {
        Some(b) if !b.is_empty() => DownloadKind::Branch {
            owner,
            repo,
            branch: b.to_string(),
        },
        _ => DownloadKind::Other,
    }
}

// ---------------------------------------------------------------------------
// API client with a request budget, so a big run can't eat the whole rate limit
// ---------------------------------------------------------------------------

pub struct Github {
    client: reqwest::Client,
    token: Option<String>,
    remaining: AtomicI64,
    /// Stop making API calls once the rate limit gets this low.
    reserve: i64,
}

#[derive(Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

#[derive(Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Deserialize)]
struct Commit {
    sha: String,
    commit: CommitInner,
}
#[derive(Deserialize)]
struct CommitInner {
    committer: Option<Person>,
}
#[derive(Deserialize)]
struct Person {
    date: Option<String>,
}

#[derive(Deserialize)]
struct ContentItem {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    download_url: Option<String>,
}

#[derive(Deserialize)]
pub struct Repo {
    pub full_name: String,
    pub html_url: String,
    #[serde(default)]
    pub description: Option<String>,
    pub default_branch: String,
    #[serde(default)]
    pub pushed_at: Option<String>,
    #[serde(default)]
    pub stargazers_count: u64,
    #[serde(default)]
    pub fork: bool,
    #[serde(default)]
    pub archived: bool,
    pub owner: Owner,
    pub name: String,
    #[serde(default)]
    pub topics: Vec<String>,
}

#[derive(Deserialize)]
pub struct Owner {
    pub login: String,
}

#[derive(Deserialize)]
struct Search {
    items: Vec<Repo>,
}

/// What we learned by looking inside a repo.
#[derive(Default)]
pub struct RepoScan {
    pub manifest: Option<Manifest>,
    /// Has a lovely.toml or lovely/ folder (lovely-only mods have no manifest).
    pub lovely: bool,
    /// Has the Create tab's project file: shared from this app.
    pub made_with_app: bool,
    /// Has a `thumbnail.png` at the top (shared creations do).
    pub thumbnail: bool,
}

fn percent_encode(s: &str, keep_slash: bool) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let safe = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'~')
            || (keep_slash && b == b'/');
        if safe {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Update tracked rate-limit budget and translate 403/429 rate-limit responses
/// into actionable errors.
fn check_rate_limit(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    remaining: &AtomicI64,
) -> Result<()> {
    // search has its own small per-minute limit (30); only the main
    // ("core") limit counts toward the budget
    let core = headers
        .get("x-ratelimit-resource")
        .and_then(|v| v.to_str().ok())
        .is_none_or(|r| r == "core");
    let left: Option<i64> = headers
        .get("x-ratelimit-remaining")
        .and_then(|v| v.to_str().ok()?.parse().ok());
    if core && let Some(left) = left {
        remaining.fetch_min(left, Ordering::Relaxed);
    }
    let retry_after = headers
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let is_rate_limited = status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || (status == reqwest::StatusCode::FORBIDDEN && (left == Some(0) || retry_after.is_some()));
    if is_rate_limited {
        if core && left == Some(0) {
            remaining.store(0, Ordering::Relaxed);
        }
        return Err(match retry_after {
            Some(s) => Error::msg(format!("github rate limited (retry after {s}s)")),
            None => Error::msg("github rate limit exceeded"),
        });
    }
    Ok(())
}

impl Github {
    pub fn new(token: Option<String>) -> Self {
        Self::with_client(crate::http_client(), token)
    }

    /// Construct a GitHub client reusing an existing pooled `reqwest::Client`.
    pub fn with_client(client: reqwest::Client, token: Option<String>) -> Self {
        Self {
            client,
            token: token.filter(|t| !t.is_empty()),
            remaining: AtomicI64::new(i64::MAX),
            reserve: 40,
        }
    }

    pub fn budget_left(&self) -> bool {
        self.remaining.load(Ordering::Relaxed) > self.reserve
    }

    async fn api<T: for<'de> Deserialize<'de>>(&self, path: &str) -> Result<T> {
        if !self.budget_left() {
            return Err(Error::msg("github rate limit budget used up"));
        }
        let mut req = self
            .client
            .get(format!("https://api.github.com/{path}"))
            .timeout(API_TIMEOUT)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(t) = &self.token {
            req = req.bearer_auth(t);
        }
        let resp = req.send().await?;
        check_rate_limit(resp.status(), resp.headers(), &self.remaining)?;
        Ok(resp.error_for_status()?.json().await?)
    }

    async fn raw(&self, url: &str) -> Result<String> {
        Ok(self
            .client
            .get(url)
            .timeout(API_TIMEOUT)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?)
    }

    pub async fn latest_release(&self, owner: &str, repo: &str) -> Result<Release> {
        self.api(&format!("repos/{owner}/{repo}/releases/latest"))
            .await
    }

    /// Short sha and date of the newest commit on a branch.
    pub async fn branch_head(
        &self,
        owner: &str,
        repo: &str,
        branch: &str,
    ) -> Result<(String, Option<i64>)> {
        let encoded_branch = percent_encode(branch, true);
        let c: Commit = self
            .api(&format!("repos/{owner}/{repo}/commits/{encoded_branch}"))
            .await?;
        let date = c
            .commit
            .committer
            .and_then(|p| p.date)
            .and_then(|d| crate::index::parse_date(&d));
        Ok((c.sha.chars().take(7).collect(), date))
    }

    /// Look at the repo's top folder for a Steamodded manifest / lovely patches.
    /// One API call; the manifest itself comes from raw.githubusercontent.com.
    pub async fn scan_repo(&self, owner: &str, repo: &str) -> Result<RepoScan> {
        let items: Vec<ContentItem> = self.api(&format!("repos/{owner}/{repo}/contents/")).await?;
        let mut scan = RepoScan {
            lovely: items
                .iter()
                .any(|i| i.name == "lovely.toml" || (i.name == "lovely" && i.kind == "dir")),
            made_with_app: items
                .iter()
                .any(|i| i.kind == "file" && i.name == crate::share::PROJECT_FILE),
            thumbnail: items
                .iter()
                .any(|i| i.kind == "file" && i.name == "thumbnail.png"),
            ..Default::default()
        };
        for item in items
            .iter()
            .filter(|i| i.kind == "file" && !manifest::skip_json(&i.name))
        {
            let Some(url) = &item.download_url else {
                continue;
            };
            if let Ok(text) = self.raw(url).await
                && let Some(m) = manifest::parse_manifest(&text)
            {
                scan.manifest = Some(m);
                break;
            }
        }
        Ok(scan)
    }

    pub async fn search_repos(&self, query: &str, page: u32) -> Result<Vec<Repo>> {
        // stay under search's 30 requests a minute
        tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
        let q = percent_encode(query, false);
        let s: Search = self
            .api(&format!(
                "search/repositories?q={q}&sort=updated&order=desc&per_page=100&page={page}"
            ))
            .await?;
        Ok(s.items)
    }
}

#[inline]
fn ends_with_zip(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() >= 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".zip")
}

#[inline]
fn asset_stem(s: &str) -> &str {
    match s.bytes().position(|b| b.is_ascii_digit()) {
        Some(pos) => &s[..pos],
        None => s,
    }
}

/// Pick the release asset that replaces `old_file` in a newer release.
pub fn pick_asset<'a>(assets: &'a [Asset], old_file: &str) -> Option<&'a Asset> {
    let mut single_zip: Option<&'a Asset> = None;
    let mut zip_count = 0usize;
    for a in assets {
        if a.name == old_file {
            return Some(a);
        }
        if ends_with_zip(&a.name) {
            zip_count += 1;
            if zip_count == 1 {
                single_zip = Some(a);
            }
        }
    }
    if zip_count == 1 {
        return single_zip;
    }
    // names often carry the version ("mod-1.2.zip" -> "mod-1.3.zip"): match on the part before any digit
    let want = asset_stem(old_file);
    let want_len = if want.is_ascii() {
        want.len()
    } else {
        want.to_lowercase().len()
    };
    if want_len >= 3 {
        return assets.iter().find(|a| {
            if !ends_with_zip(&a.name) {
                return false;
            }
            let s = asset_stem(&a.name);
            if want.is_ascii() && s.is_ascii() {
                s.eq_ignore_ascii_case(want)
            } else {
                s.to_lowercase() == want.to_lowercase()
            }
        });
    }
    None
}

/// Refresh one entry from github: newest version, download link, date, and
/// what its manifest says. Leaves the entry alone where it can't tell.
pub async fn refresh_entry(gh: &Github, e: &mut ModEntry) -> Result<()> {
    let Some((owner, repo)) =
        parse_repo(&e.download_url).or_else(|| e.repo.as_deref().and_then(parse_repo))
    else {
        return Ok(());
    };
    match classify_download(&e.download_url) {
        DownloadKind::Release { file, .. } => {
            let rel = gh.latest_release(&owner, &repo).await?;
            if let Some(a) = pick_asset(&rel.assets, &file) {
                e.download_url = a.browser_download_url.clone();
                e.version = rel.tag_name.clone();
                e.updated_at = rel
                    .published_at
                    .as_deref()
                    .and_then(crate::index::parse_date)
                    .or(e.updated_at);
            }
        }
        DownloadKind::LatestRelease { .. } => {
            let rel = gh.latest_release(&owner, &repo).await?;
            e.version = rel.tag_name.clone();
            e.updated_at = rel
                .published_at
                .as_deref()
                .and_then(crate::index::parse_date)
                .or(e.updated_at);
        }
        DownloadKind::Tag { .. } => {
            let rel = gh.latest_release(&owner, &repo).await?;
            e.download_url = format!(
                "https://github.com/{owner}/{repo}/archive/refs/tags/{}.zip",
                rel.tag_name
            );
            e.version = rel.tag_name.clone();
            e.updated_at = rel
                .published_at
                .as_deref()
                .and_then(crate::index::parse_date)
                .or(e.updated_at);
        }
        DownloadKind::Branch { branch, .. } => {
            let (sha, date) = gh.branch_head(&owner, &repo, &branch).await?;
            e.version = sha;
            e.updated_at = date.or(e.updated_at);
        }
        DownloadKind::Other => {}
    }
    if let Ok(scan) = gh.scan_repo(&owner, &repo).await {
        apply_manifest(e, scan.manifest.as_ref());
        apply_creation(e, &owner, &repo, &scan);
    }
    e.checked_at = Some(now_unix());
    Ok(())
}

fn apply_manifest(e: &mut ModEntry, m: Option<&Manifest>) {
    if let Some(m) = m {
        let mut ids = m.ids();
        for id in std::mem::take(&mut e.mod_ids) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        e.mod_ids = ids;
        e.deps = m.dependencies.clone();
        e.conflicts = m.conflicts.clone();
    }
}

/// Mark mods shared from the Create tab, and use their own thumbnail.
fn apply_creation(e: &mut ModEntry, owner: &str, repo: &str, scan: &RepoScan) {
    if !scan.made_with_app {
        return;
    }
    e.made_with_app = true;
    if scan.thumbnail {
        e.thumbnail_url = Some(format!(
            "https://raw.githubusercontent.com/{owner}/{repo}/HEAD/thumbnail.png"
        ));
    }
    if e.deps.is_empty() {
        e.deps = vec![crate::creator::STEAMODDED_DEPENDENCY.to_string()];
    }
}

/// Topics people tag balatro mods with.
pub const DISCOVERY_TOPICS: &[&str] = &[
    "balatro-mod",
    "balatro-mods",
    "steamodded",
    "balatro-modding",
    "smods",
    "balatro",
];

/// Text searches for mods whose repos have no topics.
pub const DISCOVERY_SEARCHES: &[&str] = &[
    "balatro in:name,description language:lua",
    "steamodded in:name,description,readme language:lua",
    "balatro mod in:readme language:lua",
];

/// Find balatro mods on github that the index doesn't have yet.
/// `known` holds lowercase `owner/repo` keys already covered.
pub async fn discover(
    gh: &Github,
    known: &HashSet<String>,
    max_new: usize,
    pushed_since: &str,
) -> Vec<ModEntry> {
    let mut seen = known.clone();
    let mut candidates: Vec<Repo> = Vec::new();
    // creations shared from the Create tab go first: they're new, so they
    // have no stars yet and would never make the cut below
    let mut creations: Vec<Repo> = Vec::new();
    for page in 1..=3 {
        let q = format!(
            "topic:{} fork:false archived:false",
            crate::share::CREATION_TOPIC
        );
        let Ok(items) = gh.search_repos(&q, page).await else {
            break;
        };
        let n = items.len();
        for r in items {
            if seen.insert(r.full_name.to_lowercase()) {
                creations.push(r);
            }
        }
        if n < 100 {
            break;
        }
    }
    // tagged repos first, then plain searches for the many mods that never
    // tag their repo (mods are lua, which keeps out most unrelated hits)
    let queries = DISCOVERY_TOPICS
        .iter()
        .map(|t| format!("topic:{t}"))
        .chain(DISCOVERY_SEARCHES.iter().map(|q| q.to_string()));
    for query in queries {
        for page in 1..=3 {
            let q = format!("{query} fork:false archived:false pushed:>{pushed_since}");
            let Ok(items) = gh.search_repos(&q, page).await else {
                break;
            };
            let n = items.len();
            for r in items {
                if seen.insert(r.full_name.to_lowercase()) && !r.fork && !r.archived {
                    candidates.push(r);
                }
            }
            if n < 100 {
                break;
            }
        }
    }
    // most-starred first, so the budget goes to the mods people actually use
    candidates.sort_by_key(|r| std::cmp::Reverse(r.stargazers_count));
    creations.append(&mut candidates);
    let candidates = creations;

    let mut out = Vec::new();
    for r in candidates {
        if out.len() >= max_new || !gh.budget_left() {
            break;
        }
        let Ok(scan) = gh.scan_repo(&r.owner.login, &r.name).await else {
            continue;
        };
        // only things that are clearly balatro mods
        if scan.manifest.is_none() && !scan.lovely {
            continue;
        }
        if let Some(mut e) = github_entry(gh, &r, scan.manifest.as_ref()).await {
            apply_creation(&mut e, &r.owner.login, &r.name, &scan);
            out.push(e);
        }
    }
    out
}

async fn github_entry(gh: &Github, r: &Repo, m: Option<&Manifest>) -> Option<ModEntry> {
    let (owner, name) = (&r.owner.login, &r.name);
    let pushed = r.pushed_at.as_deref().and_then(crate::index::parse_date);
    // prefer an unambiguous release zip; otherwise fall back to the default branch
    let release_pick = gh.latest_release(owner, name).await.ok().and_then(|rel| {
        let a = pick_asset(&rel.assets, "")?;
        Some((
            a.browser_download_url.clone(),
            rel.tag_name.clone(),
            rel.published_at
                .as_deref()
                .and_then(crate::index::parse_date),
        ))
    });
    let (download_url, version, updated_at) = match release_pick {
        Some(picked) => picked,
        None => {
            let (sha, date) = gh.branch_head(owner, name, &r.default_branch).await.ok()?;
            (
                format!(
                    "https://github.com/{owner}/{name}/archive/refs/heads/{}.zip",
                    percent_encode(&r.default_branch, true)
                ),
                sha,
                date.or(pushed),
            )
        }
    };
    let title = m
        .map(|m| m.name.trim())
        .filter(|t| !t.is_empty())
        .map(String::from)
        .unwrap_or_else(|| name.replace(['-', '_'], " "));
    let summary = m
        .map(|m| m.description.trim())
        .filter(|d| !d.is_empty())
        .map(String::from)
        .or_else(|| r.description.clone())
        .unwrap_or_default();
    let mut e = ModEntry {
        id: format!("gh:{}", r.full_name),
        source: Source::Github,
        title,
        author: owner.clone(),
        summary,
        categories: vec![],
        version,
        download_url,
        repo: Some(r.html_url.clone()),
        thumbnail_url: Some(format!(
            "https://opengraph.githubassets.com/1/{owner}/{name}"
        )),
        folder_name: Some(name.clone()),
        updated_at,
        downloads: None,
        checked_at: Some(now_unix()),
        ..Default::default()
    };
    apply_manifest(&mut e, m);
    Some(e)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repo_links() {
        assert_eq!(
            parse_repo("https://github.com/A/b-c.git"),
            Some(("A".into(), "b-c".into()))
        );
        assert_eq!(
            parse_repo("https://github.com/A/b/releases/download/v1/x.zip"),
            Some(("A".into(), "b".into()))
        );
        assert_eq!(parse_repo("https://github.com/A"), None);
        assert_eq!(parse_repo("https://gitlab.com/A/b"), None);
    }

    #[test]
    fn classifies_downloads() {
        use DownloadKind::*;
        assert_eq!(
            classify_download(
                "https://github.com/1988Koi/Silly-Jokers/releases/download/Mod/sillyjokers.zip"
            ),
            Release {
                owner: "1988Koi".into(),
                repo: "Silly-Jokers".into(),
                file: "sillyjokers.zip".into()
            }
        );
        assert_eq!(
            classify_download(
                "https://github.com/yinzhi24/TaoistTalismans/archive/refs/heads/main.zip"
            ),
            Branch {
                owner: "yinzhi24".into(),
                repo: "TaoistTalismans".into(),
                branch: "main".into()
            }
        );
        assert_eq!(
            classify_download("https://github.com/a/b/archive/master.zip"),
            Branch {
                owner: "a".into(),
                repo: "b".into(),
                branch: "master".into()
            }
        );
        assert_eq!(
            classify_download("https://github.com/a/b/releases/latest/download/x.zip"),
            LatestRelease {
                owner: "a".into(),
                repo: "b".into()
            }
        );
        assert_eq!(
            classify_download("https://github.com/Steamodded/smods/archive/refs/tags/26.829.0.zip"),
            Tag {
                owner: "Steamodded".into(),
                repo: "smods".into()
            }
        );
        assert_eq!(classify_download("https://cdn.example.com/a.zip"), Other);
    }

    #[test]
    fn picks_matching_asset() {
        let a = |n: &str| Asset {
            name: n.into(),
            browser_download_url: format!("https://x/{n}"),
        };
        let assets = vec![
            a("Cool-1.3.zip"),
            a("Cool-1.3-source.tar.gz"),
            a("Other-1.3.zip"),
        ];
        assert_eq!(
            pick_asset(&assets, "Cool-1.2.zip").unwrap().name,
            "Cool-1.3.zip"
        );
        assert_eq!(
            pick_asset(&[a("only.zip")], "whatever.zip").unwrap().name,
            "only.zip"
        );
        assert_eq!(
            pick_asset(&[a("Cool-2.0.ZIP"), a("Other-2.0.zip")], "cool-1.0.zip")
                .unwrap()
                .name,
            "Cool-2.0.ZIP"
        );
        assert!(pick_asset(&[a("a.zip"), a("b.zip")], "zz").is_none());
    }

    #[test]
    fn parse_repo_str_and_repo_key_match_parse_repo() {
        assert_eq!(
            parse_repo_str("  https://www.github.com/Foo/Bar.git?x=1  "),
            Some(("Foo", "Bar"))
        );
        assert_eq!(
            parse_repo("  https://www.github.com/Foo/Bar.git?x=1  "),
            Some(("Foo".into(), "Bar".into()))
        );
        assert_eq!(
            repo_key("https://github.com/Foo/Bar-Baz/releases/download/v1/x.zip").as_deref(),
            Some("foo/bar-baz")
        );
        assert_eq!(
            classify_download("https://github.com/a/b.git/archive/main.zip"),
            DownloadKind::Other
        );
    }

    #[test]
    fn parse_repo_rejects_traversal_and_fragments_and_accepts_case_variants() {
        assert_eq!(parse_repo("https://github.com/foo/.."), None);
        assert_eq!(parse_repo("https://github.com/../bar"), None);
        assert_eq!(parse_repo("https://github.com/foo/."), None);
        assert_eq!(parse_repo("https://github.com/foo#readme"), None);
        assert_eq!(parse_repo("https://github.com/foo?tab"), None);
        assert_eq!(
            parse_repo("https://GitHub.com/Owner/Repo"),
            Some(("Owner".into(), "Repo".into()))
        );
        assert_eq!(
            parse_repo("http://www.github.com/Owner/Repo.git"),
            Some(("Owner".into(), "Repo".into()))
        );
        assert_eq!(parse_repo("https://user:token@github.com/Owner/Repo"), None);
        assert_eq!(parse_repo("https://github.com.evil.com/Owner/Repo"), None);
    }

    #[test]
    fn classify_download_handles_www_case_queries_and_empty_parts() {
        use DownloadKind::*;
        assert_eq!(
            classify_download("https://www.github.com/A/B/releases/download/v1/mod.zip?raw=1"),
            Release {
                owner: "A".into(),
                repo: "B".into(),
                file: "mod.zip".into()
            }
        );
        assert_eq!(
            classify_download("https://GitHub.com/A/B/archive/refs/heads/main.zip?x=1"),
            Branch {
                owner: "A".into(),
                repo: "B".into(),
                branch: "main".into()
            }
        );
        assert_eq!(
            classify_download("https://github.com/A/B/releases/download/v1/"),
            Other
        );
        assert_eq!(
            classify_download("https://github.com/A/B/archive/refs/tags/"),
            Other
        );
    }

    #[test]
    fn rate_limit_handler_detects_403_429_and_retry_after() {
        use reqwest::header::{HeaderMap, HeaderValue};

        let rem = AtomicI64::new(i64::MAX);
        let mut h = HeaderMap::new();
        h.insert("x-ratelimit-resource", HeaderValue::from_static("core"));
        h.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
        let err = check_rate_limit(reqwest::StatusCode::FORBIDDEN, &h, &rem).unwrap_err();
        assert!(err.to_string().contains("rate limit"));
        assert_eq!(rem.load(Ordering::Relaxed), 0);

        // Secondary rate limit on 429 with Retry-After must not wipe unrelated budget
        let rem2 = AtomicI64::new(500);
        let mut h2 = HeaderMap::new();
        h2.insert("x-ratelimit-resource", HeaderValue::from_static("search"));
        h2.insert("retry-after", HeaderValue::from_static("60"));
        let err2 =
            check_rate_limit(reqwest::StatusCode::TOO_MANY_REQUESTS, &h2, &rem2).unwrap_err();
        assert!(err2.to_string().contains("60s"));
        assert_eq!(rem2.load(Ordering::Relaxed), 500);

        // Regular 200 updates remaining and returns Ok
        let rem3 = AtomicI64::new(i64::MAX);
        let mut h3 = HeaderMap::new();
        h3.insert("x-ratelimit-remaining", HeaderValue::from_static("123"));
        assert!(check_rate_limit(reqwest::StatusCode::OK, &h3, &rem3).is_ok());
        assert_eq!(rem3.load(Ordering::Relaxed), 123);
    }

    #[test]
    fn percent_encodes_query_and_branch_special_chars() {
        assert_eq!(
            percent_encode("a&b=c#d+e%f:g>h i", false),
            "a%26b%3Dc%23d%2Be%25f%3Ag%3Eh%20i"
        );
        assert_eq!(
            percent_encode("feature/my #1?", true),
            "feature/my%20%231%3F"
        );
    }
}
