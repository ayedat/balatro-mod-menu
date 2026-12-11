//! Github helpers. The link parsing is used by the app; the API parts are used
//! by the index builder in CI to keep versions fresh and find new mods.

use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};

use serde::Deserialize;

use crate::manifest::{self, Manifest};
use crate::model::{ModEntry, Source, now_unix};
use crate::{Error, Result};

/// `https://github.com/Owner/Repo/anything` -> `("Owner", "Repo")`
pub fn parse_repo(url: &str) -> Option<(String, String)> {
    let rest = url
        .trim()
        .strip_prefix("https://github.com/")
        .or_else(|| url.trim().strip_prefix("http://github.com/"))
        .or_else(|| url.trim().strip_prefix("https://www.github.com/"))?;
    let mut parts = rest.split(['/', '?', '#']);
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim().trim_end_matches(".git");
    let ok = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (ok(owner) && ok(repo)).then(|| (owner.to_string(), repo.to_string()))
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

pub fn classify_download(url: &str) -> DownloadKind {
    let Some((owner, repo)) = parse_repo(url) else {
        return DownloadKind::Other;
    };
    let prefix = format!("https://github.com/{owner}/{repo}/");
    let Some(rest) = url.strip_prefix(&prefix) else {
        return DownloadKind::Other;
    };
    if let Some(r) = rest.strip_prefix("releases/latest/download/")
        && !r.is_empty()
    {
        return DownloadKind::LatestRelease { owner, repo };
    }
    if let Some(r) = rest.strip_prefix("releases/download/")
        && let Some((_tag, file)) = r.split_once('/')
    {
        return DownloadKind::Release {
            owner,
            repo,
            file: file.to_string(),
        };
    }
    if rest.starts_with("archive/refs/tags/") {
        return DownloadKind::Tag { owner, repo };
    }
    let branch = rest
        .strip_prefix("archive/refs/heads/")
        .or_else(|| rest.strip_prefix("archive/"))
        .and_then(|b| b.strip_suffix(".zip"));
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
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(t) = &self.token {
            req = req.bearer_auth(t);
        }
        let resp = req.send().await?;
        // search has its own small per-minute limit (30); only the main
        // ("core") limit counts toward the budget
        let headers = resp.headers();
        let core = headers
            .get("x-ratelimit-resource")
            .and_then(|v| v.to_str().ok())
            .is_none_or(|r| r == "core");
        if core
            && let Some(left) = headers
                .get("x-ratelimit-remaining")
                .and_then(|v| v.to_str().ok()?.parse().ok())
        {
            self.remaining.fetch_min(left, Ordering::Relaxed);
        }
        Ok(resp.error_for_status()?.json().await?)
    }

    async fn raw(&self, url: &str) -> Result<String> {
        Ok(self
            .client
            .get(url)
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
        let c: Commit = self
            .api(&format!("repos/{owner}/{repo}/commits/{branch}"))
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
        let q: String = query
            .replace(' ', "+")
            .replace(':', "%3A")
            .replace('>', "%3E");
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
    // prefer a release zip; otherwise the default branch
    let (download_url, version, updated_at) = match gh.latest_release(owner, name).await {
        Ok(rel)
            if rel
                .assets
                .iter()
                .any(|a| a.name.to_lowercase().ends_with(".zip")) =>
        {
            let a = pick_asset(&rel.assets, "")?;
            (
                a.browser_download_url.clone(),
                rel.tag_name.clone(),
                rel.published_at
                    .as_deref()
                    .and_then(crate::index::parse_date),
            )
        }
        _ => {
            let (sha, date) = gh.branch_head(owner, name, &r.default_branch).await.ok()?;
            (
                format!(
                    "https://github.com/{owner}/{name}/archive/refs/heads/{}.zip",
                    r.default_branch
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
}
