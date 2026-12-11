//! Loading the mod list from the community index and Thunderstore.

use std::path::Path;
use std::time::Duration;

use futures::{StreamExt, stream};
use serde::Deserialize;

use crate::model::{ModEntry, ModIndex, Source, now_unix};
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
    let mut out = String::with_capacity(raw.len());
    let mut in_str = false;
    let mut escaped = false;
    for c in raw.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_str = false;
            } else if (c as u32) < 0x20 {
                out.push(' ');
                continue;
            }
            out.push(c);
            continue;
        }
        if c == '"' {
            in_str = true;
        }
        if c == '}' || c == ']' {
            // drop a trailing comma before this closer
            let trimmed = out.trim_end().len();
            if out[..trimmed].ends_with(',') {
                out.truncate(trimmed - 1);
            }
        }
        out.push(c);
    }
    out
}

/// First real paragraph of a markdown description, for cards.
pub fn summarize(md: &str) -> String {
    let mut para = String::new();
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
        para.push_str(l);
    }
    let clean: String = para.replace("**", "").replace('`', "");
    if clean.chars().count() > 180 {
        let cut: String = clean.chars().take(177).collect();
        format!("{}...", cut.trim_end())
    } else {
        clean
    }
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
    let m: BmiMeta = serde_json::from_str(&lenient_json(meta)).ok()?;
    let mut requires = Vec::new();
    if m.requires_steamodded {
        requires.push(STEAMODDED_ID.to_string());
    }
    if m.requires_talisman {
        requires.push(TALISMAN_ID.to_string());
    }
    let base = bmi_raw_base(repo, dir);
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
        thumbnail_url: has_thumb.then(|| format!("{base}/thumbnail.jpg")),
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
    versions: Vec<TsVersion>,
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
}

/// "Owner-Name-1.2.3" -> "Owner-Name"
fn ts_dep_name(dep: &str) -> &str {
    dep.rsplit_once('-').map(|(a, _)| a).unwrap_or(dep)
}

/// We install Lovely ourselves, so dependencies on it are dropped.
fn is_lovely(name: &str) -> bool {
    name.to_ascii_lowercase().contains("lovely")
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

/// Rough RFC3339 -> unix seconds, good enough for sorting.
pub fn parse_date(s: &str) -> Option<i64> {
    let s = s.trim();
    let (date, time) = s.split_once(['T', 't'])?;
    let mut d = date.split('-').map(|x| x.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    if d.next().is_some()
        || !(1..=9999).contains(&y)
        || !(1..=12).contains(&m)
        || !(1..=days_in_month(y, m)).contains(&day)
    {
        return None;
    }
    let hms = time.get(..8)?;
    let mut t = hms.split(':').map(|x| x.parse::<i64>().ok());
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    if t.next().is_some() || !(0..=23).contains(&hh) || !(0..=59).contains(&mm) || !(0..=60).contains(&ss) {
        return None;
    }
    // Parse optional fractional seconds and timezone offset (`Z` or `±HH:MM`).
    let mut rest = &time[8..];
    if let Some(after_dot) = rest.strip_prefix('.') {
        let digits = after_dot.bytes().take_while(u8::is_ascii_digit).count();
        rest = &after_dot[digits..];
    }
    let tz_offset_secs: i64 = if rest.is_empty() || rest.eq_ignore_ascii_case("z") {
        0
    } else {
        let sign = rest
            .as_bytes()
            .first()
            .copied()
            .filter(|&b| b == b'+' || b == b'-')?;
        let off = &rest[1..];
        let (oh, om) = off.split_once(':')?;
        let oh: i64 = oh.parse().ok()?;
        let om: i64 = om.parse().ok()?;
        if !(0..=23).contains(&oh) || !(0..=59).contains(&om) {
            return None;
        }
        let secs = oh * 3600 + om * 60;
        if sign == b'+' { secs } else { -secs }
    };
    // days from civil (Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era.checked_mul(146097)?.checked_add(doe)?.checked_sub(719468)?;
    days.checked_mul(86400)?
        .checked_add(hh * 3600 + mm * 60 + ss)?
        .checked_sub(tz_offset_secs)
}

pub fn parse_thunderstore(json: &str) -> Result<Vec<ModEntry>> {
    let pkgs: Vec<TsPackage> = serde_json::from_str(json)?;
    let mut out = Vec::new();
    for p in pkgs {
        if p.is_deprecated || p.has_nsfw_content || is_lovely(&p.name) {
            continue;
        }
        let Some(v) = p.versions.first() else {
            continue;
        };
        let requires = v
            .dependencies
            .iter()
            .map(|d| ts_dep_name(d))
            .filter(|d| !is_lovely(d))
            .map(|d| format!("ts:{d}"))
            .collect();
        out.push(ModEntry {
            id: format!("ts:{}", p.full_name),
            source: Source::Thunderstore,
            title: p.name.replace('_', " "),
            author: p.owner,
            summary: v.description.clone(),
            description: None,
            categories: p.categories,
            version: v.version_number.clone(),
            download_url: v.download_url.clone(),
            repo: v
                .website_url
                .clone()
                .filter(|s| !s.is_empty())
                .or(p.package_url),
            thumbnail_url: v.icon.clone(),
            folder_name: Some(p.full_name.clone()),
            updated_at: parse_date(&p.date_updated),
            downloads: Some(
                p.versions
                    .iter()
                    .fold(0u64, |acc, v| acc.saturating_add(v.downloads)),
            ),
            requires,
            ..Default::default()
        });
    }
    Ok(out)
}

pub async fn fetch_thunderstore(client: &reqwest::Client) -> Result<Vec<ModEntry>> {
    let text = client
        .get(THUNDERSTORE_URL)
        .timeout(REQUEST_TIMEOUT)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    parse_thunderstore(&text)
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
    let mut seen = std::collections::HashSet::new();
    let mut mods = Vec::new();
    for m in parts.into_iter().flatten() {
        if seen.insert(m.id.clone()) {
            mods.push(m);
        }
    }
    ModIndex {
        generated_at: now_unix(),
        mods,
    }
}

/// Load the full index for the app: prebuilt index.json if reachable, live
/// BMI otherwise, plus Thunderstore. Fails only if every source fails.
pub async fn fetch_all(
    client: &reqwest::Client,
    settings: &crate::config::Settings,
) -> Result<ModIndex> {
    let prebuilt = async {
        let r = client
            .get(&settings.index_url)
            .timeout(REQUEST_TIMEOUT)
            .send()
            .await?
            .error_for_status()?;
        Ok::<_, Error>(r.json::<ModIndex>().await?.mods)
    };
    let ts = async {
        if settings.use_thunderstore {
            fetch_thunderstore(client).await.ok()
        } else {
            Some(vec![])
        }
    };
    let (prebuilt, ts) = tokio::join!(prebuilt, ts);

    let bmi = match prebuilt {
        Ok(m) => Some(m),
        Err(e) => {
            eprintln!(
                "prebuilt index unavailable ({e}), building from {}",
                settings.bmi_repo
            );
            build_from_bmi_live(client, &settings.bmi_repo).await.ok()
        }
    };
    if bmi.is_none() && ts.as_ref().is_none_or(|t| t.is_empty()) {
        return Err(Error::msg(
            "couldn't reach any mod source. check your internet connection.",
        ));
    }
    Ok(combine(vec![
        bmi.unwrap_or_default(),
        builtin_entries(),
        ts.unwrap_or_default(),
    ]))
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

// ---------------------------------------------------------------------------
// Cache
// ---------------------------------------------------------------------------

pub fn load_cache() -> Option<ModIndex> {
    let b = std::fs::read(crate::config::cache_dir().join("index.json")).ok()?;
    serde_json::from_slice(&b).ok()
}

pub fn save_cache(index: &ModIndex) -> Result<()> {
    let dir = crate::config::cache_dir();
    std::fs::create_dir_all(&dir)?;
    let data = serde_json::to_vec(index)?;
    let target = dir.join("index.json");
    let tmp = dir.join(format!("index.json.tmp-{}", std::process::id()));
    std::fs::write(&tmp, &data)?;
    if std::fs::rename(&tmp, &target).is_err() {
        // On Windows rename fails if the target already exists in some cases.
        let _ = std::fs::remove_file(&target);
        if let Err(e) = std::fs::rename(&tmp, &target) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.into());
        }
    }
    Ok(())
}

/// Mods that need to be installed (in order) to install `id`, deps first.
pub fn install_plan<'a>(index: &'a ModIndex, id: &str) -> Result<Vec<&'a ModEntry>> {
    fn visit<'a>(
        index: &'a ModIndex,
        id: &str,
        out: &mut Vec<&'a ModEntry>,
        stack: &mut Vec<String>,
    ) -> Result<()> {
        if out.iter().any(|m| m.id == id) || stack.iter().any(|s| s == id) {
            return Ok(());
        }
        let m = index
            .get(id)
            .ok_or_else(|| Error::msg(format!("can't find {id} in the mod list")))?;
        stack.push(id.to_string());
        for dep in &m.requires {
            // a missing dependency shouldn't block the install; the UI warns about it
            if index.get(dep).is_some() {
                visit(index, dep, out, stack)?;
            }
        }
        stack.pop();
        out.push(m);
        Ok(())
    }
    let mut out = Vec::new();
    visit(index, id, &mut out, &mut Vec::new())?;
    Ok(out)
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
    }
}
