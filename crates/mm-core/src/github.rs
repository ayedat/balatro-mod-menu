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

fn valid_repo_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

fn strip_git_suffix(s: &str) -> &str {
    if s.len() >= 4 && s[s.len() - 4..].eq_ignore_ascii_case(".git") {
        &s[..s.len() - 4]
    } else {
        s
    }
}

/// Parse a GitHub URL into `(owner, repo, rest_path)` (without query or fragment).
fn split_github_url(url: &str) -> Option<(String, String, String)> {
    let trimmed = url.trim();
    let parsed = reqwest::Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?;
    if !matches!(host, "github.com" | "www.github.com") {
        return None;
    }
    // Reject explicit traversal segments before URL normalization could hide them.
    let raw_after_scheme = trimmed.split_once("://")?.1;
    let raw_path = raw_after_scheme
        .split_once('/')
        .map(|(_, p)| p)
        .unwrap_or("")
        .split(['?', '#'])
        .next()
        .unwrap_or("");
    if raw_path.split('/').any(|s| s == "." || s == "..") {
        return None;
    }
    let path = parsed.path().trim_start_matches('/');
    let mut parts = path.splitn(3, '/');
    let owner = parts.next()?.trim();
    let repo = strip_git_suffix(parts.next()?.trim());
    let rest = parts.next().unwrap_or("").to_string();
    (valid_repo_segment(owner) && valid_repo_segment(repo)).then(|| {
        (owner.to_string(), repo.to_string(), rest)
    })
}

/// `https://github.com/Owner/Repo/anything` -> `("Owner", "Repo")`
pub fn parse_repo(url: &str) -> Option<(String, String)> {
    let (owner, repo, _) = split_github_url(url)?;
    Some((owner, repo))
}

pub fn repo_key(url: &str) -> Option<String> {
    parse_repo(url).map(|(o, r)| format!("{o}/{r}").to_lowercase())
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
    if s.len() >= 4 && s[s.len() - 4..].eq_ignore_ascii_case(".zip") {
        Some(&s[..s.len() - 4])
    } else {
        None
    }
}

pub fn classify_download(url: &str) -> DownloadKind {
    let Some((owner, repo, rest)) = split_github_url(url) else {
        return DownloadKind::Other;
    };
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
}

fn percent_encode(s: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        let safe = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'~')
            || (keep_slash && b == b'/');
        if safe {
            out.push(b as char);
        } else {
            use std::fmt::Write;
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
        || (status == reqwest::StatusCode::FORBIDDEN
            && (left == Some(0) || retry_after.is_some()));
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
        Self {
            client: crate::http_client(),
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

/// Pick the release asset that replaces `old_file` in a newer release.
pub fn pick_asset<'a>(assets: &'a [Asset], old_file: &str) -> Option<&'a Asset> {
    if let Some(a) = assets.iter().find(|a| a.name == old_file) {
        return Some(a);
    }
    let zips: Vec<&Asset> = assets
        .iter()
        .filter(|a| a.name.to_lowercase().ends_with(".zip"))
        .collect();
    if zips.len() == 1 {
        return Some(zips[0]);
    }
    // names often carry the version ("mod-1.2.zip" -> "mod-1.3.zip"): match on the part before any digit
    let stem = |s: &str| {
        s.split(|c: char| c.is_ascii_digit())
            .next()
            .unwrap_or("")
            .to_lowercase()
    };
    let want = stem(old_file);
    if want.len() >= 3 {
        return zips.into_iter().find(|a| stem(&a.name) == want);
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
        if let Some(e) = github_entry(gh, &r, scan.manifest.as_ref()).await {
            out.push(e);
        }
    }
    out
}

async fn github_entry(gh: &Github, r: &Repo, m: Option<&Manifest>) -> Option<ModEntry> {
    let (owner, name) = (&r.owner.login, &r.name);
    let pushed = r.pushed_at.as_deref().and_then(crate::index::parse_date);
    // prefer an unambiguous release zip; otherwise fall back to the default branch
    let release_pick = gh
        .latest_release(owner, name)
        .await
        .ok()
        .and_then(|rel| {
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
        .map(|m| m.name.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| name.replace(['-', '_'], " "));
    let summary = m
        .map(|m| m.description.trim().to_string())
        .filter(|d| !d.is_empty())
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
        assert!(pick_asset(&[a("a.zip"), a("b.zip")], "zz").is_none());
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
    }

    #[test]
    fn classify_download_handles_www_case_queries_and_empty_parts() {
        use DownloadKind::*;
        assert_eq!(
            classify_download(
                "https://www.github.com/A/B/releases/download/v1/mod.zip?raw=1"
            ),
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
        let err2 = check_rate_limit(reqwest::StatusCode::TOO_MANY_REQUESTS, &h2, &rem2).unwrap_err();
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
