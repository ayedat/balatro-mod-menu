//! The extra bits of a mod's store page: links, GitHub stats, version history,
//! the changelog file and the full README. Pure helpers are unit-tested;
//! [`fetch_mod_page`] is the only part that goes online.
//!
//! Every part is optional. A failed request turns into a short notice instead
//! of failing the whole page, so a GitHub rate limit still leaves the
//! Thunderstore history and the links.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::changelog::{
    GhRelease, clean_body, cmp_release_newest, github_json, repo_for_entry, versions_match,
};
use crate::index::{TsVersionInfo, parse_date};
use crate::model::{ModEntry, Source};
use crate::{Error, Result};

const TIMEOUT: Duration = Duration::from_secs(20);
/// README and changelog files bigger than this are cut.
const DOC_LIMIT: usize = 200_000;
/// How many GitHub releases to ask for.
const RELEASES_PER_PAGE: u32 = 30;
/// File names tried, in order, for a changelog in the repo root.
const CHANGELOG_FILES: &[&str] = &["CHANGELOG.md", "changelog.md", "Changelog.md", "CHANGES.md"];
/// File names tried, in order, for a README in the repo root.
const README_FILES: &[&str] = &["README.md", "readme.md", "Readme.md", "README.MD"];

/// Everything the store page shows beyond what the index already has.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModPage {
    pub links: Vec<PageLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stats: Option<RepoStats>,
    pub versions: Vec<VersionEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions_source: Option<VersionsSource>,
    /// Full version list on the web.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub versions_url: Option<String>,
    /// Changelog markdown: Thunderstore's CHANGELOG, or CHANGELOG.md in the repo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changelog: Option<Doc>,
    /// The repo's README, when the description shown isn't already it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub readme: Option<Doc>,
    /// Where relative links and images in the description point, for mods
    /// whose description is the repo README.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_base: Option<DocBase>,
    /// Short, user-facing notes about parts that couldn't load.
    pub notices: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VersionsSource {
    GithubReleases,
    Thunderstore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Source,
    Issues,
    Releases,
    Discussions,
    Homepage,
    Thunderstore,
    Website,
    Index,
    Download,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageLink {
    pub kind: LinkKind,
    pub label: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RepoStats {
    /// `owner/repo`.
    pub repo: String,
    pub stars: u64,
    pub forks: u64,
    pub open_issues: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub archived: bool,
    /// Unix seconds of the last push.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pushed_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VersionEntry {
    pub version: String,
    /// Release name when it says more than the tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<u64>,
    /// Markdown release notes. May be empty.
    #[serde(default)]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default)]
    pub prerelease: bool,
}

/// A markdown document plus where its relative links point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Doc {
    pub markdown: String,
    /// Web page for the document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<DocBase>,
}

/// Bases for resolving relative paths in a markdown file from a GitHub repo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocBase {
    /// For images: `https://raw.githubusercontent.com/o/r/HEAD/`.
    pub raw: String,
    /// For links: `https://github.com/o/r/blob/HEAD/`.
    pub web: String,
}

impl DocBase {
    pub fn for_repo(owner: &str, repo: &str) -> Self {
        Self {
            raw: format!("https://raw.githubusercontent.com/{owner}/{repo}/HEAD/"),
            web: format!("https://github.com/{owner}/{repo}/blob/HEAD/"),
        }
    }
}

// ---------------------------------------------------------------------------
// GitHub API shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GhRepo {
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub stargazers_count: u64,
    #[serde(default)]
    pub forks_count: u64,
    #[serde(default)]
    pub open_issues_count: u64,
    #[serde(default)]
    pub license: Option<GhLicense>,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub has_issues: bool,
    #[serde(default)]
    pub has_discussions: bool,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub pushed_at: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GhLicense {
    #[serde(default)]
    pub spdx_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GhAsset {
    #[serde(default)]
    pub download_count: u64,
}

/// A release with its assets, for download counts.
#[derive(Debug, Clone, Deserialize)]
pub struct GhReleaseFull {
    #[serde(flatten)]
    pub release: GhRelease,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// `("Owner", "Name")` from a `ts:Owner-Name` id.
pub fn thunderstore_parts(id: &str) -> Option<(&str, &str)> {
    let full = id.strip_prefix("ts:")?;
    let (owner, name) = full.split_once('-')?;
    let ok = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.')
    };
    (ok(owner) && ok(name)).then_some((owner, name))
}

pub fn thunderstore_page(owner: &str, name: &str) -> String {
    format!("https://thunderstore.io/c/balatro/p/{owner}/{name}/")
}

fn is_https(url: &str) -> bool {
    let u = url.trim();
    u.len() > 8 && u[..8].eq_ignore_ascii_case("https://") && !u.contains(char::is_whitespace)
}

fn is_github(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("https://github.com/") || lower.starts_with("https://www.github.com/")
}

/// The store page's link list, without the parts that need GitHub's API.
/// `bmi_repo` is `owner/repo` of the mod index, for the index page link.
pub fn base_links(entry: &ModEntry, bmi_repo: &str) -> Vec<PageLink> {
    let mut out: Vec<PageLink> = Vec::new();
    let mut push = |kind: LinkKind, label: &str, url: String| {
        if is_https(&url) && !out.iter().any(|l| l.url.eq_ignore_ascii_case(&url)) {
            out.push(PageLink {
                kind,
                label: label.to_string(),
                url,
            });
        }
    };

    if let Some((owner, repo)) = repo_for_entry(entry) {
        push(
            LinkKind::Source,
            "Source code",
            format!("https://github.com/{owner}/{repo}"),
        );
    }

    if entry.source == Source::Thunderstore
        && let Some((owner, name)) = thunderstore_parts(&entry.id)
    {
        let page = thunderstore_page(owner, name);
        if let Some(repo) = entry.repo.as_deref()
            && !is_github(repo)
            && !repo.eq_ignore_ascii_case(&page)
            && !repo.to_ascii_lowercase().contains("thunderstore.io/")
        {
            push(LinkKind::Website, "Website", repo.trim().to_string());
        }
        push(LinkKind::Thunderstore, "Thunderstore", page);
    } else if let Some(repo) = entry.repo.as_deref()
        && !is_github(repo)
    {
        push(LinkKind::Website, "Website", repo.trim().to_string());
    }

    if entry.source == Source::Bmi
        && let Some(dir) = entry.id.strip_prefix("bmi:")
        && !bmi_repo.trim().is_empty()
        && !dir.contains(['/', '\\', '?', '#'])
    {
        push(
            LinkKind::Index,
            "Mod index entry",
            format!(
                "https://github.com/{}/tree/main/mods/{}",
                bmi_repo.trim(),
                dir.replace(' ', "%20")
            ),
        );
    }

    push(
        LinkKind::Download,
        "Direct download",
        entry.download_url.trim().to_string(),
    );
    out
}

/// Links that only the repo info can tell us about.
pub fn repo_links(repo: &GhRepo, releases: bool) -> Vec<PageLink> {
    let Some(base) = repo
        .html_url
        .as_deref()
        .filter(|u| is_github(u))
        .map(|u| u.trim_end_matches('/').to_string())
    else {
        return vec![];
    };
    let mut out = Vec::new();
    if repo.has_issues && !repo.archived {
        out.push(PageLink {
            kind: LinkKind::Issues,
            label: "Report a bug".into(),
            url: format!("{base}/issues"),
        });
    }
    if releases {
        out.push(PageLink {
            kind: LinkKind::Releases,
            label: "Releases".into(),
            url: format!("{base}/releases"),
        });
    }
    if repo.has_discussions {
        out.push(PageLink {
            kind: LinkKind::Discussions,
            label: "Discussions".into(),
            url: format!("{base}/discussions"),
        });
    }
    if let Some(home) = repo.homepage.as_deref().map(str::trim)
        && is_https(home)
        && !is_github(home)
    {
        out.push(PageLink {
            kind: LinkKind::Homepage,
            label: "Homepage".into(),
            url: home.to_string(),
        });
    }
    out
}

pub fn stats_from_repo(repo: &GhRepo) -> RepoStats {
    let license = repo.license.as_ref().and_then(|l| {
        l.spdx_id
            .as_deref()
            .filter(|s| !s.is_empty() && *s != "NOASSERTION")
            .or(l.name.as_deref().filter(|s| !s.is_empty() && *s != "Other"))
            .map(str::to_string)
    });
    RepoStats {
        repo: repo.full_name.clone(),
        stars: repo.stargazers_count,
        forks: repo.forks_count,
        open_issues: repo.open_issues_count,
        license,
        topics: repo.topics.iter().take(12).cloned().collect(),
        archived: repo.archived,
        pushed_at: repo.pushed_at.as_deref().and_then(parse_date),
        created_at: repo.created_at.as_deref().and_then(parse_date),
    }
}

/// GitHub releases as version history entries, newest first, drafts dropped.
pub fn versions_from_releases(releases: &[GhReleaseFull]) -> Vec<VersionEntry> {
    let mut kept: Vec<&GhReleaseFull> = releases.iter().filter(|r| !r.release.draft).collect();
    kept.sort_by(|a, b| cmp_release_newest(&a.release, &b.release));
    kept.into_iter()
        .map(|r| {
            let rel = &r.release;
            let tag = rel.tag_name.trim();
            let name = rel.name.as_deref().map(str::trim).filter(|s| !s.is_empty());
            let version = if tag.is_empty() {
                name.unwrap_or("release").to_string()
            } else {
                tag.to_string()
            };
            let title = name
                .filter(|n| !n.eq_ignore_ascii_case(&version))
                .map(str::to_string);
            let downloads = (!r.assets.is_empty())
                .then(|| r.assets.iter().map(|a| a.download_count).sum::<u64>());
            VersionEntry {
                version,
                title,
                published_at: rel.published_at.as_deref().and_then(parse_date),
                downloads,
                body: clean_body(rel.body.as_deref().unwrap_or("")),
                url: rel.html_url.clone().filter(|u| !u.is_empty()),
                prerelease: rel.prerelease,
            }
        })
        .collect()
}

/// Thunderstore history as version entries. When the mod also has GitHub
/// releases, their notes are attached to the matching versions.
pub fn versions_from_thunderstore(
    owner: &str,
    name: &str,
    history: &[TsVersionInfo],
    releases: &[VersionEntry],
) -> Vec<VersionEntry> {
    history
        .iter()
        .map(|h| {
            let gh = releases
                .iter()
                .find(|r| versions_match(&h.version, &r.version));
            VersionEntry {
                version: h.version.clone(),
                title: gh.and_then(|r| r.title.clone()),
                published_at: h.published_at,
                downloads: Some(h.downloads),
                body: gh.map(|r| r.body.clone()).unwrap_or_default(),
                url: Some(format!(
                    "https://thunderstore.io/c/balatro/p/{owner}/{name}/v/{}/",
                    h.version
                )),
                prerelease: false,
            }
        })
        .collect()
}

/// Trim a fetched markdown file and cap its size on a char boundary.
pub fn clip_doc(text: &str) -> Option<String> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text).trim();
    if t.is_empty() {
        return None;
    }
    if t.len() <= DOC_LIMIT {
        return Some(t.to_string());
    }
    let mut end = DOC_LIMIT;
    while !t.is_char_boundary(end) {
        end -= 1;
    }
    let cut = &t[..end];
    let cut = cut.rfind('\n').map_or(cut, |i| &cut[..i]);
    Some(format!("{}\n\n…", cut.trim_end()))
}

/// Rough check that two markdown texts are the same document, so the page
/// doesn't offer the README twice.
pub fn same_doc(a: &str, b: &str) -> bool {
    fn squash(s: &str) -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .take(4000)
            .collect()
    }
    let (a, b) = (squash(a), squash(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a == b || (a.len() > 200 && b.starts_with(&a)) || (b.len() > 200 && a.starts_with(&b))
}

// ---------------------------------------------------------------------------
// Network
// ---------------------------------------------------------------------------

/// GET a text file. `Ok(None)` on 404.
async fn text_opt(client: &reqwest::Client, url: &str) -> Result<Option<String>> {
    let resp = client
        .get(url)
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|_| Error::msg("couldn't reach the server"))?;
    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !resp.status().is_success() {
        return Err(Error::msg(format!("http {}", resp.status().as_u16())));
    }
    Ok(Some(
        resp.text().await.map_err(|_| Error::msg("bad response"))?,
    ))
}

/// First of `names` that exists in the repo root, as a [`Doc`].
async fn repo_doc(
    client: &reqwest::Client,
    owner: &str,
    repo: &str,
    names: &[&str],
) -> Result<Option<Doc>> {
    let base = DocBase::for_repo(owner, repo);
    for name in names {
        let url = format!("{}{name}", base.raw);
        if let Some(text) = text_opt(client, &url).await? {
            return Ok(clip_doc(&text).map(|markdown| Doc {
                markdown,
                url: Some(format!("{}{name}", base.web)),
                base: Some(base.clone()),
            }));
        }
    }
    Ok(None)
}

async fn thunderstore_changelog(
    client: &reqwest::Client,
    owner: &str,
    name: &str,
    version: &str,
) -> Result<Option<Doc>> {
    if version.is_empty() || version.contains(['/', '\\', '?', '#']) || version.contains("..") {
        return Ok(None);
    }
    #[derive(Deserialize)]
    struct Md {
        markdown: Option<String>,
    }
    let url = format!(
        "https://thunderstore.io/api/experimental/package/{owner}/{name}/{version}/changelog/"
    );
    let Some(text) = text_opt(client, &url).await? else {
        return Ok(None);
    };
    let md: Md = serde_json::from_str(&text).map_err(|_| Error::msg("bad response"))?;
    Ok(md
        .markdown
        .as_deref()
        .and_then(clip_doc)
        .map(|markdown| Doc {
            markdown,
            url: Some(format!("{}changelog/", thunderstore_page(owner, name))),
            base: None,
        }))
}

fn rate_limited(e: &Error) -> bool {
    e.to_string().contains("rate limit")
}

/// Load the store page extras for `entry`.
///
/// `ts_history` is the cached Thunderstore version list for this entry.
/// `description` is the description already shown, so the README is only
/// returned when it's a different document.
pub async fn fetch_mod_page(
    client: &reqwest::Client,
    entry: &ModEntry,
    bmi_repo: &str,
    ts_history: Option<&[TsVersionInfo]>,
    description: Option<&str>,
) -> ModPage {
    let mut page = ModPage {
        links: base_links(entry, bmi_repo),
        ..Default::default()
    };
    let gh = repo_for_entry(entry);
    let ts = (entry.source == Source::Thunderstore)
        .then(|| thunderstore_parts(&entry.id))
        .flatten();
    // Github and url mods show the repo README as their description.
    let description_is_readme = matches!(entry.source, Source::Github | Source::Url);

    let repo_fut = async {
        match &gh {
            Some((o, r)) => Some(
                github_json::<GhRepo>(client, &format!("https://api.github.com/repos/{o}/{r}"))
                    .await,
            ),
            None => None,
        }
    };
    let releases_fut = async {
        match &gh {
            Some((o, r)) => Some(
                github_json::<Vec<GhReleaseFull>>(
                    client,
                    &format!(
                        "https://api.github.com/repos/{o}/{r}/releases?per_page={RELEASES_PER_PAGE}"
                    ),
                )
                .await,
            ),
            None => None,
        }
    };
    let ts_changelog_fut = async {
        match ts {
            Some((o, n)) => Some(thunderstore_changelog(client, o, n, &entry.version).await),
            None => None,
        }
    };
    let readme_fut = async {
        match &gh {
            Some((o, r)) if !description_is_readme => {
                Some(repo_doc(client, o, r, README_FILES).await)
            }
            _ => None,
        }
    };

    let (repo_res, releases_res, ts_cl_res, readme_res) =
        tokio::join!(repo_fut, releases_fut, ts_changelog_fut, readme_fut);

    let mut gh_limited = false;

    // Repo stats and links.
    let mut repo_found = false;
    match repo_res {
        Some(Ok(Some(repo))) => {
            repo_found = true;
            page.stats = Some(stats_from_repo(&repo));
            let has_releases =
                matches!(&releases_res, Some(Ok(Some(r))) if r.iter().any(|x| !x.release.draft));
            let extra = repo_links(&repo, has_releases);
            // Keep "Source code" first, then the repo's own links.
            let at = page
                .links
                .iter()
                .position(|l| l.kind == LinkKind::Source)
                .map_or(0, |i| i + 1);
            for (i, l) in extra.into_iter().enumerate() {
                page.links.insert(at + i, l);
            }
        }
        Some(Ok(None)) => {}
        Some(Err(e)) => gh_limited |= rate_limited(&e),
        None => {}
    }

    // Versions.
    let gh_versions = match releases_res {
        Some(Ok(Some(list))) => versions_from_releases(&list),
        Some(Err(e)) => {
            gh_limited |= rate_limited(&e);
            vec![]
        }
        _ => vec![],
    };
    if let (Some((o, n)), Some(h)) = (ts, ts_history.filter(|h| !h.is_empty())) {
        page.versions = versions_from_thunderstore(o, n, h, &gh_versions);
        page.versions_source = Some(VersionsSource::Thunderstore);
        page.versions_url = Some(format!("{}versions/", thunderstore_page(o, n)));
    } else if !gh_versions.is_empty() {
        page.versions = gh_versions;
        page.versions_source = Some(VersionsSource::GithubReleases);
        page.versions_url = gh
            .as_ref()
            .map(|(o, r)| format!("https://github.com/{o}/{r}/releases"));
    } else if let Some((o, n)) = ts {
        page.versions_url = Some(format!("{}versions/", thunderstore_page(o, n)));
    }

    // Changelog: Thunderstore's own, then a file in the repo.
    match ts_cl_res {
        Some(Ok(Some(doc))) => page.changelog = Some(doc),
        Some(Err(_)) => page
            .notices
            .push("Couldn't load the changelog from Thunderstore.".into()),
        _ => {}
    }
    if page.changelog.is_none()
        && let Some((o, r)) = &gh
        && (repo_found || !gh_limited)
    {
        // Raw files don't count against the API limit.
        if let Ok(Some(doc)) = repo_doc(client, o, r, CHANGELOG_FILES).await {
            page.changelog = Some(doc);
        }
    }

    // README.
    if let Some(Ok(Some(doc))) = readme_res
        && !description.is_some_and(|d| same_doc(d, &doc.markdown))
    {
        page.readme = Some(doc);
    }
    if description_is_readme && let Some((o, r)) = &gh {
        page.description_base = Some(DocBase::for_repo(o, r));
    }

    if gh_limited {
        page.notices.push(
            "GitHub's hourly limit was hit, so stars and release notes are missing. Try again later."
                .into(),
        );
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, source: Source) -> ModEntry {
        ModEntry {
            id: id.into(),
            source,
            title: "T".into(),
            version: "1.0.0".into(),
            download_url: "https://github.com/Own/Repo/archive/refs/tags/v1.0.0.zip".into(),
            repo: Some("https://github.com/Own/Repo".into()),
            ..Default::default()
        }
    }

    #[test]
    fn thunderstore_parts_checks_shape() {
        assert_eq!(
            thunderstore_parts("ts:Bob-Cool_Mod"),
            Some(("Bob", "Cool_Mod"))
        );
        assert_eq!(thunderstore_parts("bmi:Bob@Mod"), None);
        assert_eq!(thunderstore_parts("ts:Bob"), None);
        assert_eq!(thunderstore_parts("ts:Bob-../x"), None);
    }

    #[test]
    fn bmi_links_have_source_index_and_download() {
        let links = base_links(
            &entry("bmi:Own@Repo", Source::Bmi),
            "skyline69/balatro-mod-index",
        );
        let kinds: Vec<_> = links.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![LinkKind::Source, LinkKind::Index, LinkKind::Download]
        );
        assert_eq!(links[0].url, "https://github.com/Own/Repo");
        assert_eq!(
            links[1].url,
            "https://github.com/skyline69/balatro-mod-index/tree/main/mods/Own@Repo"
        );
    }

    #[test]
    fn thunderstore_links_keep_website_and_page() {
        let mut e = entry("ts:Bob-Cool_Mod", Source::Thunderstore);
        e.repo = Some("https://bob.example/mod".into());
        e.download_url = "https://thunderstore.io/package/download/Bob/Cool_Mod/1.0.0/".into();
        let links = base_links(&e, "x/y");
        let kinds: Vec<_> = links.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                LinkKind::Website,
                LinkKind::Thunderstore,
                LinkKind::Download
            ]
        );
        assert_eq!(
            links[1].url,
            "https://thunderstore.io/c/balatro/p/Bob/Cool_Mod/"
        );
    }

    #[test]
    fn links_skip_non_https_and_duplicates() {
        let mut e = entry("url:x", Source::Url);
        e.repo = Some("http://insecure.example".into());
        e.download_url = "javascript:alert(1)".into();
        let links = base_links(&e, "");
        assert!(links.is_empty());
    }

    #[test]
    fn repo_links_respect_flags() {
        let repo = GhRepo {
            html_url: Some("https://github.com/Own/Repo".into()),
            has_issues: true,
            has_discussions: true,
            homepage: Some("https://own.dev".into()),
            ..Default::default()
        };
        let kinds: Vec<_> = repo_links(&repo, true).iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                LinkKind::Issues,
                LinkKind::Releases,
                LinkKind::Discussions,
                LinkKind::Homepage
            ]
        );
        let archived = GhRepo {
            archived: true,
            ..repo
        };
        assert!(
            !repo_links(&archived, false)
                .iter()
                .any(|l| l.kind == LinkKind::Issues)
        );
    }

    #[test]
    fn stats_pick_spdx_and_skip_noassertion() {
        let mut repo: GhRepo = serde_json::from_str(
            r#"{"full_name":"Own/Repo","stargazers_count":42,"forks_count":3,
                "open_issues_count":5,"license":{"spdx_id":"MIT","name":"MIT License"},
                "topics":["balatro"],"pushed_at":"2026-01-02T03:04:05Z"}"#,
        )
        .unwrap();
        let s = stats_from_repo(&repo);
        assert_eq!(s.stars, 42);
        assert_eq!(s.license.as_deref(), Some("MIT"));
        assert!(s.pushed_at.is_some());
        repo.license = Some(GhLicense {
            spdx_id: Some("NOASSERTION".into()),
            name: Some("Other".into()),
        });
        assert_eq!(stats_from_repo(&repo).license, None);
    }

    #[test]
    fn releases_become_versions_newest_first_with_downloads() {
        let list: Vec<GhReleaseFull> = serde_json::from_str(
            r#"[
              {"tag_name":"v1.0.0","name":"v1.0.0","body":"first","published_at":"2026-01-01T00:00:00Z",
               "html_url":"https://github.com/o/r/releases/tag/v1.0.0","assets":[{"download_count":5},{"download_count":7}]},
              {"tag_name":"v1.1.0","name":"Big update","body":"second","published_at":"2026-02-01T00:00:00Z","prerelease":true},
              {"tag_name":"v2.0.0","draft":true}
            ]"#,
        )
        .unwrap();
        let v = versions_from_releases(&list);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].version, "v1.1.0");
        assert_eq!(v[0].title.as_deref(), Some("Big update"));
        assert!(v[0].prerelease);
        assert_eq!(v[0].downloads, None);
        assert_eq!(v[1].title, None);
        assert_eq!(v[1].downloads, Some(12));
        assert_eq!(v[1].body, "first");
    }

    #[test]
    fn thunderstore_versions_borrow_github_notes() {
        let history = vec![
            TsVersionInfo {
                version: "1.1.0".into(),
                published_at: Some(10),
                downloads: 3,
            },
            TsVersionInfo {
                version: "1.0.0".into(),
                published_at: Some(5),
                downloads: 9,
            },
        ];
        let gh = vec![VersionEntry {
            version: "v1.0.0".into(),
            body: "notes".into(),
            ..Default::default()
        }];
        let v = versions_from_thunderstore("Bob", "Mod", &history, &gh);
        assert_eq!(v[0].body, "");
        assert_eq!(v[1].body, "notes");
        assert_eq!(v[1].downloads, Some(9));
        assert_eq!(
            v[0].url.as_deref(),
            Some("https://thunderstore.io/c/balatro/p/Bob/Mod/v/1.1.0/")
        );
    }

    #[test]
    fn clip_doc_trims_and_caps() {
        assert_eq!(clip_doc("  \n "), None);
        assert_eq!(clip_doc("\u{feff}# Hi\n").as_deref(), Some("# Hi"));
        let big = "line é\n".repeat(DOC_LIMIT / 4);
        let out = clip_doc(&big).unwrap();
        assert!(out.len() <= DOC_LIMIT + 8);
        assert!(out.ends_with('…'));
    }

    #[test]
    fn same_doc_ignores_formatting() {
        assert!(same_doc(
            "# Cool Mod\n\nDoes things.",
            "Cool mod — does things!"
        ));
        assert!(!same_doc("# Cool Mod", "# Other Mod"));
        assert!(!same_doc("", "x"));
    }
}
