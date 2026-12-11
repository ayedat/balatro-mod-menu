//! Modpacks: a named list of mods you can save, share as a code or file, and
//! install in one go.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};

use crate::install::InstalledMod;
use crate::model::{ModEntry, ModIndex, now_unix};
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
    let mut mods = Vec::new();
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

pub fn to_code(pack: &Modpack) -> Result<String> {
    // the code only needs what's required to install it again
    let slim = Modpack {
        mods: pack
            .mods
            .iter()
            .map(|m| PackMod {
                version: None,
                ..m.clone()
            })
            .collect(),
        ..pack.clone()
    };
    let json = serde_json::to_vec(&slim)?;
    let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    enc.write_all(&json)?;
    Ok(format!(
        "{CODE_PREFIX}{}",
        URL_SAFE_NO_PAD.encode(enc.finish()?)
    ))
}

const MAX_PACK_BYTES: usize = 5 * 1024 * 1024;

/// Read a share code or a pack file's text.
pub fn parse(text: &str) -> Result<Modpack> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text).trim();
    if text.len() > MAX_PACK_BYTES * 2 {
        return Err(Error::msg("that modpack is too large"));
    }
    let pack: Modpack = if let Some(code) = t.strip_prefix(CODE_PREFIX) {
        let clean: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let clean = clean.trim_end_matches('=');
        if clean.len() > MAX_PACK_BYTES * 2 {
            return Err(Error::msg("that modpack is too large"));
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(clean)
            .map_err(|_| Error::msg("that share code is broken or cut off"))?;
        let mut json = Vec::new();
        flate2::read::DeflateDecoder::new(&bytes[..])
            .take((MAX_PACK_BYTES + 1) as u64)
            .read_to_end(&mut json)
            .map_err(|_| Error::msg("that share code is broken or cut off"))?;
        if json.len() > MAX_PACK_BYTES {
            return Err(Error::msg("that modpack is too large"));
        }
        serde_json::from_slice(&json)
            .map_err(|_| Error::msg("that share code is broken or cut off"))?
    } else if t.starts_with('{') {
        if t.len() > MAX_PACK_BYTES {
            return Err(Error::msg("that modpack is too large"));
        }
        serde_json::from_str(t).map_err(|_| Error::msg("that file isn't a modpack"))?
    } else {
        return Err(Error::msg(
            "paste a modpack code (starts with BMM1-) or pick a modpack file",
        ));
    };
    if pack.format != FORMAT {
        return Err(Error::msg("that modpack uses an unsupported format"));
    }
    if pack.name.trim().is_empty() {
        return Err(Error::msg("that modpack has no name"));
    }
    if pack.mods.is_empty() {
        return Err(Error::msg("that modpack has no mods in it"));
    }
    if pack.mods.iter().any(|m| m.id.trim().is_empty()) {
        return Err(Error::msg("that modpack contains an invalid mod entry"));
    }
    Ok(pack)
}

/// Turn a pack entry into something installable.
pub fn resolve<'a>(index: &'a ModIndex, m: &PackMod) -> Option<std::borrow::Cow<'a, ModEntry>> {
    if let Some(e) = index.get(&m.id) {
        return Some(std::borrow::Cow::Borrowed(e));
    }
    let url = m.id.strip_prefix("url:")?.trim();
    if url.is_empty()
        || url.starts_with('/')
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }
    let url = if url.starts_with("https://") {
        url.to_string()
    } else if url.contains(':') {
        return None;
    } else {
        format!("https://{url}")
    };
    crate::install::entry_from_url(&url)
        .ok()
        .map(std::borrow::Cow::Owned)
}

// ---------------------------------------------------------------------------
// Saved packs on disk
// ---------------------------------------------------------------------------

pub fn packs_dir() -> PathBuf {
    crate::config::settings_path().with_file_name("modpacks")
}

fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .take(100)
        .collect();
    let clean = clean.trim();
    let stem = if clean.is_empty() {
        "modpack".to_string()
    } else if crate::is_windows_reserved_name(clean) {
        format!("_{clean}")
    } else {
        clean.to_string()
    };
    format!("{stem}.json")
}

pub fn list_in(dir: &Path) -> Vec<Modpack> {
    let mut out: Vec<Modpack> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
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
    crate::write_atomic(&p, &serde_json::to_vec_pretty(pack)?)?;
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
    let fname = file_name(&pack.name);
    let base = fname.strip_suffix(".json").unwrap_or(&fname);
    let p = dir.join(format!("{base}.bmmpack"));
    crate::write_atomic(&p, &serde_json::to_vec_pretty(pack)?)?;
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
    fn rejects_decompression_bomb_and_oversized_json() {
        // 6 MiB of valid JSON compresses to a few KB as a BMM1- share code.
        let mut bomb = String::with_capacity(6 * 1024 * 1024 + 128);
        bomb.push_str(r#"{"name":"bomb","description":""#);
        bomb.extend(std::iter::repeat_n('a', 6 * 1024 * 1024));
        bomb.push_str(r#"","mods":[{"id":"bmi:a@b","title":"B"}]}"#);
        let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        enc.write_all(bomb.as_bytes()).unwrap();
        let code = format!("{CODE_PREFIX}{}", URL_SAFE_NO_PAD.encode(enc.finish().unwrap()));
        let err = parse(&code).unwrap_err().to_string();
        assert!(
            err.contains("too large"),
            "expected size limit error, got: {err}"
        );
        let json_err = parse(&bomb).unwrap_err().to_string();
        assert!(
            json_err.contains("too large"),
            "expected size limit error for json, got: {json_err}"
        );
    }

    #[test]
    fn validates_pack_fields_format_and_accepts_bom() {
        assert!(parse(r#"{"format":"balatro-mod-menu/modpack@99","name":"x","mods":[{"id":"a","title":"a"}]}"#).is_err());
        assert!(parse(r#"{"name":"   ","mods":[{"id":"a","title":"a"}]}"#).is_err());
        assert!(parse(r#"{"name":"ok","mods":[{"id":"  ","title":"a"}]}"#).is_err());
        let bom_pack = "\u{feff}{\"name\":\"ok\",\"mods\":[{\"id\":\"bmi:a@b\",\"title\":\"B\"}]}";
        assert_eq!(parse(bom_pack).unwrap().name, "ok");
    }

    #[test]
    fn resolve_rejects_non_https_and_malformed_urls() {
        let idx = ModIndex::default();
        for bad in [
            "url:http://evil.com/mod.zip",
            "url:ftp://evil.com/mod.zip",
            "url:javascript:alert(1)/a.zip",
            "url:   ",
            "url:/etc/passwd.zip",
        ] {
            let pm = PackMod {
                id: bad.into(),
                title: "Bad".into(),
                version: None,
            };
            assert!(resolve(&idx, &pm).is_none(), "should reject {bad}");
        }
        let ok = PackMod {
            id: "url:https://example.com/mod.zip".into(),
            title: "Ok".into(),
            version: None,
        };
        assert_eq!(
            resolve(&idx, &ok).unwrap().download_url,
            "https://example.com/mod.zip"
        );
    }

    #[test]
    fn saves_windows_reserved_and_long_pack_names_safely() {
        let tmp = tempfile::tempdir().unwrap();
        let reserved = Modpack::new("CON", pack().mods);
        let saved = save_in(tmp.path(), &reserved).unwrap();
        assert!(saved.exists());
        assert_ne!(
            saved.file_name().unwrap().to_string_lossy().to_ascii_uppercase(),
            "CON.JSON"
        );
        assert_eq!(list_in(tmp.path()).len(), 1);
        delete_in(tmp.path(), "CON").unwrap();
        assert!(list_in(tmp.path()).is_empty());

        let long_name = "a".repeat(300);
        let long_pack = Modpack::new(&long_name, pack().mods);
        let saved_long = save_in(tmp.path(), &long_pack).unwrap();
        assert!(saved_long.exists());
        assert!(saved_long.file_name().unwrap().len() <= 120);
        delete_in(tmp.path(), &long_name).unwrap();
        assert!(list_in(tmp.path()).is_empty());
    }
}
