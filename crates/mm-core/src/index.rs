//! Loading the mod list from the community index and Thunderstore.

use std::collections::{HashMap, HashSet};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures::{StreamExt, stream};
use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};

use crate::model::{ModEntry, ModIndex, ModLookup, Source, now_unix};
use crate::{Error, Result};

pub const STEAMODDED_ID: &str = "bmi:Steamodded@smods";
pub const TALISMAN_ID: &str = "builtin:talisman";
pub const SPECTRALLIB_ID: &str = "builtin:spectrallib";
const THUNDERSTORE_URL: &str = "https://thunderstore.io/c/balatro/api/v1/package/";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

// ---------------------------------------------------------------------------
// Balatro Mod Index (BMI)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct BmiMeta {
    title: String,
    #[serde(default, rename = "requires-steamodded")]
    requires_steamodded: bool,
    #[serde(default, rename = "requires-talisman")]
    requires_talisman: bool,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    author: String,
    #[serde(default)]
    repo: Option<String>,
    #[serde(rename = "downloadURL")]
    download_url: String,
    #[serde(default)]
    version: String,
    #[serde(default, rename = "folderName")]
    folder_name: Option<String>,
    #[serde(default, rename = "last-updated")]
    last_updated: Option<i64>,
}

/// Some index entries have a UTF-8 BOM, stray control characters, or trailing commas.
/// Clean up what's easy to clean up; anything worse gets skipped.
pub fn lenient_json(raw: &str) -> String {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut in_str = false;
    let mut escaped = false;
    let mut start = 0usize;

    for (i, &b) in bytes.iter().enumerate() {
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            } else if b < 0x20 {
                out.push_str(&raw[start..i]);
                out.push(' ');
                start = i + 1;
            }
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == b'}' || b == b']' {
            // flush pending slice up to this closer, then drop any trailing comma
            out.push_str(&raw[start..i]);
            let trimmed = out.trim_end().len();
            if out.as_bytes()[..trimmed].ends_with(b",") {
                out.truncate(trimmed - 1);
            }
            start = i;
        }
    }
    if start < raw.len() {
        out.push_str(&raw[start..]);
    }
    out
}

/// Append `s` to `out`, stripping `**` and `` ` `` without allocating intermediate strings.
fn push_stripped_markdown(out: &mut String, s: &str) {
    let bytes = s.as_bytes();
    let mut i = 0;
    let mut start = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            out.push_str(&s[start..i]);
            i += 1;
            start = i;
        } else if bytes[i] == b'*' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            out.push_str(&s[start..i]);
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    if start < s.len() {
        out.push_str(&s[start..]);
    }
}

/// First real paragraph of a markdown description, for cards.
pub fn summarize(md: &str) -> String {
    let mut para = String::with_capacity(md.len().min(256));
    for line in md.lines() {
        let l = line.trim().trim_start_matches('>').trim();
        let skip =
            l.starts_with('#') || l.starts_with('!') || l.starts_with('<') || l.starts_with("---");
        if l.is_empty() || skip {
            if !para.is_empty() {
                break;
            }
            continue;
        }
        if !para.is_empty() {
            para.push(' ');
        }
        push_stripped_markdown(&mut para, l);
    }
    // Truncate in-place if longer than 180 chars
    let mut chars = para.char_indices();
    if chars.nth(180).is_some() {
        if let Some((cut, _)) = para.char_indices().nth(177) {
            para.truncate(cut);
        }
        let trimmed = para.trim_end().len();
        para.truncate(trimmed);
        para.push_str("...");
    }
    para
}

fn encode_url_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '%' => out.push_str("%25"),
            ' ' => out.push_str("%20"),
            '#' => out.push_str("%23"),
            '?' => out.push_str("%3F"),
            _ => out.push(c),
        }
    }
    out
}

pub fn bmi_raw_base(repo: &str, dir: &str) -> String {
    let encoded = encode_url_segment(dir);
    format!("https://raw.githubusercontent.com/{repo}/main/mods/{encoded}")
}

/// Turn one `mods/<dir>/meta.json` into an entry.
pub fn parse_bmi(
    repo: &str,
    dir: &str,
    meta: &str,
    description: Option<String>,
    has_thumb: bool,
) -> Option<ModEntry> {
    let m: BmiMeta = serde_json::from_str(meta)
        .or_else(|_| serde_json::from_str(&lenient_json(meta)))
        .ok()?;
    let mut requires = Vec::new();
    if m.requires_steamodded {
        requires.push(STEAMODDED_ID.to_string());
    }
    if m.requires_talisman {
        requires.push(TALISMAN_ID.to_string());
    }
    let thumbnail_url = has_thumb.then(|| format!("{}/thumbnail.jpg", bmi_raw_base(repo, dir)));
    Some(ModEntry {
        id: format!("bmi:{dir}"),
        source: Source::Bmi,
        summary: description.as_deref().map(summarize).unwrap_or_default(),
        description,
        title: m.title,
        author: m.author,
        categories: m.categories,
        version: m.version,
        download_url: m.download_url,
        repo: m.repo,
        thumbnail_url,
        folder_name: m.folder_name.filter(|f| !f.trim().is_empty()),
        updated_at: m.last_updated,
        downloads: None,
        mod_ids: if dir == "Steamodded@smods" {
            vec!["Steamodded".into()]
        } else {
            vec![]
        },
        requires,
        ..Default::default()
    })
}

/// Build from a local checkout of the index repo. Used by the index builder.
/// `thumbs` lists mod folders that have a thumbnail, for checkouts that skipped the images.
pub fn build_from_bmi_dir(
    root: &Path,
    repo: &str,
    thumbs: &std::collections::HashSet<String>,
) -> Result<Vec<ModEntry>> {
    let mut out = Vec::new();
    let mods = root.join("mods");
    let mut dirs: Vec<_> = std::fs::read_dir(&mods)?.filter_map(|e| e.ok()).collect();
    dirs.sort_by_key(|e| e.file_name());
    for e in dirs {
        let dir = e.file_name().to_string_lossy().to_string();
        let Ok(meta) = std::fs::read_to_string(e.path().join("meta.json")) else {
            continue;
        };
        let desc = std::fs::read_to_string(e.path().join("description.md")).ok();
        let thumb = thumbs.contains(&dir) || e.path().join("thumbnail.jpg").exists();
        match parse_bmi(repo, &dir, &meta, desc, thumb) {
            Some(m) => out.push(m),
            None => eprintln!("skipping {dir}: meta.json doesn't parse"),
        }
    }
    Ok(out)
}

/// Build from the index repo over the network, without a prebuilt index.json.
/// Slower (one request per mod) and has no descriptions, so it's only a fallback.
pub async fn build_from_bmi_live(client: &reqwest::Client, repo: &str) -> Result<Vec<ModEntry>> {
    #[derive(Deserialize)]
    struct Item {
        name: String,
        #[serde(rename = "type")]
        kind: String,
    }
    let url = format!("https://api.github.com/repos/{repo}/contents/mods");
    let items: Vec<Item> = client
        .get(url)
        .timeout(REQUEST_TIMEOUT)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let dirs: Vec<String> = items
        .into_iter()
        .filter(|i| i.kind == "dir")
        .map(|i| i.name)
        .collect();

    let results = stream::iter(dirs)
        .map(|dir| async move {
            let url = format!("{}/meta.json", bmi_raw_base(repo, &dir));
            let meta = client
                .get(url)
                .timeout(REQUEST_TIMEOUT)
                .send()
                .await
                .ok()?
                .error_for_status()
                .ok()?
                .text()
                .await
                .ok()?;
            // we don't know if a thumbnail exists; the UI falls back if it 404s
            parse_bmi(repo, &dir, &meta, None, true)
        })
        .buffer_unordered(16)
        .collect::<Vec<_>>()
        .await;
    Ok(results.into_iter().flatten().collect())
}

// ---------------------------------------------------------------------------
// Thunderstore
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct TsPackage {
    name: String,
    full_name: String,
    owner: String,
    #[serde(default)]
    date_updated: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    is_deprecated: bool,
    #[serde(default)]
    has_nsfw_content: bool,
    #[serde(default)]
    versions: TsVersionsSummary,
    #[serde(default)]
    package_url: Option<String>,
}

#[derive(Deserialize)]
struct TsVersion {
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon: Option<String>,
    version_number: String,
    #[serde(default)]
    dependencies: Vec<String>,
    download_url: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    website_url: Option<String>,
    #[serde(default)]
    date_created: String,
}

#[derive(Deserialize)]
struct TsVersionDownloads {
    #[serde(default)]
    version_number: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    date_created: String,
}

/// How many past versions of a Thunderstore package we remember for the
/// version history on the mod page.
pub const TS_HISTORY_CAP: usize = 30;

/// One published version of a Thunderstore package, for the mod page.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct TsVersionInfo {
    pub version: String,
    /// Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published_at: Option<i64>,
    #[serde(default)]
    pub downloads: u64,
}

/// Version history per Thunderstore entry id (`ts:Owner-Name`), newest first.
pub type TsHistory = HashMap<String, Vec<TsVersionInfo>>;

#[derive(Default)]
struct TsVersionsSummary {
    first: Option<TsVersion>,
    total_downloads: u64,
    history: Vec<TsVersionInfo>,
}

impl<'de> Deserialize<'de> for TsVersionsSummary {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct VersionsVisitor;
        impl<'de> Visitor<'de> for VersionsVisitor {
            type Value = TsVersionsSummary;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a sequence of Thunderstore package versions")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut summary = TsVersionsSummary::default();
                if let Some(first) = seq.next_element::<TsVersion>()? {
                    summary.total_downloads = first.downloads;
                    summary.history.push(TsVersionInfo {
                        version: first.version_number.clone(),
                        published_at: parse_date(&first.date_created),
                        downloads: first.downloads,
                    });
                    summary.first = Some(first);
                    while let Some(v) = seq.next_element::<TsVersionDownloads>()? {
                        summary.total_downloads =
                            summary.total_downloads.saturating_add(v.downloads);
                        if summary.history.len() < TS_HISTORY_CAP && !v.version_number.is_empty() {
                            summary.history.push(TsVersionInfo {
                                published_at: parse_date(&v.date_created),
                                version: v.version_number,
                                downloads: v.downloads,
                            });
                        }
                    }
                }
                Ok(summary)
            }
        }
        deserializer.deserialize_seq(VersionsVisitor)
    }
}

/// "Owner-Name-1.2.3" -> "Owner-Name"
#[inline]
fn ts_dep_name(dep: &str) -> &str {
    dep.rsplit_once('-').map(|(a, _)| a).unwrap_or(dep)
}

/// We install Lovely ourselves, so dependencies on it are dropped.
#[inline]
fn is_lovely(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() >= 6 && b.windows(6).any(|w| w.eq_ignore_ascii_case(b"lovely"))
}

#[inline]
fn parse_2_digits(b: &[u8]) -> Option<i64> {
    let d0 = b[0].wrapping_sub(b'0');
    let d1 = b[1].wrapping_sub(b'0');
    (d0 <= 9 && d1 <= 9).then_some((d0 as i64) * 10 + (d1 as i64))
}

#[inline]
fn parse_4_digits(b: &[u8]) -> Option<i64> {
    Some(parse_2_digits(&b[0..2])? * 100 + parse_2_digits(&b[2..4])?)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (y % 4 == 0 && y % 100 != 0) || (y % 400 == 0);
            if leap { 29 } else { 28 }
        }
        _ => 0,
    }
}

fn strip_fraction(rest: &str) -> &str {
    match rest.strip_prefix('.') {
        Some(after_dot) => {
            let digits = after_dot.bytes().take_while(u8::is_ascii_digit).count();
            &after_dot[digits..]
        }
        None => rest,
    }
}

/// Seconds east of UTC. `Z` and empty are 0; a positive `+HH:MM` is subtracted later.
fn tz_offset_secs(rest: &str) -> Option<i64> {
    if rest.is_empty() || rest.eq_ignore_ascii_case("z") {
        return Some(0);
    }
    let sign = *rest.as_bytes().first()?;
    if sign != b'+' && sign != b'-' {
        return None;
    }
    let (oh, om) = rest[1..].split_once(':')?;
    let oh: i64 = oh.parse().ok()?;
    let om: i64 = om.parse().ok()?;
    if !(0..=23).contains(&oh) || !(0..=59).contains(&om) {
        return None;
    }
    let secs = oh.checked_mul(3600)?.checked_add(om.checked_mul(60)?)?;
    Some(if sign == b'+' { secs } else { -secs })
}

/// Days from civil (Howard Hinnant). Checked so an extreme year cannot overflow,
/// and invalid calendar fields are rejected before the formula runs.
fn civil_to_unix(y: i64, m: i64, day: i64, hh: i64, mm: i64, ss: i64, tz_offset: i64) -> Option<i64> {
    if !(1..=9999).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=days_in_month(y, m)).contains(&day)
        || !(0..=23).contains(&hh)
        || !(0..=59).contains(&mm)
        || !(0..=60).contains(&ss)
    {
        return None;
    }
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era.checked_mul(146097)?.checked_add(doe)?.checked_sub(719468)?;
    let tod = hh
        .checked_mul(3600)?
        .checked_add(mm.checked_mul(60)?)?
        .checked_add(ss)?;
    days.checked_mul(86400)?
        .checked_add(tod)?
        .checked_sub(tz_offset)
}

fn finish_parsed(y: i64, m: i64, day: i64, hh: i64, mm: i64, ss: i64, rest: &str) -> Option<i64> {
    let offset = tz_offset_secs(strip_fraction(rest))?;
    civil_to_unix(y, m, day, hh, mm, ss, offset)
}

/// RFC3339 -> unix seconds. Invalid dates and overflowing years are rejected.
/// `Z` and `±HH:MM` offsets are applied.
pub fn parse_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let b = s.as_bytes();
    // ASCII fast path: zero-padded YYYY-MM-DDTHH:MM:SS, then an optional fraction and offset.
    if b.len() >= 19
        && b[4] == b'-'
        && b[7] == b'-'
        && (b[10] == b'T' || b[10] == b't')
        && b[13] == b':'
        && b[16] == b':'
    {
        let y = parse_4_digits(&b[0..4])?;
        let m = parse_2_digits(&b[5..7])?;
        let day = parse_2_digits(&b[8..10])?;
        let hh = parse_2_digits(&b[11..13])?;
        let mm = parse_2_digits(&b[14..16])?;
        let ss = parse_2_digits(&b[17..19])?;
        // Those 19 bytes are ASCII, so this is a char boundary.
        return finish_parsed(y, m, day, hh, mm, ss, &s[19..]);
    }
    let (date, time) = s.split_once(['T', 't'])?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    if d.next().is_some() {
        return None;
    }
    let hms = time.get(..8)?;
    let mut t = hms.split(':').map(|x| x.parse::<i64>().ok());
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    if t.next().is_some() {
        return None;
    }
    finish_parsed(y, m, day, hh, mm, ss, &time[8..])
}

impl TsPackage {
    fn into_entry_and_history(self) -> Option<(ModEntry, Vec<TsVersionInfo>)> {
        if self.is_deprecated || self.has_nsfw_content || is_lovely(&self.name) {
            return None;
        }
        let history = self.versions.history;
        let v = self.versions.first?;
        let mut requires = Vec::with_capacity(v.dependencies.len());
        for d in &v.dependencies {
            let name = ts_dep_name(d);
            if !is_lovely(name) {
                let mut r = String::with_capacity(3 + name.len());
                r.push_str("ts:");
                r.push_str(name);
                requires.push(r);
            }
        }
        let mut id = String::with_capacity(3 + self.full_name.len());
        id.push_str("ts:");
        id.push_str(&self.full_name);
        let title = if self.name.contains('_') {
            self.name.replace('_', " ")
        } else {
            self.name
        };
        let entry = ModEntry {
            id,
            source: Source::Thunderstore,
            title,
            author: self.owner,
            summary: v.description,
            description: None,
            categories: self.categories,
            version: v.version_number,
            download_url: v.download_url,
            repo: v.website_url.filter(|s| !s.is_empty()).or(self.package_url),
            thumbnail_url: v.icon,
            folder_name: Some(self.full_name),
            updated_at: parse_date(&self.date_updated),
            downloads: Some(self.versions.total_downloads),
            requires,
            ..Default::default()
        };
        Some((entry, history))
    }
}

struct TsPackageList(Vec<ModEntry>, TsHistory);

impl<'de> Deserialize<'de> for TsPackageList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct PkgListVisitor;
        impl<'de> Visitor<'de> for PkgListVisitor {
            type Value = TsPackageList;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a sequence of Thunderstore packages")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(256));
                let mut history = TsHistory::with_capacity(out.capacity());
                while let Some(p) = seq.next_element::<TsPackage>()? {
                    if let Some((entry, h)) = p.into_entry_and_history() {
                        if !h.is_empty() {
                            history.insert(entry.id.clone(), h);
                        }
                        out.push(entry);
                    }
                }
                Ok(TsPackageList(out, history))
            }
        }
        deserializer.deserialize_seq(PkgListVisitor)
    }
}

pub fn parse_thunderstore(json: &str) -> Result<Vec<ModEntry>> {
    let TsPackageList(out, _) = serde_json::from_str(json)?;
    Ok(out)
}

/// Parse Thunderstore JSON directly from raw response bytes without an intermediate UTF-8 copy.
pub fn parse_thunderstore_bytes(bytes: &[u8]) -> Result<Vec<ModEntry>> {
    let TsPackageList(out, _) = serde_json::from_slice(bytes)?;
    Ok(out)
}

/// Like [`parse_thunderstore_bytes`], plus each package's recent versions.
pub fn parse_thunderstore_with_history(bytes: &[u8]) -> Result<(Vec<ModEntry>, TsHistory)> {
    let TsPackageList(out, history) = serde_json::from_slice(bytes)?;
    Ok((out, history))
}

pub async fn fetch_thunderstore(client: &reqwest::Client) -> Result<Vec<ModEntry>> {
    let bytes = client
        .get(THUNDERSTORE_URL)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;
    tokio::task::spawn_blocking(move || parse_thunderstore_bytes(&bytes))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

// ---------------------------------------------------------------------------
// Builtins and the combined index
// ---------------------------------------------------------------------------

/// Things mods depend on that the index doesn't carry.
pub fn builtin_entries() -> Vec<ModEntry> {
    let mut out = vec![
        ModEntry {
            // Talisman is deprecated; Amulet is its maintained fork and
            // provides "Talisman", so mods that need either one get Amulet.
            // installed into the old Talisman folder so it replaces it.
            id: TALISMAN_ID.into(),
            source: Source::Builtin,
            title: "Amulet (Talisman)".into(),
            author: "frostice482".into(),
            summary: "Lets Balatro handle huge numbers. The maintained replacement for \
                      Talisman, which lots of mods (like Cryptid) need."
                .into(),
            description: None,
            categories: vec!["API".into(), "Technical".into()],
            version: "main".into(),
            download_url: "https://github.com/frostice482/amulet/archive/refs/heads/main.zip"
                .into(),
            repo: Some("https://github.com/frostice482/amulet".into()),
            thumbnail_url: None,
            folder_name: Some("Talisman".into()),
            updated_at: None,
            downloads: None,
            requires: vec![STEAMODDED_ID.into()],
            mod_ids: vec!["Amulet".into(), "Talisman".into(), "cdataman".into()],
            ..Default::default()
        },
        ModEntry {
            // a lot of mods build on it, and the community index never had it
            id: "builtin:cryptid".into(),
            source: Source::Builtin,
            title: "Cryptid".into(),
            author: "SpectralPack".into(),
            summary: "A huge content mod that many other mods depend on.".into(),
            categories: vec!["Content".into()],
            version: "main".into(),
            download_url: "https://github.com/SpectralPack/Cryptid/archive/refs/heads/main.zip"
                .into(),
            repo: Some("https://github.com/SpectralPack/Cryptid".into()),
            folder_name: Some("Cryptid".into()),
            requires: vec![STEAMODDED_ID.into(), TALISMAN_ID.into()],
            mod_ids: vec!["Cryptid".into()],
            ..Default::default()
        },
        ModEntry {
            id: SPECTRALLIB_ID.into(),
            source: Source::Builtin,
            title: "Spectrallib".into(),
            author: "SpectralPack".into(),
            summary: "Shared library used by Entropy and other SpectralPack mods.".into(),
            categories: vec!["API".into(), "Technical".into()],
            version: "main".into(),
            download_url: "https://github.com/SpectralPack/Spectrallib/archive/refs/heads/main.zip"
                .into(),
            repo: Some("https://github.com/SpectralPack/Spectrallib".into()),
            folder_name: Some("Spectrallib".into()),
            requires: vec![STEAMODDED_ID.into()],
            mod_ids: vec!["Spectrallib".into()],
            ..Default::default()
        },
        ModEntry {
            // started as a Cryptid addon; now standalone on top of Spectrallib
            id: "builtin:entropy".into(),
            source: Source::Builtin,
            title: "Entropy".into(),
            author: "Ruby".into(),
            summary: "A chaotic mod focused on inverted consumables and expanding on \
                      vanilla mechanics."
                .into(),
            categories: vec!["Content".into()],
            version: "main".into(),
            download_url: "https://github.com/lord-ruby/Entropy/archive/refs/heads/main.zip".into(),
            repo: Some("https://github.com/lord-ruby/Entropy".into()),
            folder_name: Some("Entropy".into()),
            requires: vec![STEAMODDED_ID.into(), SPECTRALLIB_ID.into()],
            mod_ids: vec!["entr".into()],
            ..Default::default()
        },
        ModEntry {
            id: "builtin:galaxia".into(),
            source: Source::Builtin,
            title: "Galaxia".into(),
            author: "SageSeraph".into(),
            summary: "A Cryptid addon that adds new jokers and an enhancement. Made for \
                      Cryptid 0.5.5, so newer Cryptid versions may break it."
                .into(),
            categories: vec!["Content".into(), "Joker".into()],
            version: "main".into(),
            download_url: "https://github.com/SageSeraph/Galaxia/archive/refs/heads/main.zip"
                .into(),
            repo: Some("https://github.com/SageSeraph/Galaxia".into()),
            folder_name: Some("Galaxia".into()),
            requires: vec![
                STEAMODDED_ID.into(),
                TALISMAN_ID.into(),
                "builtin:cryptid".into(),
            ],
            mod_ids: vec!["Galaxia".into()],
            ..Default::default()
        },
    ];
    out.extend(extra_mods());
    out
}

/// A popular mod on github that the community index doesn't list.
struct Extra {
    id: &'static str,
    title: &'static str,
    author: &'static str,
    summary: &'static str,
    categories: &'static [&'static str],
    /// `owner/repo`
    repo: &'static str,
    branch: &'static str,
    /// Steamodded id from the mod's own manifest.
    mod_id: &'static str,
    requires: &'static [&'static str],
}

const EXTRAS: &[Extra] = &[
    Extra {
        id: "builtin:multiplayer-api",
        title: "Multiplayer API",
        author: "Virtualized",
        summary: "The library Balatro Multiplayer runs on.",
        categories: &["API", "Technical"],
        repo: "Balatro-Multiplayer/BalatroMultiplayerAPI",
        branch: "main",
        mod_id: "MultiplayerAPI",
        requires: &[STEAMODDED_ID],
    },
    Extra {
        id: "builtin:multiplayer",
        title: "Balatro Multiplayer",
        author: "Virtualized",
        summary: "Compete head-to-head with your friends in ranked, casual and private PvP.",
        categories: &["Content", "Miscellaneous"],
        repo: "Balatro-Multiplayer/BalatroMultiplayerPvP",
        branch: "main",
        mod_id: "MultiplayerPvP",
        requires: &[STEAMODDED_ID, "builtin:multiplayer-api"],
    },
    Extra {
        id: "builtin:jokerdisplay",
        title: "JokerDisplay",
        author: "nh6574",
        summary: "Shows useful info under each joker, like its current mult, chips and \
                  relevant hands.",
        categories: &["Quality of Life"],
        repo: "nh6574/JokerDisplay",
        branch: "stable",
        mod_id: "JokerDisplay",
        requires: &[STEAMODDED_ID],
    },
    Extra {
        id: "builtin:maximus",
        title: "Maximus",
        author: "theAstra",
        summary: "A vanilla-inspired mod that brings new ideas to Balatro.",
        categories: &["Content", "Joker"],
        repo: "the-Astra/Maximus",
        branch: "main",
        mod_id: "Maximus",
        requires: &[STEAMODDED_ID],
    },
    Extra {
        id: "builtin:overflow",
        title: "Overflow",
        author: "Ruby",
        summary: "Lets consumables stack, so they stop filling up your slots.",
        categories: &["Quality of Life"],
        repo: "lord-ruby/Overflow",
        branch: "main",
        mod_id: "Overflow",
        requires: &[STEAMODDED_ID],
    },
    Extra {
        id: "builtin:joker-evolution",
        title: "Joker Evolution",
        author: "SDM_0",
        summary: "Gives a few jokers strong evolutions.",
        categories: &["Content", "Joker"],
        repo: "SDM0/Joker-Evolution",
        branch: "main",
        mod_id: "joker_evolution",
        requires: &[STEAMODDED_ID],
    },
    Extra {
        id: "builtin:finity",
        title: "Finity",
        author: "_Freh",
        summary: "Beat an Ante 8 boss blind and a joker based on it shows up in the next shop.",
        categories: &["Content", "Joker"],
        repo: "frangnosquest/Finity",
        branch: "main",
        mod_id: "finity",
        requires: &[STEAMODDED_ID],
    },
    Extra {
        id: "builtin:nopeus",
        title: "Nopeus",
        author: "jenwalter666, stupxd",
        summary: "More game speed options, including one that skips almost all delays.",
        categories: &["Quality of Life"],
        repo: "stupxd/Nopeus",
        branch: "main",
        mod_id: "nopeus",
        requires: &[STEAMODDED_ID],
    },
    Extra {
        id: "builtin:stopgap",
        title: "Stopgap",
        author: "TaiAurori",
        summary: "Makes Cryptid save files much smaller, so huge late-game runs stop \
                  crashing when the game saves.",
        categories: &["Quality of Life", "Technical"],
        repo: "TaiAurori/Stopgap",
        branch: "main",
        mod_id: "stopgap",
        requires: &[STEAMODDED_ID, "builtin:cryptid"],
    },
];

fn extra_mods() -> Vec<ModEntry> {
    EXTRAS
        .iter()
        .map(|e| {
            let name = e.repo.split('/').nth(1).unwrap_or(e.title);
            ModEntry {
                id: e.id.into(),
                source: Source::Builtin,
                title: e.title.into(),
                author: e.author.into(),
                summary: e.summary.into(),
                categories: e.categories.iter().map(|c| c.to_string()).collect(),
                version: e.branch.into(),
                download_url: format!(
                    "https://github.com/{}/archive/refs/heads/{}.zip",
                    e.repo, e.branch
                ),
                repo: Some(format!("https://github.com/{}", e.repo)),
                folder_name: Some(name.into()),
                requires: e.requires.iter().map(|r| r.to_string()).collect(),
                mod_ids: vec![e.mod_id.into()],
                ..Default::default()
            }
        })
        .collect()
}

/// Merge sources; later duplicates of an id are dropped.
pub fn combine(parts: Vec<Vec<ModEntry>>) -> ModIndex {
    let total: usize = parts.iter().map(Vec::len).sum();
    let mut seen: HashSet<&str> = HashSet::with_capacity(total);
    let mut keep = Vec::with_capacity(total);
    for m in parts.iter().flatten() {
        keep.push(seen.insert(m.id.as_str()));
    }
    let kept = seen.len();
    drop(seen);
    let mut mods = Vec::with_capacity(kept);
    for (m, ok) in parts.into_iter().flatten().zip(keep) {
        if ok {
            mods.push(m);
        }
    }
    ModIndex {
        generated_at: now_unix(),
        mods,
    }
}

// ---------------------------------------------------------------------------
// Cache & conditional HTTP revalidation
// ---------------------------------------------------------------------------

const CACHE_FILE: &str = "index.json";
const CACHE_META_FILE: &str = "index-meta.json";
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Stream-serialize JSON to a unique temp file in the same directory, then
/// atomically rename into place so crashes or concurrent saves never leave a
/// truncated cache file.
pub(crate) fn atomic_write_json<T: Serialize>(path: &Path, value: &T, pretty: bool) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("tmp");
    let tmp = path.with_file_name(format!(".{fname}.tmp.{}.{seq}", std::process::id()));

    let write_res = (|| -> Result<()> {
        let file = std::fs::File::create(&tmp)?;
        let mut writer = BufWriter::with_capacity(64 * 1024, file);
        if pretty {
            serde_json::to_writer_pretty(&mut writer, value)?;
        } else {
            serde_json::to_writer(&mut writer, value)?;
        }
        writer.flush()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    if let Err(first_err) = std::fs::rename(&tmp, path) {
        // On Windows, replacing an existing file can occasionally fail if the
        // destination already exists; fall back to remove + rename before failing.
        let retry = std::fs::remove_file(path).and_then(|()| std::fs::rename(&tmp, path));
        if retry.is_err() {
            let _ = std::fs::remove_file(&tmp);
            return Err(first_err.into());
        }
    }
    Ok(())
}

/// HTTP validator metadata stored alongside `index.json` for conditional
/// `If-None-Match` / `If-Modified-Since` requests.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct CacheMeta {
    pub index_url: String,
    #[serde(default)]
    pub use_thunderstore: bool,
    #[serde(default)]
    pub generated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index_last_modified: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thunderstore_etag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thunderstore_last_modified: Option<String>,
}

/// Disk-cached index paired with its staleness status for stale-while-revalidate startup.
#[derive(Clone, Debug)]
pub struct CachedIndex {
    pub index: ModIndex,
    pub is_stale: bool,
}

/// Outcome of a conditional network refresh against cached HTTP validators.
#[derive(Clone, Debug)]
pub enum RevalidateResult {
    /// Remote sources returned `304 Not Modified`; cached entries are still current.
    NotModified(ModIndex),
    /// At least one source changed; fresh index was built and saved to disk.
    Updated(ModIndex),
}

impl RevalidateResult {
    pub fn into_index(self) -> ModIndex {
        match self {
            Self::NotModified(i) | Self::Updated(i) => i,
        }
    }

    pub fn index(&self) -> &ModIndex {
        match self {
            Self::NotModified(i) | Self::Updated(i) => i,
        }
    }

    pub fn was_updated(&self) -> bool {
        matches!(self, Self::Updated(_))
    }
}

pub fn load_cache_from(dir: &Path) -> Option<ModIndex> {
    let b = std::fs::read(dir.join(CACHE_FILE)).ok()?;
    serde_json::from_slice(&b).ok()
}

pub fn save_cache_to(dir: &Path, index: &ModIndex) -> Result<()> {
    atomic_write_json(&dir.join(CACHE_FILE), index, false)
}

/// Thunderstore version history, written next to `index.json` whenever the
/// Thunderstore list is downloaded again.
const TS_HISTORY_FILE: &str = "ts-versions.json";

pub fn load_ts_history_from(dir: &Path) -> Option<TsHistory> {
    let b = std::fs::read(dir.join(TS_HISTORY_FILE)).ok()?;
    serde_json::from_slice(&b).ok()
}

pub fn save_ts_history_to(dir: &Path, history: &TsHistory) -> Result<()> {
    atomic_write_json(&dir.join(TS_HISTORY_FILE), history, false)
}

pub fn load_cache_meta_from(dir: &Path) -> Option<CacheMeta> {
    let b = std::fs::read(dir.join(CACHE_META_FILE)).ok()?;
    serde_json::from_slice(&b).ok()
}

pub fn save_cache_meta_to(dir: &Path, meta: &CacheMeta) -> Result<()> {
    atomic_write_json(&dir.join(CACHE_META_FILE), meta, false)
}

pub fn load_cache() -> Option<ModIndex> {
    load_cache_from(&crate::config::cache_dir())
}

pub fn save_cache(index: &ModIndex) -> Result<()> {
    save_cache_to(&crate::config::cache_dir(), index)
}

/// Load the cached index from `dir` without touching the network, reporting
/// whether it is older than `max_age_secs` so callers can paint immediately
/// and revalidate in the background (stale-while-revalidate).
pub fn load_cache_with_freshness_from(dir: &Path, max_age_secs: i64) -> Option<CachedIndex> {
    let index = load_cache_from(dir)?;
    let is_stale = now_unix().saturating_sub(index.generated_at) >= max_age_secs;
    Some(CachedIndex { index, is_stale })
}

/// Load the cached index from the default cache dir with staleness metadata.
pub fn load_cache_with_freshness(max_age_secs: i64) -> Option<CachedIndex> {
    load_cache_with_freshness_from(&crate::config::cache_dir(), max_age_secs)
}

enum ConditionalFetch<T> {
    NotModified,
    Modified {
        data: T,
        etag: Option<String>,
        last_modified: Option<String>,
    },
}

fn header_str(headers: &reqwest::header::HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

async fn fetch_prebuilt_conditional(
    client: &reqwest::Client,
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<ConditionalFetch<Vec<ModEntry>>> {
    let mut req = client.get(url).timeout(REQUEST_TIMEOUT);
    if let Some(tag) = etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, tag);
    }
    if let Some(lm) = last_modified {
        req = req.header(reqwest::header::IF_MODIFIED_SINCE, lm);
    }
    let resp = req.send().await?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(ConditionalFetch::NotModified);
    }
    let resp = resp.error_for_status()?;
    let new_etag = header_str(resp.headers(), "etag");
    let new_lm = header_str(resp.headers(), "last-modified");
    let bytes = resp.bytes().await?;
    let idx: ModIndex = tokio::task::spawn_blocking(move || serde_json::from_slice(&bytes))
        .await
        .map_err(|e| Error::msg(e.to_string()))??;
    Ok(ConditionalFetch::Modified {
        data: idx.mods,
        etag: new_etag,
        last_modified: new_lm,
    })
}

async fn fetch_thunderstore_conditional(
    client: &reqwest::Client,
    url: &str,
    etag: Option<&str>,
    last_modified: Option<&str>,
) -> Result<ConditionalFetch<(Vec<ModEntry>, TsHistory)>> {
    let mut req = client.get(url).timeout(REQUEST_TIMEOUT);
    if let Some(tag) = etag {
        req = req.header(reqwest::header::IF_NONE_MATCH, tag);
    }
    if let Some(lm) = last_modified {
        req = req.header(reqwest::header::IF_MODIFIED_SINCE, lm);
    }
    let resp = req.send().await?;
    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
        return Ok(ConditionalFetch::NotModified);
    }
    let resp = resp.error_for_status()?;
    let new_etag = header_str(resp.headers(), "etag");
    let new_lm = header_str(resp.headers(), "last-modified");
    let bytes = resp.bytes().await?;
    let parsed = tokio::task::spawn_blocking(move || parse_thunderstore_with_history(&bytes))
        .await
        .map_err(|e| Error::msg(e.to_string()))??;
    Ok(ConditionalFetch::Modified {
        data: parsed,
        etag: new_etag,
        last_modified: new_lm,
    })
}

/// Conditional fetch using stored ETag / `Last-Modified` validators in `cache_dir`.
/// Saves both the index and updated validators atomically on success.
pub async fn fetch_all_conditional_in(
    client: &reqwest::Client,
    settings: &crate::config::Settings,
    cached: Option<&ModIndex>,
    cache_dir: &Path,
) -> Result<RevalidateResult> {
    fetch_all_conditional_inner(client, settings, cached, cache_dir, THUNDERSTORE_URL).await
}

/// Conditional fetch using the default cache directory. Pass an in-memory
/// `cached` index if already loaded to avoid reading disk on `304 Not Modified`.
pub async fn fetch_all_conditional(
    client: &reqwest::Client,
    settings: &crate::config::Settings,
    cached: Option<&ModIndex>,
) -> Result<RevalidateResult> {
    fetch_all_conditional_in(client, settings, cached, &crate::config::cache_dir()).await
}

async fn fetch_all_conditional_inner(
    client: &reqwest::Client,
    settings: &crate::config::Settings,
    cached: Option<&ModIndex>,
    cache_dir: &Path,
    thunderstore_url: &str,
) -> Result<RevalidateResult> {
    let meta = load_cache_meta_from(cache_dir);
    let have_cache = cached.is_some() || cache_dir.join(CACHE_FILE).is_file();

    let (idx_etag, idx_lm) = match &meta {
        Some(m) if have_cache && m.index_url == settings.index_url => {
            (m.index_etag.as_deref(), m.index_last_modified.as_deref())
        }
        _ => (None, None),
    };
    let (ts_etag, ts_lm) = match &meta {
        // Without the version history file (first run after updating), ask
        // for the full list once so the mod pages get their history.
        Some(m)
            if have_cache
                && settings.use_thunderstore
                && m.use_thunderstore
                && cache_dir.join(TS_HISTORY_FILE).is_file() =>
        {
            (
                m.thunderstore_etag.as_deref(),
                m.thunderstore_last_modified.as_deref(),
            )
        }
        _ => (None, None),
    };

    let prebuilt_fut = fetch_prebuilt_conditional(client, &settings.index_url, idx_etag, idx_lm);
    let ts_fut = async {
        if settings.use_thunderstore {
            Some(fetch_thunderstore_conditional(client, thunderstore_url, ts_etag, ts_lm).await)
        } else {
            None
        }
    };
    let (mut prebuilt_res, mut ts_res) = tokio::join!(prebuilt_fut, ts_fut);

    let prebuilt_304 = matches!(prebuilt_res, Ok(ConditionalFetch::NotModified));
    let ts_304 = matches!(ts_res, Some(Ok(ConditionalFetch::NotModified)));

    // Load disk cache only if needed for a 304 and not already provided in memory.
    let mut resolved_cache: Option<ModIndex> = None;
    if prebuilt_304 || ts_304 {
        let candidate = if let Some(c) = cached {
            Some(c.clone())
        } else {
            let dir = cache_dir.to_path_buf();
            tokio::task::spawn_blocking(move || load_cache_from(&dir))
                .await
                .ok()
                .flatten()
        };
        let valid_candidate = candidate.filter(|c| {
            meta.as_ref()
                .is_none_or(|m| m.generated_at == 0 || m.generated_at == c.generated_at)
        });
        if let Some(c) = valid_candidate {
            resolved_cache = Some(c);
        } else {
            // Disk cache was missing, corrupted, or out-of-sync with metadata:
            // retry any 304 source unconditionally so we never fail.
            if prebuilt_304 {
                prebuilt_res =
                    fetch_prebuilt_conditional(client, &settings.index_url, None, None).await;
            }
            if ts_304 {
                ts_res = Some(
                    fetch_thunderstore_conditional(client, thunderstore_url, None, None).await,
                );
            }
        }
    }

    let prebuilt_still_304 = matches!(prebuilt_res, Ok(ConditionalFetch::NotModified));
    let ts_still_304 = matches!(ts_res, Some(Ok(ConditionalFetch::NotModified)));
    let ts_unchanged = if settings.use_thunderstore {
        ts_still_304
    } else {
        meta.as_ref().is_some_and(|m| !m.use_thunderstore)
    };

    // Fast path: nothing changed remotely — bump timestamp and return cached index directly.
    if prebuilt_still_304
        && ts_unchanged
        && let Some(mut idx) = resolved_cache
    {
        idx.generated_at = now_unix();
        let mut new_meta = meta.unwrap_or_default();
        new_meta.index_url = settings.index_url.clone();
        new_meta.use_thunderstore = settings.use_thunderstore;
        new_meta.generated_at = idx.generated_at;
        let dir = cache_dir.to_path_buf();
        let idx_for_save = idx.clone();
        let _ = tokio::task::spawn_blocking(move || {
            let _ = save_cache_to(&dir, &idx_for_save);
            let _ = save_cache_meta_to(&dir, &new_meta);
        })
        .await;
        return Ok(RevalidateResult::NotModified(idx));
    }

    let mut new_meta = CacheMeta {
        index_url: settings.index_url.clone(),
        use_thunderstore: settings.use_thunderstore,
        generated_at: 0,
        index_etag: None,
        index_last_modified: None,
        thunderstore_etag: None,
        thunderstore_last_modified: None,
    };

    let bmi: Option<Vec<ModEntry>> = match prebuilt_res {
        Ok(ConditionalFetch::Modified {
            data,
            etag,
            last_modified,
        }) => {
            new_meta.index_etag = etag;
            new_meta.index_last_modified = last_modified;
            Some(data)
        }
        Ok(ConditionalFetch::NotModified) => {
            if let Some(prev) = &meta {
                new_meta.index_etag = prev.index_etag.clone();
                new_meta.index_last_modified = prev.index_last_modified.clone();
            }
            resolved_cache.as_ref().map(|c| {
                c.mods
                    .iter()
                    .filter(|m| !matches!(m.source, Source::Thunderstore | Source::Builtin))
                    .cloned()
                    .collect()
            })
        }
        Err(e) => {
            eprintln!(
                "prebuilt index unavailable ({e}), building from {}",
                settings.bmi_repo
            );
            build_from_bmi_live(client, &settings.bmi_repo).await.ok()
        }
    };

    let ts: Option<Vec<ModEntry>> = match ts_res {
        None => Some(vec![]),
        Some(Ok(ConditionalFetch::Modified {
            data: (data, history),
            etag,
            last_modified,
        })) => {
            new_meta.thunderstore_etag = etag;
            new_meta.thunderstore_last_modified = last_modified;
            let dir = cache_dir.to_path_buf();
            let _ = tokio::task::spawn_blocking(move || save_ts_history_to(&dir, &history)).await;
            Some(data)
        }
        Some(Ok(ConditionalFetch::NotModified)) => {
            if let Some(prev) = &meta {
                new_meta.thunderstore_etag = prev.thunderstore_etag.clone();
                new_meta.thunderstore_last_modified = prev.thunderstore_last_modified.clone();
            }
            resolved_cache.as_ref().map(|c| {
                c.mods
                    .iter()
                    .filter(|m| m.source == Source::Thunderstore)
                    .cloned()
                    .collect()
            })
        }
        Some(Err(_)) => None,
    };

    if bmi.is_none() && ts.as_ref().is_none_or(|t| t.is_empty()) {
        return Err(Error::msg(
            "couldn't reach any mod source. check your internet connection.",
        ));
    }

    let idx = combine(vec![
        bmi.unwrap_or_default(),
        builtin_entries(),
        ts.unwrap_or_default(),
    ]);
    new_meta.generated_at = idx.generated_at;

    let dir = cache_dir.to_path_buf();
    let idx_for_save = idx.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let _ = save_cache_to(&dir, &idx_for_save);
        let _ = save_cache_meta_to(&dir, &new_meta);
    })
    .await;

    Ok(RevalidateResult::Updated(idx))
}

/// Load the full index for the app: prebuilt index.json if reachable, live
/// BMI otherwise, plus Thunderstore. Fails only if every source fails.
pub async fn fetch_all(
    client: &reqwest::Client,
    settings: &crate::config::Settings,
) -> Result<ModIndex> {
    fetch_all_conditional(client, settings, None)
        .await
        .map(RevalidateResult::into_index)
}

/// Full description for a mod page (fetched on demand when the index has none).
pub async fn fetch_description(
    client: &reqwest::Client,
    settings: &crate::config::Settings,
    m: &ModEntry,
) -> Result<String> {
    if let Some(d) = &m.description {
        return Ok(d.clone());
    }
    let url = match m.source {
        Source::Bmi => {
            let dir = m.id.strip_prefix("bmi:").unwrap_or(&m.id);
            if dir.is_empty() || dir.contains(['/', '\\']) || dir == "." || dir == ".." {
                return Err(Error::msg("bad bmi mod id"));
            }
            format!("{}/description.md", bmi_raw_base(&settings.bmi_repo, dir))
        }
        Source::Thunderstore => {
            let full = m.id.strip_prefix("ts:").unwrap_or(&m.id);
            let (owner, name) = full
                .split_once('-')
                .ok_or_else(|| Error::msg("bad thunderstore id"))?;
            let valid = |s: &str| {
                !s.is_empty() && !s.contains(['/', '\\', '?', '#']) && s != "." && s != ".."
            };
            if !valid(owner) || !valid(name) || !valid(&m.version) {
                return Err(Error::msg("bad thunderstore id"));
            }
            let url = format!(
                "https://thunderstore.io/api/experimental/package/{owner}/{name}/{}/readme/",
                m.version
            );
            #[derive(Deserialize)]
            struct Readme {
                markdown: String,
            }
            let r: Readme = client
                .get(url)
                .timeout(REQUEST_TIMEOUT)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            return Ok(r.markdown);
        }
        Source::Github | Source::Url => match m.repo.as_deref().and_then(crate::github::parse_repo)
        {
            Some((o, r)) => format!("https://raw.githubusercontent.com/{o}/{r}/HEAD/README.md"),
            None => return Ok(m.summary.clone()),
        },
        Source::Builtin => return Ok(m.summary.clone()),
    };
    Ok(client
        .get(url)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?)
}

/// Fast O(V + E) version of [`install_plan`] using a prebuilt [`ModLookup`].
pub fn install_plan_with_lookup<'a>(
    lookup: &ModLookup<'a>,
    id: &str,
) -> Result<Vec<&'a ModEntry>> {
    let root = lookup
        .get(id)
        .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
    if root.requires.is_empty() {
        return Ok(vec![root]);
    }
    fn visit<'a>(
        lookup: &ModLookup<'a>,
        m: &'a ModEntry,
        out: &mut Vec<&'a ModEntry>,
        visited: &mut HashSet<&'a str>,
        in_stack: &mut HashSet<&'a str>,
    ) {
        let mid = m.id.as_str();
        if visited.contains(mid) || !in_stack.insert(mid) {
            return;
        }
        for dep in &m.requires {
            // a missing dependency shouldn't block the install; the UI warns about it
            if let Some(dep_entry) = lookup.get(dep) {
                visit(lookup, dep_entry, out, visited, in_stack);
            }
        }
        in_stack.remove(mid);
        visited.insert(mid);
        out.push(m);
    }
    let mut out = Vec::with_capacity(8);
    let mut visited = HashSet::with_capacity(8);
    let mut in_stack = HashSet::with_capacity(8);
    visit(lookup, root, &mut out, &mut visited, &mut in_stack);
    Ok(out)
}

/// Mods that need to be installed (in order) to install `id`, deps first.
pub fn install_plan<'a>(index: &'a ModIndex, id: &str) -> Result<Vec<&'a ModEntry>> {
    let root = index
        .get(id)
        .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
    if root.requires.is_empty() {
        return Ok(vec![root]);
    }

    struct PlanState<'a> {
        index: &'a ModIndex,
        map: Option<HashMap<&'a str, &'a ModEntry>>,
        lookups: usize,
        out: Vec<&'a ModEntry>,
        visited: HashSet<&'a str>,
        in_stack: HashSet<&'a str>,
    }

    impl<'a> PlanState<'a> {
        fn get(&mut self, id: &str) -> Option<&'a ModEntry> {
            if let Some(map) = &self.map {
                return map.get(id).copied();
            }
            self.lookups += 1;
            // Lazily index once a graph needs enough lookups to amortize O(N) map construction.
            if self.lookups > 6 && self.index.mods.len() > 32 {
                let mut map = HashMap::with_capacity(self.index.mods.len());
                for m in &self.index.mods {
                    map.entry(m.id.as_str()).or_insert(m);
                }
                let res = map.get(id).copied();
                self.map = Some(map);
                return res;
            }
            self.index.get(id)
        }

        fn visit(&mut self, m: &'a ModEntry) {
            let mid = m.id.as_str();
            if self.visited.contains(mid) || !self.in_stack.insert(mid) {
                return;
            }
            for dep in &m.requires {
                // a missing dependency shouldn't block the install; the UI warns about it
                if let Some(dep_entry) = self.get(dep) {
                    self.visit(dep_entry);
                }
            }
            self.in_stack.remove(mid);
            self.visited.insert(mid);
            self.out.push(m);
        }
    }

    let mut state = PlanState {
        index,
        map: None,
        lookups: 0,
        out: Vec::with_capacity(8),
        visited: HashSet::with_capacity(8),
        in_stack: HashSet::with_capacity(8),
    };
    state.visit(root);
    Ok(state.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenient_fixes_trailing_commas_and_control_chars() {
        let raw = "{\"a\": \"x\ty\", \"b\": [1,2,],}";
        let v: serde_json::Value = serde_json::from_str(&lenient_json(raw)).unwrap();
        assert_eq!(v["a"], "x y");
        assert_eq!(v["b"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn lenient_keeps_commas_inside_strings() {
        let raw = r#"{"a": "hi,}"}"#;
        let v: serde_json::Value = serde_json::from_str(&lenient_json(raw)).unwrap();
        assert_eq!(v["a"], "hi,}");
    }

    #[test]
    fn bmi_entry_parses_and_gets_deps() {
        let meta = r#"{"title":"Silly Jokers","requires-steamodded":true,"requires-talisman":true,
            "categories":["Joker"],"author":"x","repo":"https://github.com/x/y",
            "downloadURL":"https://example.com/a.zip","version":"1","last-updated":5}"#;
        let m = parse_bmi(
            "o/r",
            "x@Silly",
            meta,
            Some("# Title\n\n> A **fun** mod.\nMore.\n\nNext".into()),
            true,
        )
        .unwrap();
        assert_eq!(m.id, "bmi:x@Silly");
        assert_eq!(m.requires, vec![STEAMODDED_ID, TALISMAN_ID]);
        assert_eq!(m.summary, "A fun mod. More.");
        assert_eq!(
            m.thumbnail_url.as_deref(),
            Some("https://raw.githubusercontent.com/o/r/main/mods/x@Silly/thumbnail.jpg")
        );
    }

    #[test]
    fn thunderstore_parses() {
        let json = r#"[{"name":"Cool_Mod","full_name":"Bob-Cool_Mod","owner":"Bob",
          "date_updated":"2026-01-02T03:04:05.123Z","categories":["Mods"],"is_deprecated":false,
          "versions":[{"description":"hi","icon":"https://x/icon.png","version_number":"1.2.0",
            "dependencies":["Thunderstore-lovely-0.8.0","Steamodded-smods-1.0.0"],
            "download_url":"https://x/d","downloads":7}]},
          {"name":"old","full_name":"A-old","owner":"A","is_deprecated":true,"versions":[]}]"#;
        let mods = parse_thunderstore(json).unwrap();
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].title, "Cool Mod");
        assert_eq!(mods[0].requires, vec!["ts:Steamodded-smods"]);
        assert_eq!(mods[0].updated_at, Some(1767323045));
    }

    #[test]
    fn plan_puts_deps_first_and_skips_cycles() {
        let mk = |id: &str, req: &[&str]| ModEntry {
            id: id.into(),
            source: Source::Builtin,
            title: id.into(),
            author: String::new(),
            summary: String::new(),
            description: None,
            categories: vec![],
            version: "1".into(),
            download_url: String::new(),
            repo: None,
            thumbnail_url: None,
            folder_name: None,
            updated_at: None,
            downloads: None,
            requires: req.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let idx = ModIndex {
            generated_at: 0,
            mods: vec![mk("a", &["b", "missing"]), mk("b", &["c"]), mk("c", &["a"])],
        };
        let plan: Vec<_> = install_plan(&idx, "a")
            .unwrap()
            .iter()
            .map(|m| m.id.clone())
            .collect();
        assert_eq!(plan, vec!["c", "b", "a"]);
    }

    #[test]
    fn entropy_pulls_in_spectrallib_and_steamodded() {
        let smods = ModEntry {
            id: STEAMODDED_ID.into(),
            ..Default::default()
        };
        let idx = combine(vec![vec![smods], builtin_entries()]);
        let plan: Vec<_> = install_plan(&idx, "builtin:entropy")
            .unwrap()
            .into_iter()
            .map(|m| m.id.as_str())
            .collect();
        assert!(plan.contains(&STEAMODDED_ID));
        assert!(plan.contains(&SPECTRALLIB_ID));
        assert_eq!(plan.last(), Some(&"builtin:entropy"));
    }

    #[test]
    fn multiplayer_pulls_in_its_api() {
        let smods = ModEntry {
            id: STEAMODDED_ID.into(),
            ..Default::default()
        };
        let idx = combine(vec![vec![smods], builtin_entries()]);
        let plan: Vec<_> = install_plan(&idx, "builtin:multiplayer")
            .unwrap()
            .into_iter()
            .map(|m| m.id.as_str())
            .collect();
        assert!(plan.contains(&"builtin:multiplayer-api"));
        let ids: std::collections::HashSet<_> =
            builtin_entries().into_iter().map(|m| m.id).collect();
        assert_eq!(ids.len(), builtin_entries().len(), "duplicate builtin ids");
    }

    #[test]
    fn thunderstore_sums_downloads_across_versions_and_skips_nsfw_and_lovely() {
        let json = r#"[
          {"name":"Cool_Mod","full_name":"Bob-Cool_Mod","owner":"Bob",
           "date_updated":"2026-01-02T03:04:05.123Z","categories":["Mods"],
           "versions":[
             {"description":"newest","icon":"https://x/i.png","version_number":"2.0.0",
              "dependencies":["Thunderstore-LOVELY-0.8.0","A-B-1.0.0"],
              "download_url":"https://x/2","downloads":10,"website_url":""},
             {"description":"old","version_number":"1.0.0","dependencies":["Huge-List-1.0.0"],
              "download_url":"https://x/1","downloads":25},
             {"description":"oldest","version_number":"0.1.0","dependencies":[],
              "download_url":"https://x/0","downloads":5}
           ],
           "package_url":"https://thunderstore.io/p/Bob/Cool_Mod/"},
          {"name":"NSFW_Mod","full_name":"X-NSFW","owner":"X","has_nsfw_content":true,
           "versions":[{"version_number":"1.0","download_url":"https://x/n","downloads":1}]},
          {"name":"my_Lovely_patch","full_name":"X-Lovely","owner":"X",
           "versions":[{"version_number":"1.0","download_url":"https://x/l","downloads":1}]}
        ]"#;
        let mods = parse_thunderstore(json).unwrap();
        let mods_bytes = parse_thunderstore_bytes(json.as_bytes()).unwrap();
        assert_eq!(mods, mods_bytes);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].downloads, Some(40));
        assert_eq!(mods[0].version, "2.0.0");
        assert_eq!(mods[0].summary, "newest");
        assert_eq!(
            mods[0].repo.as_deref(),
            Some("https://thunderstore.io/p/Bob/Cool_Mod/")
        );
        assert_eq!(mods[0].requires, vec!["ts:A-B"]);

        let (with_hist, history) = parse_thunderstore_with_history(json.as_bytes()).unwrap();
        assert_eq!(with_hist, mods);
        assert_eq!(history.len(), 1);
        let h = &history["ts:Bob-Cool_Mod"];
        let versions: Vec<_> = h.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(versions, vec!["2.0.0", "1.0.0", "0.1.0"]);
        assert_eq!(h[1].downloads, 25);
    }

    #[test]
    fn ts_history_is_capped_and_round_trips_on_disk() {
        let versions: Vec<String> = (0..(TS_HISTORY_CAP + 10))
            .map(|i| {
                format!(
                    r#"{{"version_number":"1.{i}.0","download_url":"https://x/{i}","downloads":1,
                        "date_created":"2026-01-02T03:04:05Z"}}"#
                )
            })
            .collect();
        let json = format!(
            r#"[{{"name":"M","full_name":"A-M","owner":"A","versions":[{}]}}]"#,
            versions.join(",")
        );
        let (_, history) = parse_thunderstore_with_history(json.as_bytes()).unwrap();
        let h = &history["ts:A-M"];
        assert_eq!(h.len(), TS_HISTORY_CAP);
        assert!(h[0].published_at.is_some());

        let tmp = tempfile::tempdir().unwrap();
        assert!(load_ts_history_from(tmp.path()).is_none());
        save_ts_history_to(tmp.path(), &history).unwrap();
        assert_eq!(load_ts_history_from(tmp.path()).unwrap(), history);
    }

    #[test]
    fn summarize_strips_markdown_and_truncates_utf8_safely() {
        let long = format!("**Bold** `code` {}", "é".repeat(200));
        let s = summarize(&long);
        assert!(s.starts_with("Bold code "));
        assert!(s.ends_with("..."));
        assert_eq!(s.chars().count(), 180);
    }

    #[test]
    fn atomic_cache_roundtrip_and_freshness() {
        let tmp = tempfile::tempdir().unwrap();
        let fresh_idx = ModIndex {
            generated_at: now_unix(),
            mods: builtin_entries(),
        };
        save_cache_to(tmp.path(), &fresh_idx).unwrap();

        // No leftover temp files in cache dir
        let entries: Vec<_> = std::fs::read_dir(tmp.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(entries, vec!["index.json"]);

        let loaded = load_cache_with_freshness_from(tmp.path(), 3600).unwrap();
        assert!(!loaded.is_stale);
        assert_eq!(loaded.index.mods.len(), fresh_idx.mods.len());

        let stale_idx = ModIndex {
            generated_at: now_unix() - 7200,
            mods: fresh_idx.mods.clone(),
        };
        save_cache_to(tmp.path(), &stale_idx).unwrap();
        let loaded_stale = load_cache_with_freshness_from(tmp.path(), 3600).unwrap();
        assert!(loaded_stale.is_stale);
    }

    #[test]
    fn install_plan_with_lookup_matches_linear_on_large_graph() {
        let mut mods = Vec::new();
        for i in 0..50 {
            let requires = if i == 0 {
                vec![]
            } else if i == 1 {
                vec!["m0".into()]
            } else {
                vec![format!("m{}", i - 1), format!("m{}", i - 2), "missing".into()]
            };
            mods.push(ModEntry {
                id: format!("m{i}"),
                requires,
                ..Default::default()
            });
        }
        let idx = ModIndex {
            generated_at: 0,
            mods,
        };
        let lookup = idx.lookup();
        let p1: Vec<&str> = install_plan(&idx, "m49")
            .unwrap()
            .into_iter()
            .map(|m| m.id.as_str())
            .collect();
        let p2: Vec<&str> = install_plan_with_lookup(&lookup, "m49")
            .unwrap()
            .into_iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(p1, p2);
        assert_eq!(p1.len(), 50);
        assert_eq!(p1.first(), Some(&"m0"));
        assert_eq!(p1.last(), Some(&"m49"));
    }

    #[tokio::test]
    async fn conditional_fetch_handles_etag_304_partial_update_and_corrupt_cache() {
        use std::io::Read;
        use std::net::TcpListener;
        use std::sync::atomic::AtomicBool;
        use std::sync::{Arc, Mutex};

        struct MockState {
            idx_etag: String,
            idx_body: String,
            ts_etag: String,
            ts_body: String,
            idx_304s: usize,
            ts_304s: usize,
        }

        let initial_index = serde_json::to_string(&ModIndex {
            generated_at: 100,
            mods: vec![ModEntry {
                id: "bmi:Author@One".into(),
                source: Source::Bmi,
                title: "One".into(),
                version: "1.0".into(),
                ..Default::default()
            }],
        })
        .unwrap();
        let ts_v1 = r#"[{"name":"TsMod","full_name":"Own-TsMod","owner":"Own","versions":[{"version_number":"1.0.0","download_url":"https://x/1","downloads":5}]}]"#;
        let ts_v2 = r#"[{"name":"TsMod","full_name":"Own-TsMod","owner":"Own","versions":[{"version_number":"2.0.0","download_url":"https://x/2","downloads":9}]}]"#;

        let state = Arc::new(Mutex::new(MockState {
            idx_etag: "\"idx-v1\"".into(),
            idx_body: initial_index,
            ts_etag: "\"ts-v1\"".into(),
            ts_body: ts_v1.into(),
            idx_304s: 0,
            ts_304s: 0,
        }));

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let srv_stop = stop.clone();
        let srv_state = state.clone();
        let server = std::thread::spawn(move || {
            while !srv_stop.load(Ordering::Relaxed) {
                let Ok((mut sock, _)) = listener.accept() else {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    continue;
                };
                let _ = sock.set_nonblocking(false);
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|l| l.split_whitespace().nth(1))
                    .unwrap_or("/");
                let inm = req.lines().find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("if-none-match").then(|| v.trim())
                });

                let resp = {
                    let mut s = srv_state.lock().unwrap();
                    if path == "/index.json" {
                        if inm == Some(s.idx_etag.as_str()) {
                            s.idx_304s += 1;
                            format!(
                                "HTTP/1.1 304 Not Modified\r\nETag: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                                s.idx_etag
                            )
                        } else {
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                                s.idx_etag,
                                s.idx_body.len(),
                                s.idx_body
                            )
                        }
                    } else if inm == Some(s.ts_etag.as_str()) {
                        s.ts_304s += 1;
                        format!(
                            "HTTP/1.1 304 Not Modified\r\nETag: {}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            s.ts_etag
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nETag: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            s.ts_etag,
                            s.ts_body.len(),
                            s.ts_body
                        )
                    }
                };
                let _ = sock.write_all(resp.as_bytes());
            }
        });

        let tmp = tempfile::tempdir().unwrap();
        let client = crate::http_client();
        let settings = crate::config::Settings {
            index_url: format!("http://{addr}/index.json"),
            use_thunderstore: true,
            ..Default::default()
        };
        let ts_url = format!("http://{addr}/ts.json");

        // 1. Cold fetch -> 200 OK for both, writes index.json + index-meta.json
        let r1 = fetch_all_conditional_inner(&client, &settings, None, tmp.path(), &ts_url)
            .await
            .unwrap();
        assert!(r1.was_updated());
        let idx1 = r1.into_index();
        assert!(idx1.get("bmi:Author@One").is_some());
        assert_eq!(idx1.get("ts:Own-TsMod").unwrap().version, "1.0.0");

        // 2. Warm conditional fetch -> 304 Not Modified for both
        let r2 = fetch_all_conditional_inner(&client, &settings, Some(&idx1), tmp.path(), &ts_url)
            .await
            .unwrap();
        assert!(!r2.was_updated());
        assert_eq!(state.lock().unwrap().idx_304s, 1);
        assert_eq!(state.lock().unwrap().ts_304s, 1);

        // 3. Partial update: only Thunderstore changes, index.json stays 304
        {
            let mut s = state.lock().unwrap();
            s.ts_etag = "\"ts-v2\"".into();
            s.ts_body = ts_v2.into();
        }
        let r3 = fetch_all_conditional_inner(
            &client,
            &settings,
            Some(r2.index()),
            tmp.path(),
            &ts_url,
        )
        .await
        .unwrap();
        assert!(r3.was_updated());
        let idx3 = r3.into_index();
        assert!(idx3.get("bmi:Author@One").is_some());
        assert_eq!(idx3.get("ts:Own-TsMod").unwrap().version, "2.0.0");
        assert_eq!(state.lock().unwrap().idx_304s, 2);

        // 4. Corrupt disk cache + no in-memory cache -> retries unconditionally and succeeds
        std::fs::write(tmp.path().join(CACHE_FILE), b"{not valid json").unwrap();
        let r4 = fetch_all_conditional_inner(&client, &settings, None, tmp.path(), &ts_url)
            .await
            .unwrap();
        assert!(r4.was_updated());
        assert!(r4.index().get("bmi:Author@One").is_some());
        assert_eq!(r4.index().get("ts:Own-TsMod").unwrap().version, "2.0.0");

        stop.store(true, Ordering::Relaxed);
        let _ = server.join();
    }

    #[test]
    fn lenient_json_strips_utf8_bom() {
        let raw = "\u{feff}{\"id\":\"Mod\",\"main_file\":\"m.lua\"}";
        let v: serde_json::Value = serde_json::from_str(&lenient_json(raw)).unwrap();
        assert_eq!(v["id"], "Mod");
    }

    #[test]
    fn parse_date_validates_bounds_prevents_overflow_and_handles_tz_offset() {
        assert_eq!(parse_date("2026-01-02T03:04:05Z"), Some(1767323045));
        assert_eq!(parse_date("2026-01-02T05:04:05+02:00"), Some(1767323045));
        assert_eq!(parse_date("2026-01-01T22:04:05-05:00"), Some(1767323045));
        assert_eq!(parse_date("999999999999999999-01-01T00:00:00Z"), None);
        assert_eq!(parse_date("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_date("2026-02-30T00:00:00Z"), None);
        assert_eq!(parse_date("2026-01-01T25:00:00Z"), None);
    }

    #[test]
    fn thunderstore_saturates_download_sum_and_bmi_base_encodes_special_chars() {
        let json = format!(
            r#"[{{"name":"Big","full_name":"A-Big","owner":"A","versions":[
                {{"version_number":"1.0.1","download_url":"https://x/1","downloads":{}}},
                {{"version_number":"1.0.0","download_url":"https://x/0","downloads":5}}
            ]}}]"#,
            u64::MAX
        );
        let mods = parse_thunderstore(&json).unwrap();
        assert_eq!(mods[0].downloads, Some(u64::MAX));
        assert_eq!(
            bmi_raw_base("o/r", "Author@Mod #1?"),
            "https://raw.githubusercontent.com/o/r/main/mods/Author@Mod%20%231%3F"
        );
    }

    #[test]
    fn install_plan_handles_self_dep_and_diamond_deps() {
        let mk = |id: &str, req: &[&str]| ModEntry {
            id: id.into(),
            requires: req.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let idx = ModIndex {
            generated_at: 0,
            mods: vec![
                mk("a", &["a", "b", "c"]),
                mk("b", &["d"]),
                mk("c", &["d"]),
                mk("d", &[]),
            ],
        };
        let plan: Vec<_> = install_plan(&idx, "a")
            .unwrap()
            .into_iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(plan, vec!["d", "b", "c", "a"]);
        let lookup = idx.lookup();
        let via_lookup: Vec<_> = install_plan_with_lookup(&lookup, "a")
            .unwrap()
            .into_iter()
            .map(|m| m.id.as_str())
            .collect();
        assert_eq!(via_lookup, plan);
    }
}

/// Repeatable microbenchmarks for index parsing, disk caching, dependency resolution,
/// manifest scanning, GitHub URL/asset helpers, and modpack hot paths.
/// Run with: `cargo test -p mm-core --release run_all_benchmarks -- --ignored --nocapture`
#[cfg(test)]
mod perf_bench {
    use super::*;
    use std::collections::HashSet;
    use std::hint::black_box;
    use std::time::{Duration, Instant};

    fn median_us(mut samples: Vec<Duration>) -> f64 {
        samples.sort();
        let mid = samples.len() / 2;
        samples[mid].as_secs_f64() * 1_000_000.0
    }

    fn bench_fn<F: FnMut()>(warmup: usize, iters: usize, mut f: F) -> f64 {
        for _ in 0..warmup {
            f();
        }
        let mut samples = Vec::with_capacity(iters);
        for _ in 0..iters {
            let t0 = Instant::now();
            f();
            samples.push(t0.elapsed());
        }
        median_us(samples)
    }

    fn synthetic_thunderstore_json(num_pkgs: usize, versions_per_pkg: usize) -> String {
        let mut s = String::with_capacity(num_pkgs * versions_per_pkg * 320);
        s.push('[');
        for i in 0..num_pkgs {
            if i > 0 {
                s.push(',');
            }
            let deprecated = i % 15 == 0;
            let nsfw = i % 25 == 1;
            let name = if i % 40 == 2 {
                format!("Lovely_Helper_{i}")
            } else {
                format!("Cool_Balatro_Mod_{i}")
            };
            let owner = format!("Author{}", i % 80);
            let full = format!("{owner}-{name}");
            s.push_str(&format!(
                r#"{{"name":"{name}","full_name":"{full}","owner":"{owner}","date_updated":"2026-03-{:02}T{:02}:{:02}:05.123Z","categories":["Mods","Content"],"is_deprecated":{deprecated},"has_nsfw_content":{nsfw},"package_url":"https://thunderstore.io/c/balatro/p/{owner}/{name}/","versions":["#,
                (i % 28) + 1,
                i % 24,
                i % 60
            ));
            for v in 0..versions_per_pkg {
                if v > 0 {
                    s.push(',');
                }
                let maj = versions_per_pkg - v;
                s.push_str(&format!(
                    r#"{{"description":"Adds {maj} custom jokers, decks, blinds and mechanics to Balatro for mod {i}.","icon":"https://gcdn.thunderstore.io/live/repository/icons/{full}-{maj}.0.0.png","version_number":"{maj}.0.0","dependencies":["Thunderstore-lovely-0.8.0","Steamodded-smods-1.0.0","Author0-Cool_Balatro_Mod_0-1.0.0"],"download_url":"https://thunderstore.io/package/download/{owner}/{name}/{maj}.0.0/","downloads":{},"website_url":"https://github.com/{owner}/{name}"}}"#,
                    (v + 1) * 17 + i
                ));
            }
            s.push_str("]}");
        }
        s.push(']');
        s
    }

    fn synthetic_bmi_inputs(n: usize) -> Vec<(String, String, String)> {
        (0..n)
            .map(|i| {
                let dir = format!("Author{}@Mod_{i}", i % 120);
                let meta = if i % 20 == 0 {
                    // 5% with trailing comma + control char
                    format!(
                        "{{\"title\":\"Mod\tTitle {i}\",\"requires-steamodded\":true,\"requires-talisman\":{},\"categories\":[\"Content\",\"Joker\",],\"author\":\"Author{}\",\"repo\":\"https://github.com/Author{}/Mod_{i}\",\"downloadURL\":\"https://github.com/Author{}/Mod_{i}/archive/refs/heads/main.zip\",\"version\":\"1.0.{i}\",\"folderName\":\"Mod_{i}\",\"last-updated\":{},}}",
                        i % 4 == 0,
                        i % 120,
                        i % 120,
                        i % 120,
                        1_700_000_000 + i as i64
                    )
                } else {
                    format!(
                        "{{\"title\":\"Mod Title {i}\",\"requires-steamodded\":true,\"requires-talisman\":{},\"categories\":[\"Content\",\"Joker\"],\"author\":\"Author{}\",\"repo\":\"https://github.com/Author{}/Mod_{i}\",\"downloadURL\":\"https://github.com/Author{}/Mod_{i}/archive/refs/heads/main.zip\",\"version\":\"1.0.{i}\",\"folderName\":\"Mod_{i}\",\"last-updated\":{}}}",
                        i % 4 == 0,
                        i % 120,
                        i % 120,
                        i % 120,
                        1_700_000_000 + i as i64
                    )
                };
                let desc = format!(
                    "# Mod Title {i}\n\n![banner](https://example.com/img.png)\n\n> A **fantastic** `Balatro` mod adding dozens of new jokers, tarots, spectral cards, vouchers, decks, and wild synergies to keep every run fresh and exciting for hundreds of hours!\nSecond line of paragraph.\n\n## Installation\nInstall via manager."
                );
                (dir, meta, desc)
            })
            .collect()
    }

    fn synthetic_mod_index(n: usize) -> ModIndex {
        let mut mods = Vec::with_capacity(n + 2);
        mods.push(ModEntry {
            id: STEAMODDED_ID.into(),
            source: Source::Bmi,
            title: "Steamodded".into(),
            author: "Steamodded".into(),
            summary: "Mod loader".into(),
            categories: vec!["API".into()],
            version: "1.0.0".into(),
            download_url: "https://github.com/Steamodded/smods/archive/refs/heads/main.zip".into(),
            repo: Some("https://github.com/Steamodded/smods".into()),
            folder_name: Some("smods".into()),
            mod_ids: vec!["Steamodded".into()],
            ..Default::default()
        });
        mods.push(ModEntry {
            id: TALISMAN_ID.into(),
            source: Source::Builtin,
            title: "Amulet (Talisman)".into(),
            author: "frostice482".into(),
            summary: "Big numbers".into(),
            categories: vec!["API".into()],
            version: "main".into(),
            download_url: "https://github.com/frostice482/amulet/archive/refs/heads/main.zip"
                .into(),
            repo: Some("https://github.com/frostice482/amulet".into()),
            folder_name: Some("Talisman".into()),
            requires: vec![STEAMODDED_ID.into()],
            mod_ids: vec!["Amulet".into(), "Talisman".into(), "cdataman".into()],
            ..Default::default()
        });
        for i in 0..n {
            let source = match i % 3 {
                0 => Source::Bmi,
                1 => Source::Github,
                _ => Source::Thunderstore,
            };
            let id = match source {
                Source::Bmi => format!("bmi:Author{}@Mod_{i}", i % 100),
                Source::Github => format!("gh:Author{}/Mod_{i}", i % 100),
                _ => format!("ts:Author{}-Mod_{i}", i % 100),
            };
            let mut requires = vec![STEAMODDED_ID.to_string()];
            if (2..25).contains(&i) {
                requires.push(mods[i].id.clone());
                if i >= 4 {
                    requires.push(mods[i - 1].id.clone());
                }
            } else if i % 5 == 0 {
                requires.push(TALISMAN_ID.to_string());
            }
            mods.push(ModEntry {
                id,
                source,
                title: format!("Super Mod {i}"),
                author: format!("Author{}", i % 100),
                summary: format!("A great mod number {i} for Balatro."),
                categories: vec!["Content".into(), "Joker".into()],
                version: format!("1.{}.0", i % 20),
                download_url: format!(
                    "https://github.com/Author{}/Mod_{i}/releases/download/v1.0/Mod_{i}-1.0.zip",
                    i % 100
                ),
                repo: Some(format!("https://github.com/Author{}/Mod_{i}", i % 100)),
                thumbnail_url: Some(format!("https://example.com/thumb/{i}.jpg")),
                folder_name: Some(format!("ModFolder_{i}")),
                updated_at: Some(1_700_000_000 + i as i64),
                downloads: Some((i as u64 + 1) * 42),
                requires,
                mod_ids: if i % 2 == 0 {
                    vec![format!("ModId_{i}")]
                } else {
                    vec![]
                },
                deps: vec![
                    "Steamodded (>=1.0.0)".into(),
                    format!("ModId_{} (>=1.0)", (i + 10) % n),
                ],
                ..Default::default()
            });
        }
        ModIndex {
            generated_at: 1_750_000_000,
            mods,
        }
    }

    #[test]
    #[ignore]
    fn run_all_benchmarks() {
        // 1. Thunderstore JSON parsing (600 pkgs x 15 versions = 9000 versions)
        let ts_json = synthetic_thunderstore_json(600, 15);
        let ts_us = bench_fn(2, 15, || {
            let res = parse_thunderstore(black_box(&ts_json)).unwrap();
            black_box(res.len());
        });

        // 2. BMI meta + description parsing (1000 entries)
        let bmi_inputs = synthetic_bmi_inputs(1000);
        let bmi_us = bench_fn(2, 15, || {
            let mut count = 0usize;
            for (dir, meta, desc) in &bmi_inputs {
                if parse_bmi("o/r", dir, meta, Some(desc.clone()), true).is_some() {
                    count += 1;
                }
            }
            black_box(count);
        });

        // 3. Combine (1200 entries with duplicates)
        let idx_1000 = synthetic_mod_index(1000);
        let part_a = idx_1000.mods[..600].to_vec();
        let part_b = idx_1000.mods[520..1002].to_vec();
        let part_c = builtin_entries();
        let combine_us = bench_fn(2, 30, || {
            let c = combine(vec![part_a.clone(), part_c.clone(), part_b.clone()]);
            black_box(c.mods.len());
        });

        // 4. Disk cache save + load (1000-mod ModIndex)
        let tmp = tempfile::tempdir().unwrap();
        let cache_file = tmp.path().join("index.json");
        let cache_save_us = bench_fn(2, 15, || {
            let bytes = serde_json::to_vec(&idx_1000).unwrap();
            std::fs::write(&cache_file, bytes).unwrap();
        });
        let cache_load_us = bench_fn(2, 15, || {
            let b = std::fs::read(&cache_file).unwrap();
            let loaded: ModIndex = serde_json::from_slice(&b).unwrap();
            black_box(loaded.mods.len());
        });

        // 5. Dependency resolution on 1000-mod index
        let lookup_queries: Vec<String> = (0..100)
            .map(|i| match i % 5 {
                0 => format!("ModId_{}", (i * 10) % 1000),
                1 => format!("Super Mod {}", (i * 9 + 1) % 1000),
                2 => format!("ModFolder_{}", (i * 7 + 1) % 1000),
                3 => "Talisman".to_string(),
                _ => format!("NonExistentMod_{i}"),
            })
            .collect();
        let find_by_id_us = bench_fn(1, 10, || {
            let mut hits = 0usize;
            for q in &lookup_queries {
                if crate::manifest::find_by_mod_id(&idx_1000, q).is_some() {
                    hits += 1;
                }
            }
            black_box(hits);
        });

        let dep_batches: Vec<Vec<String>> = (0..50)
            .map(|i| {
                vec![
                    "Steamodded (>=1.0.0)".into(),
                    "Lovely (>=0.8)".into(),
                    format!("ModId_{} (>=1.0)", (i * 16) % 1000),
                    format!("Super Mod {} | ModFolder_{}", (i * 11 + 1) % 1000, (i * 13 + 1) % 1000),
                    "Talisman | Amulet".into(),
                    format!("ModId_{}", (i * 18 + 2) % 1000),
                    format!("MissingDep_{i}"),
                    format!("ModFolder_{} (>=2.0)", (i * 17 + 1) % 1000),
                ]
            })
            .collect();
        let have: HashSet<String> = ["steamodded".to_string()].into();
        let check_deps_us = bench_fn(1, 10, || {
            let mut total = 0usize;
            for deps in &dep_batches {
                let r = crate::manifest::check_deps(deps, &have, &idx_1000);
                total += r.install.len() + r.missing.len();
            }
            black_box(total);
        });

        let plan_targets: Vec<&str> = (0..100)
            .map(|i| idx_1000.mods[2 + (i % 24)].id.as_str())
            .collect();
        let install_plan_us = bench_fn(2, 20, || {
            let mut total = 0usize;
            for id in &plan_targets {
                let p = install_plan(&idx_1000, id).unwrap();
                total += p.len();
            }
            black_box(total);
        });

        // 6. Manifest scanning (30 folders x 40 dummy files)
        let mods_tmp = tempfile::tempdir().unwrap();
        let mut installed_mods = Vec::new();
        for i in 0..30 {
            let folder = format!("InstalledMod_{i}");
            let dir = mods_tmp.path().join(&folder);
            std::fs::create_dir_all(&dir).unwrap();
            for j in 0..40 {
                std::fs::write(dir.join(format!("file_{j:02}.lua")), "return {}").unwrap();
            }
            std::fs::write(dir.join("package.json"), r#"{"name":"ignored"}"#).unwrap();
            if i % 2 == 0 {
                std::fs::write(
                    dir.join("mod.json"),
                    format!(
                        r#"{{"id":"InstMod_{i}","name":"Installed {i}","main_file":"main.lua","dependencies":["Steamodded"]}}"#
                    ),
                )
                .unwrap();
            } else {
                let sub = dir.join("nested");
                std::fs::create_dir_all(&sub).unwrap();
                std::fs::write(
                    sub.join("mod.json"),
                    format!(
                        r#"{{"id":"InstMod_{i}","name":"Installed {i}","main_file":"main.lua","dependencies":["Steamodded"]}}"#
                    ),
                )
                .unwrap();
            }
            installed_mods.push(crate::install::InstalledMod {
                folder,
                path: dir,
                enabled: true,
                marker: None,
            });
        }
        let manifest_scan_us = bench_fn(1, 10, || {
            let names = crate::manifest::installed_names(&installed_mods);
            black_box(names.len());
        });

        // 7. GitHub hot paths (1000 URLs + 1000 asset picks)
        let urls: Vec<String> = (0..1000)
            .map(|i| match i % 4 {
                0 => format!("https://github.com/Owner{i}/Repo_{i}/releases/download/v1.0/Mod-{i}.zip"),
                1 => format!("https://github.com/Owner{i}/Repo_{i}/archive/refs/heads/main.zip"),
                2 => format!("https://github.com/Owner{i}/Repo_{i}/releases/latest/download/mod.zip"),
                _ => format!("https://cdn.example.com/mods/mod_{i}.zip"),
            })
            .collect();
        let assets: Vec<crate::github::Asset> = (0..10)
            .map(|i| crate::github::Asset {
                name: if i == 7 {
                    "CoolMod-1.5.zip".into()
                } else if i % 2 == 0 {
                    format!("Asset{i}-1.5.tar.gz")
                } else {
                    format!("Other{i}-1.5.ZIP")
                },
                browser_download_url: format!("https://example.com/a{i}"),
            })
            .collect();
        let github_us = bench_fn(2, 30, || {
            let mut hits = 0usize;
            for u in &urls {
                if crate::github::repo_key(u).is_some() {
                    hits += 1;
                }
                let k = crate::github::classify_download(u);
                if k != crate::github::DownloadKind::Other {
                    hits += 1;
                }
            }
            for _ in 0..1000 {
                if crate::github::pick_asset(&assets, "CoolMod-1.4.zip").is_some() {
                    hits += 1;
                }
            }
            black_box(hits);
        });

        // 8. Modpack hot paths (100-mod pack)
        let pack = crate::modpack::Modpack::new(
            "Big Benchmark Pack",
            (0..100)
                .map(|i| crate::modpack::PackMod {
                    id: idx_1000.mods[2 + i * 9].id.clone(),
                    title: idx_1000.mods[2 + i * 9].title.clone(),
                    version: Some("1.0.0".into()),
                })
                .collect(),
        );
        let code = crate::modpack::to_code(&pack).unwrap();
        let pack_encode_us = bench_fn(2, 30, || {
            let c = crate::modpack::to_code(&pack).unwrap();
            black_box(c.len());
        });
        let pack_parse_us = bench_fn(2, 30, || {
            let p = crate::modpack::parse(&code).unwrap();
            black_box(p.mods.len());
        });
        let pack_resolve_us = bench_fn(2, 30, || {
            let mut resolved = 0usize;
            for pm in &pack.mods {
                if crate::modpack::resolve(&idx_1000, pm).is_some() {
                    resolved += 1;
                }
            }
            black_box(resolved);
        });

        // 9. New indexed O(1) lookup helpers & atomic cache API
        let lookup_build_us = bench_fn(2, 30, || {
            let l = idx_1000.lookup();
            black_box(l.contains(STEAMODDED_ID));
        });
        let lookup = idx_1000.lookup();
        let find_by_id_lookup_us = bench_fn(2, 30, || {
            let mut hits = 0usize;
            for q in &lookup_queries {
                if lookup.find_by_mod_id(q).is_some() {
                    hits += 1;
                }
            }
            black_box(hits);
        });
        let check_deps_lookup_us = bench_fn(2, 30, || {
            let mut total = 0usize;
            for deps in &dep_batches {
                let r = crate::manifest::check_deps_with_lookup(deps, &have, &lookup);
                total += r.install.len() + r.missing.len();
            }
            black_box(total);
        });
        let install_plan_lookup_us = bench_fn(2, 30, || {
            let mut total = 0usize;
            for id in &plan_targets {
                let p = install_plan_with_lookup(&lookup, id).unwrap();
                total += p.len();
            }
            black_box(total);
        });
        let pack_resolve_lookup_us = bench_fn(2, 30, || {
            let mut resolved = 0usize;
            for pm in &pack.mods {
                if crate::modpack::resolve_with_lookup(&lookup, pm).is_some() {
                    resolved += 1;
                }
            }
            black_box(resolved);
        });
        let atomic_save_us = bench_fn(2, 15, || {
            save_cache_to(tmp.path(), &idx_1000).unwrap();
        });
        let atomic_load_us = bench_fn(2, 15, || {
            let c = load_cache_with_freshness_from(tmp.path(), 3600).unwrap();
            black_box(c.index.mods.len());
        });

        println!("=== MM-CORE BENCHMARK RESULTS (median, microseconds) ===");
        println!("parse_thunderstore (600 pkgs x 15 vers, {:.2} MB): {:.1} us ({:.2} ms)", ts_json.len() as f64 / 1_048_576.0, ts_us, ts_us / 1000.0);
        println!("parse_bmi + summarize (1000 entries): {:.1} us ({:.2} ms)", bmi_us, bmi_us / 1000.0);
        println!("combine (1200 entries w/ dups): {:.1} us ({:.2} ms)", combine_us, combine_us / 1000.0);
        println!("cache_save (1000 mods): {:.1} us ({:.2} ms)", cache_save_us, cache_save_us / 1000.0);
        println!("cache_load (1000 mods): {:.1} us ({:.2} ms)", cache_load_us, cache_load_us / 1000.0);
        println!("find_by_mod_id (100 queries on 1000 mods): {:.1} us ({:.2} ms)", find_by_id_us, find_by_id_us / 1000.0);
        println!("check_deps (50 x 8 deps on 1000 mods): {:.1} us ({:.2} ms)", check_deps_us, check_deps_us / 1000.0);
        println!("install_plan (100 plans on 1000 mods): {:.1} us ({:.2} ms)", install_plan_us, install_plan_us / 1000.0);
        println!("installed_names + find_manifest (30 dirs x 40 files): {:.1} us ({:.2} ms)", manifest_scan_us, manifest_scan_us / 1000.0);
        println!("github hot paths (1000 urls + 1000 pick_asset): {:.1} us ({:.2} ms)", github_us, github_us / 1000.0);
        println!("modpack to_code (100 mods): {:.1} us ({:.2} ms)", pack_encode_us, pack_encode_us / 1000.0);
        println!("modpack parse (100 mods): {:.1} us ({:.2} ms)", pack_parse_us, pack_parse_us / 1000.0);
        println!("modpack resolve (100 mods on 1000-mod index): {:.1} us ({:.2} ms)", pack_resolve_us, pack_resolve_us / 1000.0);
        println!("--- Indexed ModLookup & Atomic Cache API ---");
        println!("ModLookup::new (1000 mods): {:.1} us ({:.2} ms)", lookup_build_us, lookup_build_us / 1000.0);
        println!("ModLookup::find_by_mod_id (100 queries): {:.1} us ({:.2} ms)", find_by_id_lookup_us, find_by_id_lookup_us / 1000.0);
        println!("check_deps_with_lookup (50 x 8 deps): {:.1} us ({:.2} ms)", check_deps_lookup_us, check_deps_lookup_us / 1000.0);
        println!("install_plan_with_lookup (100 plans): {:.1} us ({:.2} ms)", install_plan_lookup_us, install_plan_lookup_us / 1000.0);
        println!("modpack::resolve_with_lookup (100 mods): {:.1} us ({:.2} ms)", pack_resolve_lookup_us, pack_resolve_lookup_us / 1000.0);
        println!("save_cache_to atomic (1000 mods): {:.1} us ({:.2} ms)", atomic_save_us, atomic_save_us / 1000.0);
        println!("load_cache_with_freshness_from (1000 mods): {:.1} us ({:.2} ms)", atomic_load_us, atomic_load_us / 1000.0);
    }
}
