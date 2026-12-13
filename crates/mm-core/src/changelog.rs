//! What's new for one mod: GitHub release notes, or commits when the mod is
//! tracked by branch. Pure helpers are unit-tested; [`fetch_changelog`] is the
//! only part that talks to api.github.com.

use std::cmp::Ordering;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::github::{DownloadKind, classify_download, parse_repo};
use crate::index::parse_date;
use crate::model::ModEntry;
use crate::{Error, Result};

/// How many release notes to show when we can't line the installed version up
/// with a tag. The user still sees recent notes.
const RELEASE_FALLBACK_CAP: usize = 8;
/// How many commits to show when the installed sha isn't in the page we got.
const COMMIT_FALLBACK_CAP: usize = 12;
/// Release and commit bodies are markdown. Cap them so the panel stays light.
const BODY_LIMIT: usize = 4000;

/// A mod's recent changes, ready for the what's-new panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ModChangelog {
    /// `owner/repo`.
    pub repo: String,
    pub source: ChangelogSource,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    /// Compare, releases, or commits page on github.com (not the API).
    pub url: Option<String>,
    pub notes: Vec<ChangeNote>,
}

/// Where the notes came from. Serializes as `release_notes` or `commits`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangelogSource {
    ReleaseNotes,
    Commits,
}

/// One release or one commit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub struct ChangeNote {
    /// Tag, release name, or the first line of a commit message.
    pub title: String,
    /// Markdown. May be empty; the title is still shown.
    pub body: String,
    /// Unix seconds.
    pub published_at: Option<i64>,
    pub url: Option<String>,
    /// Tag, or a short commit sha.
    pub version: Option<String>,
}

/// One GitHub release, as returned by `GET /repos/{owner}/{repo}/releases`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GhRelease {
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub prerelease: bool,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
}

/// One GitHub commit, as returned by `GET /repos/{owner}/{repo}/commits`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GhCommit {
    #[serde(default)]
    pub sha: String,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub commit: GhCommitInfo,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GhCommitInfo {
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub committer: Option<GhCommitter>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GhCommitter {
    #[serde(default)]
    pub date: Option<String>,
}

/// `true` when `latest` is a newer version than `installed`.
///
/// Strips a leading `v`, compares dotted numbers, and treats a prerelease as
/// older than the same version without one (`1.0.0-beta` < `1.0.0`).
/// Equal versions return `false`. Empty or non-numeric strings are not newer.
pub fn version_is_newer(installed: &str, latest: &str) -> bool {
    let installed = normalize_version(installed);
    let latest = normalize_version(latest);
    if installed.is_empty() || latest.is_empty() {
        return false;
    }
    match (parse_ver(&installed), parse_ver(&latest)) {
        (Some(a), Some(b)) => cmp_ver(&a, &b) == Ordering::Less,
        _ => false,
    }
}

/// `owner` and `repo` from the entry's project page, or its download link.
pub fn repo_for_entry(entry: &ModEntry) -> Option<(String, String)> {
    entry
        .repo
        .as_deref()
        .and_then(parse_repo)
        .or_else(|| parse_repo(&entry.download_url))
}

/// Branch archives are pinned to a commit, not a release tag.
pub fn prefers_commits(entry: &ModEntry) -> bool {
    matches!(
        classify_download(&entry.download_url),
        DownloadKind::Branch { .. }
    )
}

/// Release notes strictly newer than `installed`, newest first.
///
/// Drafts are always dropped. Prereleases are kept. When `installed` is
/// missing or doesn't match any published tag, the newest
/// [`RELEASE_FALLBACK_CAP`] notes are returned so the panel isn't blank.
pub fn notes_from_releases(installed: Option<&str>, releases: &[GhRelease]) -> Vec<ChangeNote> {
    let mut kept: Vec<&GhRelease> = releases.iter().filter(|r| !r.draft).collect();
    kept.sort_by(|a, b| cmp_release_newest(a, b));
    select_releases(installed, &kept)
        .into_iter()
        .map(note_from_release)
        .collect()
}

/// Commits newer than `installed_sha` when that sha is in the list.
///
/// `commits` is newest first, the order GitHub returns. A hex prefix of 7 or
/// more characters selects the commits above the matching one (the match
/// itself is not included). Anything else returns the first
/// [`COMMIT_FALLBACK_CAP`] commits. The title is the first message line.
pub fn notes_from_commits(installed_sha: Option<&str>, commits: &[GhCommit]) -> Vec<ChangeNote> {
    let end = match sha_prefix(installed_sha) {
        Some(prefix) => commits
            .iter()
            .position(|c| commit_matches(&c.sha, prefix))
            .unwrap_or(commits.len().min(COMMIT_FALLBACK_CAP)),
        None => commits.len().min(COMMIT_FALLBACK_CAP),
    };
    commits.iter().take(end).map(note_from_commit).collect()
}

/// Load what's new for `entry`. Release notes when the download is a tag or a
/// release asset; commits when it's a branch zip. An empty release list, a
/// list whose bodies are all blank, or a 404 falls back to commits.
pub async fn fetch_changelog(
    client: &reqwest::Client,
    entry: &ModEntry,
    installed_version: Option<&str>,
) -> Result<ModChangelog> {
    let Some((owner, repo)) = repo_for_entry(entry) else {
        return Err(Error::msg(
            "this mod doesn't have a github page to read changes from",
        ));
    };
    let installed = installed_version
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let slug = format!("{owner}/{repo}");
    let branch = match classify_download(&entry.download_url) {
        DownloadKind::Branch { branch, .. } => Some(branch),
        _ => None,
    };

    if prefers_commits(entry) {
        return commits_changelog(
            client,
            entry,
            &owner,
            &repo,
            slug,
            branch.as_deref(),
            installed,
        )
        .await;
    }

    let releases_url = format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=15");
    match github_json::<Vec<GhRelease>>(client, &releases_url).await? {
        Some(releases) if releases_worth_showing(&releases) => {
            let notes = notes_from_releases(installed, &releases);
            let page = format!("https://github.com/{owner}/{repo}/releases");
            Ok(pack(
                entry,
                slug,
                ChangelogSource::ReleaseNotes,
                installed,
                notes,
                page,
            ))
        }
        // 404, an empty list, or releases with nothing written in them.
        _ => {
            commits_changelog(client, entry, &owner, &repo, slug, None, installed).await
        }
    }
}

async fn commits_changelog(
    client: &reqwest::Client,
    entry: &ModEntry,
    owner: &str,
    repo: &str,
    slug: String,
    branch: Option<&str>,
    installed: Option<&str>,
) -> Result<ModChangelog> {
    let url = commits_api(owner, repo, branch);
    let page = format!("https://github.com/{owner}/{repo}/commits");
    let commits = github_json::<Vec<GhCommit>>(client, &url)
        .await?
        .ok_or_else(|| Error::msg("couldn't find that mod's changes on github."))?;
    // notes_from_commits keeps a 7+ hex sha and ignores tags.
    let notes = notes_from_commits(installed, &commits);
    Ok(pack(
        entry,
        slug,
        ChangelogSource::Commits,
        installed,
        notes,
        page,
    ))
}

fn pack(
    entry: &ModEntry,
    slug: String,
    source: ChangelogSource,
    installed: Option<&str>,
    notes: Vec<ChangeNote>,
    url: String,
) -> ModChangelog {
    let latest_version = notes
        .iter()
        .find_map(|n| n.version.clone().filter(|v| !v.is_empty()))
        .or_else(|| {
            let v = entry.version.trim();
            (!v.is_empty()).then(|| v.to_string())
        });
    ModChangelog {
        repo: slug,
        source,
        installed_version: installed.map(str::to_string),
        latest_version,
        url: Some(url),
        notes,
    }
}

/// True when at least one published release has something to read.
/// Drafts never count. A list of empty bodies falls back to commits.
fn releases_worth_showing(releases: &[GhRelease]) -> bool {
    releases
        .iter()
        .any(|r| !r.draft && !clean_body(r.body.as_deref().unwrap_or("")).is_empty())
}

fn commits_api(owner: &str, repo: &str, branch: Option<&str>) -> String {
    match branch.map(str::trim).filter(|b| !b.is_empty()) {
        Some(branch) => format!(
            "https://api.github.com/repos/{owner}/{repo}/commits?sha={}&per_page=20",
            url_encode(branch)
        ),
        None => format!("https://api.github.com/repos/{owner}/{repo}/commits?per_page=20"),
    }
}

fn url_encode(s: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(HEX[(b >> 4) as usize] as char);
                out.push(HEX[(b & 0x0f) as usize] as char);
            }
        }
    }
    out
}

/// `Ok(None)` is a 404, which callers turn into the commits fallback.
pub(crate) async fn github_json<T: DeserializeOwned>(
    client: &reqwest::Client,
    url: &str,
) -> Result<Option<T>> {
    let resp = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|_| Error::msg("couldn't reach github to read changes. check your connection."))?;
    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if status == reqwest::StatusCode::FORBIDDEN || status == reqwest::StatusCode::TOO_MANY_REQUESTS
    {
        return Err(Error::msg("github rate limit hit. try again in a bit."));
    }
    if !status.is_success() {
        return Err(Error::msg(format!(
            "couldn't read changes from github (http {}).",
            status.as_u16()
        )));
    }
    resp.json()
        .await
        .map(Some)
        .map_err(|_| Error::msg("github sent changes we couldn't read."))
}

fn select_releases<'a>(
    installed: Option<&str>,
    kept: &[&'a GhRelease],
) -> Vec<&'a GhRelease> {
    let Some(inst) = installed.map(str::trim).filter(|s| !s.is_empty()) else {
        return kept.iter().copied().take(RELEASE_FALLBACK_CAP).collect();
    };
    let Some(idx) = kept
        .iter()
        .position(|r| versions_match(inst, &r.tag_name))
    else {
        return kept.iter().copied().take(RELEASE_FALLBACK_CAP).collect();
    };
    if parse_ver(inst).is_some() {
        // Version order, not list position: a tag published out of order still
        // counts when its number is actually newer.
        kept.iter()
            .copied()
            .filter(|r| version_is_newer(inst, &r.tag_name))
            .collect()
    } else {
        // "Nightly" / "Mod" style tags have no numbers. Newer means above the
        // matching tag in the newest-first list.
        kept.iter().copied().take(idx).collect()
    }
}

pub(crate) fn cmp_release_newest(a: &GhRelease, b: &GhRelease) -> Ordering {
    let da = a.published_at.as_deref().and_then(parse_date);
    let db = b.published_at.as_deref().and_then(parse_date);
    match (da, db) {
        (Some(a_date), Some(b_date)) => b_date.cmp(&a_date),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
    .then_with(|| {
        if version_is_newer(&a.tag_name, &b.tag_name) {
            Ordering::Greater
        } else if version_is_newer(&b.tag_name, &a.tag_name) {
            Ordering::Less
        } else {
            Ordering::Equal
        }
    })
}

fn note_from_release(r: &GhRelease) -> ChangeNote {
    let tag = r.tag_name.trim();
    let name = r.name.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let title = match name {
        Some(n) if !tag.is_empty() && !n.eq_ignore_ascii_case(tag) => n.to_string(),
        _ if !tag.is_empty() => tag.to_string(),
        _ => name.unwrap_or("release").to_string(),
    };
    ChangeNote {
        title,
        body: clean_body(r.body.as_deref().unwrap_or("")),
        published_at: r.published_at.as_deref().and_then(parse_date),
        url: r.html_url.clone().filter(|u| !u.is_empty()),
        version: (!tag.is_empty()).then(|| tag.to_string()),
    }
}

fn note_from_commit(c: &GhCommit) -> ChangeNote {
    let (title, body) = split_message(&c.commit.message);
    let short: String = c.sha.chars().take(7).collect();
    ChangeNote {
        title,
        body: clean_body(&body),
        published_at: c
            .commit
            .committer
            .as_ref()
            .and_then(|p| p.date.as_deref())
            .and_then(parse_date),
        url: c.html_url.clone().filter(|u| !u.is_empty()),
        version: (!short.is_empty()).then_some(short),
    }
}

fn split_message(message: &str) -> (String, String) {
    let message = message.replace("\r\n", "\n").replace('\r', "\n");
    let message = message.trim();
    if message.is_empty() {
        return ("commit".into(), String::new());
    }
    match message.split_once('\n') {
        Some((title, rest)) => {
            let title = title.trim();
            let title = if title.is_empty() {
                "commit".to_string()
            } else {
                title.to_string()
            };
            (title, rest.trim().to_string())
        }
        None => (message.to_string(), String::new()),
    }
}

pub(crate) fn clean_body(body: &str) -> String {
    let stripped = strip_html_comments(body);
    let trimmed = stripped.trim();
    if trimmed.chars().count() <= BODY_LIMIT {
        return trimmed.to_string();
    }
    let mut cut: String = trimmed.chars().take(BODY_LIMIT).collect();
    if let Some(i) = cut.rfind('\n')
        && cut.len() - i <= 240
    {
        cut.truncate(i);
    }
    let mut out = cut.trim_end().to_string();
    out.push_str("\n\n…");
    out
}

fn strip_html_comments(input: &str) -> String {
    if !input.contains("<!--") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 4..];
        if let Some(end) = after.find("-->") {
            rest = &after[end + 3..];
        } else {
            out.push_str(&rest[start..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

fn sha_prefix(installed: Option<&str>) -> Option<&str> {
    let s = installed?.trim();
    if s.len() >= 7 && s.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(s)
    } else {
        None
    }
}

fn commit_matches(sha: &str, prefix: &str) -> bool {
    let sha = sha.trim();
    let prefix = prefix.trim();
    if prefix.len() < 7 || sha.len() < 7 {
        return false;
    }
    if !prefix.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    let sha = sha.to_ascii_lowercase();
    let prefix = prefix.to_ascii_lowercase();
    sha.starts_with(&prefix) || prefix.starts_with(&sha)
}

pub(crate) fn versions_match(installed: &str, tag: &str) -> bool {
    let installed = normalize_version(installed);
    let tag = normalize_version(tag);
    if installed.is_empty() || tag.is_empty() {
        return false;
    }
    match (parse_ver(&installed), parse_ver(&tag)) {
        (Some(a), Some(b)) => cmp_ver(&a, &b) == Ordering::Equal,
        _ => installed.eq_ignore_ascii_case(&tag),
    }
}

fn normalize_version(s: &str) -> String {
    s.trim().trim_start_matches(['v', 'V']).trim().to_string()
}

struct Ver {
    nums: Vec<u64>,
    pre: Option<String>,
}

fn parse_ver(s: &str) -> Option<Ver> {
    let s = normalize_version(s);
    if s.is_empty() {
        return None;
    }
    let s = s.split_once('+').map(|(core, _)| core).unwrap_or(&s);
    let (core, pre) = match s.find('-') {
        Some(i) => (&s[..i], Some(s[i + 1..].to_string())),
        None => (s, None),
    };
    if core.is_empty() {
        return None;
    }
    let mut nums = Vec::new();
    for part in core.split('.') {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        nums.push(part.parse::<u64>().ok()?);
    }
    if nums.is_empty() {
        return None;
    }
    Some(Ver { nums, pre })
}

fn cmp_ver(a: &Ver, b: &Ver) -> Ordering {
    let len = a.nums.len().max(b.nums.len());
    for i in 0..len {
        let av = a.nums.get(i).copied().unwrap_or(0);
        let bv = b.nums.get(i).copied().unwrap_or(0);
        if av != bv {
            return av.cmp(&bv);
        }
    }
    match (&a.pre, &b.pre) {
        (None, None) => Ordering::Equal,
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (Some(x), Some(y)) => cmp_pre(x, y),
    }
}

fn cmp_pre(a: &str, b: &str) -> Ordering {
    let ap: Vec<&str> = if a.is_empty() { vec![""] } else { a.split('.').collect() };
    let bp: Vec<&str> = if b.is_empty() { vec![""] } else { b.split('.').collect() };
    for (x, y) in ap.iter().zip(bp.iter()) {
        let c = cmp_pre_id(x, y);
        if c != Ordering::Equal {
            return c;
        }
    }
    ap.len().cmp(&bp.len())
}

fn cmp_pre_id(a: &str, b: &str) -> Ordering {
    match (parse_pre_num(a), parse_pre_num(b)) {
        (Some(x), Some(y)) => x.cmp(&y),
        // Numeric identifiers sort before text ones (1.0.0-1 < 1.0.0-alpha).
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

fn parse_pre_num(s: &str) -> Option<u64> {
    if s.is_empty() || (s.len() > 1 && s.starts_with('0')) {
        return None;
    }
    s.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Source;

    fn rel(tag: &str, body: &str, published: Option<&str>, draft: bool, pre: bool) -> GhRelease {
        GhRelease {
            tag_name: tag.into(),
            name: None,
            body: Some(body.into()),
            draft,
            prerelease: pre,
            published_at: published.map(str::to_string),
            html_url: Some(format!("https://github.com/o/r/releases/tag/{tag}")),
        }
    }

    fn commit(sha: &str, message: &str, date: Option<&str>) -> GhCommit {
        GhCommit {
            sha: sha.into(),
            html_url: Some(format!("https://github.com/o/r/commit/{sha}")),
            commit: GhCommitInfo {
                message: message.into(),
                committer: date.map(|d| GhCommitter {
                    date: Some(d.into()),
                }),
            },
        }
    }

    fn versions_of(notes: &[ChangeNote]) -> Vec<&str> {
        notes.iter().filter_map(|n| n.version.as_deref()).collect()
    }

    #[test]
    fn version_compare_cases() {
        let newer = [
            ("1.0.0", "1.0.1"),
            ("v1.2", "1.10"),
            ("1.9.0", "1.10.0"),
            ("1.0", "1.0.1"),
            ("V1.0", "v1.0.1"),
            ("1.0.0-beta", "1.0.0"),
            ("1.0.0-rc.1", "1.0.0"),
            ("1.0.0-alpha", "1.0.0-beta"),
            ("1.0.0-alpha", "1.0.0-alpha.1"),
            ("1.0.0-beta.2", "1.0.0-beta.10"),
            ("1.0.0-alpha.1", "1.0.0-alpha.beta"),
            ("1.0.0-rc.1", "1.0.0-rc.2"),
            ("1.9.9", "2.0.0-alpha"),
            ("1.2.3", "v1.2.4"),
        ];
        for (old, new) in newer {
            assert!(
                version_is_newer(old, new),
                "{old} should be older than {new}"
            );
            assert!(
                !version_is_newer(new, old),
                "{new} should not be older than {old}"
            );
        }
        let same = [
            ("1.0.0", "1.0.0"),
            ("v1.0.0", "1.0.0"),
            ("V1.2", "1.2.0"),
            ("v1.2.0", "1.2"),
            ("1.0.0+build.1", "1.0.0"),
            ("1.0.0+aaa", "1.0.0+bbb"),
            ("", ""),
            ("", "1.0.0"),
            ("1.0.0", ""),
            ("   ", "v"),
            ("  v1.2.3  ", "1.2.3"),
        ];
        for (a, b) in same {
            assert!(!version_is_newer(a, b), "{a} vs {b}");
            assert!(!version_is_newer(b, a), "{b} vs {a}");
        }
        // No dotted number: don't pretend one string is a newer release.
        assert!(!version_is_newer("nightly", "stable"));
        assert!(!version_is_newer("abc", "xyz"));
    }

    #[test]
    fn notes_from_releases_filters_sorts_and_skips_drafts() {
        let releases = vec![
            rel("1.0.0", "base", Some("2024-01-01T00:00:00Z"), false, false),
            rel("1.0.2", "two", Some("2024-03-01T00:00:00Z"), false, false),
            rel("1.0.1", "", Some("2024-02-01T00:00:00Z"), false, false),
            rel(
                "9.0.0",
                "draft notes",
                Some("2024-06-01T00:00:00Z"),
                true,
                false,
            ),
            rel(
                "1.1.0-beta",
                "beta",
                Some("2024-04-02T00:00:00Z"),
                false,
                true,
            ),
            rel("0.9.0", "old", Some("2023-12-01T00:00:00Z"), false, false),
        ];
        let notes = notes_from_releases(Some("v1.0.0"), &releases);
        assert_eq!(
            versions_of(&notes),
            vec!["1.1.0-beta", "1.0.2", "1.0.1"]
        );
        assert_eq!(notes[2].body, "");
        assert_eq!(notes[2].title, "1.0.1");
        assert!(notes.iter().all(|n| n.version.as_deref() != Some("9.0.0")));
        assert!(notes.iter().all(|n| n.version.as_deref() != Some("0.9.0")));
        let times: Vec<_> = notes.iter().map(|n| n.published_at).collect();
        assert!(times.windows(2).all(|w| w[0] >= w[1]));
        assert_eq!(notes[0].published_at, parse_date("2024-04-02T00:00:00Z"));
        assert_eq!(
            notes[0].url.as_deref(),
            Some("https://github.com/o/r/releases/tag/1.1.0-beta")
        );

        // Already on the newest published tag: nothing strictly newer.
        let only_older = [
            rel("1.0.0", "base", Some("2024-01-01T00:00:00Z"), false, false),
            rel("0.9.0", "old", Some("2023-12-01T00:00:00Z"), false, false),
        ];
        assert!(notes_from_releases(Some("1.0.0"), &only_older).is_empty());

        // Leading v and a missing patch still count as the same tag.
        let padded = [
            rel("1.2.0", "same", Some("2024-05-01T00:00:00Z"), false, false),
            rel("1.3.0", "newer", Some("2024-06-01T00:00:00Z"), false, false),
        ];
        assert_eq!(
            versions_of(&notes_from_releases(Some("v1.2"), &padded)),
            vec!["1.3.0"]
        );
    }

    #[test]
    fn notes_from_releases_caps_when_installed_is_unknown() {
        let releases: Vec<GhRelease> = (0..10)
            .map(|i| {
                rel(
                    &format!("1.0.{i}"),
                    "notes",
                    Some(&format!("2024-01-{:02}T00:00:00Z", i + 1)),
                    false,
                    false,
                )
            })
            .chain(std::iter::once(rel(
                "9.9.9",
                "draft",
                Some("2024-02-01T00:00:00Z"),
                true,
                false,
            )))
            .collect();

        for installed in [None, Some("not-a-tag"), Some("")] {
            let notes = notes_from_releases(installed, &releases);
            assert_eq!(notes.len(), 8, "{installed:?}");
            assert_eq!(notes[0].version.as_deref(), Some("1.0.9"));
            assert_eq!(notes[7].version.as_deref(), Some("1.0.2"));
            assert!(notes.iter().all(|n| n.version.as_deref() != Some("9.9.9")));
        }

        // A real match is not capped at 8: every strictly newer tag is kept.
        let notes = notes_from_releases(Some("1.0.0"), &releases);
        assert_eq!(notes.len(), 9);
        assert_eq!(notes[0].version.as_deref(), Some("1.0.9"));
        assert_eq!(notes[8].version.as_deref(), Some("1.0.1"));
    }

    #[test]
    fn notes_from_releases_slices_non_semver_tags() {
        let releases = [
            rel("Mod1", "a", Some("2024-01-01T00:00:00Z"), false, false),
            rel("Mod3", "c", Some("2024-03-01T00:00:00Z"), false, false),
            rel(
                "Mod4",
                "draft",
                Some("2024-04-01T00:00:00Z"),
                true,
                false,
            ),
            rel("Mod2", "b", Some("2024-02-01T00:00:00Z"), false, false),
        ];
        let notes = notes_from_releases(Some("mod1"), &releases);
        assert_eq!(versions_of(&notes), vec!["Mod3", "Mod2"]);
    }

    #[test]
    fn release_name_becomes_the_title_when_it_differs_from_the_tag() {
        let mut release = rel("v1.2.0", "hello", Some("2024-06-01T12:30:00Z"), false, false);
        release.name = Some("One point two".into());
        let notes = notes_from_releases(None, &[release]);
        assert_eq!(notes[0].title, "One point two");
        assert_eq!(notes[0].version.as_deref(), Some("v1.2.0"));
        assert_eq!(notes[0].body, "hello");
    }

    #[test]
    fn notes_from_commits_slices_after_sha_and_keeps_first_line_titles() {
        let commits = vec![
            commit(
                "aaa1111ccccccccccccccccccccccccccccccccc",
                "fix crash\r\n\r\nit was nil\r\n",
                Some("2024-05-03T00:00:00Z"),
            ),
            commit(
                "bbb2222ddddddddddddddddddddddddddddddddd",
                "tweak odds",
                Some("2024-05-02T00:00:00Z"),
            ),
            commit(
                "ccc3333eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
                "older",
                Some("2024-05-01T00:00:00Z"),
            ),
        ];
        let notes = notes_from_commits(Some("BBB2222"), &commits);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "fix crash");
        assert_eq!(notes[0].body, "it was nil");
        assert_eq!(notes[0].version.as_deref(), Some("aaa1111"));
        assert_eq!(notes[0].published_at, parse_date("2024-05-03T00:00:00Z"));
        assert_eq!(
            notes[0].url.as_deref(),
            Some(
                "https://github.com/o/r/commit/aaa1111ccccccccccccccccccccccccccccccccc"
            )
        );

        // The installed commit itself is not a "what's new" row.
        assert!(notes_from_commits(Some("aaa1111"), &commits).is_empty());

        // A full sha works as a prefix of itself.
        let full = "bbb2222ddddddddddddddddddddddddddddddddd";
        assert_eq!(
            notes_from_commits(Some(full), &commits)[0].title,
            "fix crash"
        );
    }

    #[test]
    fn notes_from_commits_caps_without_a_matching_sha() {
        let commits: Vec<GhCommit> = (0..15)
            .map(|i| {
                commit(
                    &format!("abc{:02}{:0>35}", i, i),
                    &format!("subject {i}\n\nbody {i}"),
                    None,
                )
            })
            .collect();
        let notes = notes_from_commits(None, &commits);
        assert_eq!(notes.len(), 12);
        assert_eq!(notes[0].title, "subject 0");
        assert_eq!(notes[0].body, "body 0");
        assert_eq!(notes[0].version.as_deref(), Some(&commits[0].sha[..7]));

        // Six hex digits is not a sha we track (branch heads are stored as 7).
        let short = notes_from_commits(Some("abc00"), &commits);
        assert_eq!(short.len(), 12);

        // Hex, but not in this page: still the newest 12, not the whole page.
        let missing = notes_from_commits(Some("deadbee"), &commits);
        assert_eq!(missing.len(), 12);

        // A version tag must not be treated as a sha.
        let tag = notes_from_commits(Some("v1.2.0"), &commits);
        assert_eq!(tag.len(), 12);

        let few = notes_from_commits(None, &commits[..3]);
        assert_eq!(few.len(), 3);
        assert_eq!(few[2].title, "subject 2");

        let empty = notes_from_commits(Some("aaaaaaa"), &[commit("", "", None)]);
        assert_eq!(empty.len(), 1);
        assert_eq!(empty[0].title, "commit");
        assert_eq!(empty[0].body, "");
    }

    #[test]
    fn strips_comments_and_truncates_bodies() {
        let noted = notes_from_releases(
            None,
            &[rel(
                "v2.0.0",
                "hello <!-- hide --> world\n<!--\nsecret\n-->tail",
                Some("2024-06-02T00:00:00Z"),
                false,
                false,
            )],
        );
        assert!(noted[0].body.contains("hello"));
        assert!(noted[0].body.contains("world"));
        assert!(noted[0].body.contains("tail"));
        assert!(!noted[0].body.contains("hide"));
        assert!(!noted[0].body.contains("secret"));

        let long = format!("{}TAIL", "a".repeat(4500));
        let notes = notes_from_releases(None, &[rel("v3.0.0", &long, None, false, false)]);
        assert_eq!(notes[0].body.chars().filter(|c| *c == 'a').count(), 4000);
        assert!(notes[0].body.ends_with('…'));
        assert!(!notes[0].body.contains("TAIL"));

        // An unclosed comment is left in place rather than eating the rest.
        let open = notes_from_releases(
            None,
            &[rel("v4", "keep <!-- still here", None, false, false)],
        );
        assert!(open[0].body.contains("still here"));
    }

    #[test]
    fn repo_for_entry_and_prefers_commits() {
        let plain = ModEntry::default();
        assert_eq!(plain.source, Source::Bmi);
        assert!(repo_for_entry(&plain).is_none());
        assert!(!prefers_commits(&plain));

        let mut gh = ModEntry {
            source: Source::Github,
            repo: Some("https://github.com/MathIsFun0/Cryptid".into()),
            download_url:
                "https://github.com/MathIsFun0/Cryptid/archive/refs/heads/main.zip".into(),
            version: "abcdef1".into(),
            ..ModEntry::default()
        };
        assert_eq!(
            repo_for_entry(&gh),
            Some(("MathIsFun0".into(), "Cryptid".into()))
        );
        assert!(prefers_commits(&gh));

        gh.download_url =
            "https://github.com/MathIsFun0/Cryptid/releases/download/v1.2.0/Cryptid.zip".into();
        assert!(!prefers_commits(&gh));

        gh.download_url =
            "https://github.com/MathIsFun0/Cryptid/releases/latest/download/Cryptid.zip".into();
        assert!(!prefers_commits(&gh));

        gh.download_url =
            "https://github.com/MathIsFun0/Cryptid/archive/refs/tags/v1.2.0.zip".into();
        assert!(!prefers_commits(&gh));

        gh.repo = None;
        assert_eq!(
            repo_for_entry(&gh),
            Some(("MathIsFun0".into(), "Cryptid".into()))
        );

        gh.repo = Some("https://example.com/not-github".into());
        assert_eq!(
            repo_for_entry(&gh),
            Some(("MathIsFun0".into(), "Cryptid".into()))
        );

        gh.download_url = "https://cdn.example.com/cryptid.zip".into();
        assert!(repo_for_entry(&gh).is_none());

        let branch_only = ModEntry {
            source: Source::Github,
            download_url: "https://github.com/a/b/archive/master.zip".into(),
            ..ModEntry::default()
        };
        assert!(prefers_commits(&branch_only));
        assert_eq!(repo_for_entry(&branch_only), Some(("a".into(), "b".into())));

        assert_eq!(
            commits_api("o", "r", Some("feature/foo")),
            "https://api.github.com/repos/o/r/commits?sha=feature%2Ffoo&per_page=20"
        );
        assert_eq!(
            commits_api("o", "r", None),
            "https://api.github.com/repos/o/r/commits?per_page=20"
        );
        assert_eq!(url_encode("main"), "main");
    }

    #[test]
    fn blank_or_draft_releases_are_not_worth_showing() {
        let draft = rel("v2.0.0", "secret", None, true, false);
        let empty = rel("v1.0.0", "   ", None, false, false);
        let comment = rel("v1.1.0", "<!-- only -->", None, false, false);
        assert!(!releases_worth_showing(&[
            draft.clone(),
            empty.clone(),
            comment
        ]));
        let real = rel("v1.2.0", "hello", None, false, false);
        assert!(releases_worth_showing(&[empty, real]));
        assert!(!releases_worth_showing(&[]));
        // A draft's text doesn't count; we'd rather show commits.
        assert!(!releases_worth_showing(&[draft]));
    }

    #[test]
    fn parses_github_payloads() {
        let rel: GhRelease = serde_json::from_str(
            r#"{
                "url": "https://api.github.com/repos/o/r/releases/1",
                "tag_name": "v1.2.0",
                "name": "One point two",
                "body": "hello",
                "draft": false,
                "prerelease": true,
                "published_at": "2024-06-01T12:30:00Z",
                "html_url": "https://github.com/o/r/releases/tag/v1.2.0",
                "assets": []
            }"#,
        )
        .unwrap();
        assert_eq!(rel.tag_name, "v1.2.0");
        assert_eq!(rel.body.as_deref(), Some("hello"));
        assert!(rel.prerelease);
        assert_eq!(parse_date(rel.published_at.as_deref().unwrap()), parse_date("2024-06-01T12:30:00Z"));

        let bare: GhRelease = serde_json::from_str(r#"{"tag_name":"v0.1.0"}"#).unwrap();
        assert!(bare.body.is_none());
        assert!(!bare.draft);
        assert!(!bare.prerelease);

        let commit: GhCommit = serde_json::from_str(
            r#"{
                "sha": "abcdef1234567890abcd",
                "html_url": "https://github.com/o/r/commit/abcdef1234567890abcd",
                "commit": {
                    "message": "fix crash\n\nmore",
                    "committer": { "name": "A", "email": "a@b.c", "date": "2024-05-01T00:00:00Z" }
                },
                "author": { "login": "a" }
            }"#,
        )
        .unwrap();
        assert_eq!(commit.commit.message, "fix crash\n\nmore");
        assert_eq!(
            commit.commit.committer.unwrap().date.as_deref(),
            Some("2024-05-01T00:00:00Z")
        );
    }

    #[test]
    fn changelog_serializes_for_the_ui() {
        let changelog = ModChangelog {
            repo: "MathIsFun0/Cryptid".into(),
            source: ChangelogSource::ReleaseNotes,
            installed_version: None,
            latest_version: Some("v0.5.2".into()),
            url: Some("https://github.com/MathIsFun0/Cryptid/releases".into()),
            notes: vec![ChangeNote {
                title: "v0.5.2".into(),
                body: String::new(),
                published_at: None,
                url: None,
                version: Some("v0.5.2".into()),
            }],
        };
        let v = serde_json::to_value(&changelog).unwrap();
        assert_eq!(v["source"], "release_notes");
        assert_eq!(v["repo"], "MathIsFun0/Cryptid");
        assert!(v["installed_version"].is_null());
        assert!(v["notes"][0]["published_at"].is_null());
        assert_eq!(v["notes"][0]["body"], "");
        assert_eq!(
            serde_json::to_value(ChangelogSource::Commits).unwrap(),
            "commits"
        );
        let back: ChangelogSource = serde_json::from_value(v["source"].clone()).unwrap();
        assert_eq!(back, ChangelogSource::ReleaseNotes);
    }
}
