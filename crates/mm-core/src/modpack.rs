//! Modpacks: a named list of mods you can save, share as a code or file, and
//! install in one go.

use std::borrow::Cow;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use crate::install::InstalledMod;
use crate::model::{ModEntry, ModIndex, ModLookup, now_unix};
use crate::{Error, Result};

pub const FORMAT: &str = "balatro-mod-menu/modpack@1";
/// Share codes start with this so we can tell them apart from random text.
pub const CODE_PREFIX: &str = "BMM1-";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PackMod {
    /// Index id (`bmi:...`, `ts:...`) or `url:...` for mods added from a link.
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Modpack {
    #[serde(default = "format")]
    pub format: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub created_at: i64,
    pub mods: Vec<PackMod>,
}

fn format() -> String {
    FORMAT.into()
}

impl Modpack {
    pub fn new(name: &str, mods: Vec<PackMod>) -> Self {
        Self {
            format: FORMAT.into(),
            name: name.into(),
            description: String::new(),
            author: String::new(),
            created_at: now_unix(),
            mods,
        }
    }
}

/// A pack from what's installed right now. Hand-installed mods (no record of
/// where they came from) can't be shared, so they're returned separately.
pub fn from_installed(
    name: &str,
    installed: &[InstalledMod],
    only_enabled: bool,
) -> (Modpack, Vec<String>) {
    let mut mods = Vec::with_capacity(installed.len());
    let mut skipped = Vec::new();
    for m in installed.iter().filter(|m| !only_enabled || m.enabled) {
        match &m.marker {
            Some(mk) => mods.push(PackMod {
                id: mk.id.clone(),
                title: mk.title.clone(),
                version: Some(mk.version.clone()),
            }),
            None => skipped.push(m.folder.clone()),
        }
    }
    (Modpack::new(name, mods), skipped)
}

// ---------------------------------------------------------------------------
// Share codes: deflated json, base64url, with a prefix. Short enough to paste
// in discord for a normal pack.
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct SlimPackMod<'a> {
    id: &'a str,
    title: &'a str,
}

#[derive(Serialize)]
struct SlimModpack<'a> {
    format: &'a str,
    name: &'a str,
    description: &'a str,
    author: &'a str,
    created_at: i64,
    mods: Vec<SlimPackMod<'a>>,
}

pub fn to_code(pack: &Modpack) -> Result<String> {
    // Borrow directly from `pack` (zero String clones) and stream JSON straight
    // into the deflate encoder without an intermediate JSON Vec<u8>.
    let slim = SlimModpack {
        format: &pack.format,
        name: &pack.name,
        description: &pack.description,
        author: &pack.author,
        created_at: pack.created_at,
        mods: pack
            .mods
            .iter()
            .map(|m| SlimPackMod {
                id: &m.id,
                title: &m.title,
            })
            .collect(),
    };
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    serde_json::to_writer(&mut enc, &slim)?;
    let compressed = enc.finish()?;
    let mut out = String::with_capacity(CODE_PREFIX.len() + (compressed.len() * 4).div_ceil(3));
    out.push_str(CODE_PREFIX);
    URL_SAFE_NO_PAD.encode_string(&compressed, &mut out);
    Ok(out)
}

/// Read a share code or a pack file's text.
pub fn parse(text: &str) -> Result<Modpack> {
    let t = text.trim();
    let pack: Modpack = if let Some(code) = t.strip_prefix(CODE_PREFIX) {
        let bytes = if code.is_ascii() && !code.bytes().any(|b| b.is_ascii_whitespace()) {
            URL_SAFE_NO_PAD.decode(code.as_bytes())
        } else {
            let clean: String = code.chars().filter(|c| !c.is_whitespace()).collect();
            URL_SAFE_NO_PAD.decode(clean.as_bytes())
        }
        .map_err(|_| Error::msg("that share code is broken or cut off"))?;
        let mut json = Vec::with_capacity(bytes.len().saturating_mul(2));
        flate2::read::DeflateDecoder::new(&bytes[..])
            .take(5 * 1024 * 1024)
            .read_to_end(&mut json)
            .map_err(|_| Error::msg("that share code is broken or cut off"))?;
        serde_json::from_slice(&json)?
    } else if t.starts_with('{') {
        serde_json::from_str(t).map_err(|_| Error::msg("that file isn't a modpack"))?
    } else {
        return Err(Error::msg(
            "paste a modpack code (starts with BMM1-) or pick a modpack file",
        ));
    };
    if pack.mods.is_empty() {
        return Err(Error::msg("that modpack has no mods in it"));
    }
    Ok(pack)
}

fn resolve_url_mod(id: &str) -> Option<ModEntry> {
    let url = id.strip_prefix("url:")?;
    if url.starts_with("https://") {
        crate::install::entry_from_url(url).ok()
    } else {
        let full = format!("https://{url}");
        crate::install::entry_from_url(&full).ok()
    }
}

/// Turn a pack entry into something installable.
pub fn resolve<'a>(index: &'a ModIndex, m: &PackMod) -> Option<Cow<'a, ModEntry>> {
    if let Some(e) = index.get(&m.id) {
        return Some(Cow::Borrowed(e));
    }
    resolve_url_mod(&m.id).map(Cow::Owned)
}

/// O(1) version of [`resolve`] using a prebuilt [`ModLookup`].
pub fn resolve_with_lookup<'a>(lookup: &ModLookup<'a>, m: &PackMod) -> Option<Cow<'a, ModEntry>> {
    if let Some(e) = lookup.get(&m.id) {
        return Some(Cow::Borrowed(e));
    }
    resolve_url_mod(&m.id).map(Cow::Owned)
}

// ---------------------------------------------------------------------------
// Saved packs on disk
// ---------------------------------------------------------------------------

pub fn packs_dir() -> PathBuf {
    crate::config::settings_path().with_file_name("modpacks")
}

fn file_name(name: &str) -> String {
    let mut clean = String::with_capacity(name.len() + 5);
    for c in name.chars() {
        if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
            clean.push(c);
        } else {
            clean.push('_');
        }
    }
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return "modpack.json".into();
    }
    if trimmed.len() == clean.len() {
        clean.push_str(".json");
        clean
    } else {
        let mut out = String::with_capacity(trimmed.len() + 5);
        out.push_str(trimmed);
        out.push_str(".json");
        out
    }
}

pub fn list_in(dir: &Path) -> Vec<Modpack> {
    let mut out: Vec<Modpack> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| {
            let fname = e.file_name();
            Path::new(&fname).extension().is_some_and(|x| x == "json")
        })
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    out.sort_by_key(|p| std::cmp::Reverse(p.created_at));
    out
}

pub fn save_in(dir: &Path, pack: &Modpack) -> Result<PathBuf> {
    if pack.name.trim().is_empty() {
        return Err(Error::msg("give the modpack a name"));
    }
    let p = dir.join(file_name(&pack.name));
    crate::index::atomic_write_json(&p, pack, true)?;
    Ok(p)
}

pub fn delete_in(dir: &Path, name: &str) -> Result<()> {
    let p = dir.join(file_name(name));
    if p.exists() {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// Write a pack file somewhere the user can find it (Downloads) and return its path.
pub fn export_file(pack: &Modpack) -> Result<PathBuf> {
    let dir = dirs::download_dir()
        .or_else(dirs::home_dir)
        .ok_or_else(|| Error::msg("can't find your downloads folder"))?;
    let base = file_name(&pack.name).trim_end_matches(".json").to_string();
    let p = dir.join(format!("{base}.bmmpack"));
    std::fs::write(&p, serde_json::to_vec_pretty(pack)?)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack() -> Modpack {
        Modpack::new(
            "Cryptid run",
            vec![
                PackMod {
                    id: "builtin:cryptid".into(),
                    title: "Cryptid".into(),
                    version: Some("main".into()),
                },
                PackMod {
                    id: "url:github.com/a/b".into(),
                    title: "b".into(),
                    version: None,
                },
            ],
        )
    }

    #[test]
    fn code_round_trip() {
        let code = to_code(&pack()).unwrap();
        assert!(code.starts_with(CODE_PREFIX));
        let back = parse(&format!("  {code}\n")).unwrap();
        assert_eq!(back.name, "Cryptid run");
        assert_eq!(back.mods.len(), 2);
        assert_eq!(back.mods[0].version, None);
        assert!(parse("BMM1-garbage!!").is_err());
        assert!(parse("hello").is_err());
    }

    #[test]
    fn file_round_trip_and_storage() {
        let tmp = tempfile::tempdir().unwrap();
        save_in(tmp.path(), &pack()).unwrap();
        let list = list_in(tmp.path());
        assert_eq!(
            list,
            vec![pack()]
                .into_iter()
                .map(|mut p| {
                    p.created_at = list[0].created_at;
                    p
                })
                .collect::<Vec<_>>()
        );
        let text = std::fs::read_to_string(tmp.path().join("Cryptid run.json")).unwrap();
        assert_eq!(parse(&text).unwrap().mods.len(), 2);
        delete_in(tmp.path(), "Cryptid run").unwrap();
        assert!(list_in(tmp.path()).is_empty());
    }

    #[test]
    fn resolves_url_mods() {
        let idx = ModIndex::default();
        let e = resolve(&idx, &pack().mods[1]).unwrap();
        assert_eq!(e.download_url, "https://github.com/a/b/archive/HEAD.zip");
        assert!(resolve(&idx, &pack().mods[0]).is_none());
    }

    #[test]
    fn resolve_with_lookup_and_multiline_code() {
        let idx = ModIndex {
            generated_at: 0,
            mods: crate::index::builtin_entries(),
        };
        let lookup = idx.lookup();
        let p = pack();
        assert_eq!(
            resolve_with_lookup(&lookup, &p.mods[0]).map(|m| m.id.clone()),
            resolve(&idx, &p.mods[0]).map(|m| m.id.clone())
        );
        assert_eq!(
            resolve_with_lookup(&lookup, &p.mods[1]).map(|m| m.download_url.clone()),
            resolve(&idx, &p.mods[1]).map(|m| m.download_url.clone())
        );
        let code = to_code(&p).unwrap();
        let split = format!("{}\n  {}", &code[..12], &code[12..]);
        let back = parse(&split).unwrap();
        assert_eq!(back.name, p.name);
        assert_eq!(back.mods.len(), p.mods.len());
    }
}
