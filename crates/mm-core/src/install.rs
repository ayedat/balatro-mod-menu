//! Installing, listing, toggling and removing mods in the Mods folder.
//!
//! Each mod we install gets a small `.mm.json` marker so we know where it came
//! from and which version it is. Mods the user dropped in by hand show up too,
//! just without that info. Disabling uses Steamodded's own `.lovelyignore`
//! file, so it matches what the in-game mod menu does.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{ModEntry, Source, now_unix};
use crate::{Error, Result};

pub const MARKER: &str = ".mm.json";
pub const IGNORE: &str = ".lovelyignore";
/// Folders in Mods that aren't mods.
const NOT_MODS: &[&str] = &["lovely", ".mm-tmp"];

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Marker {
    pub id: String,
    pub title: String,
    pub version: String,
    pub source: Source,
    pub installed_at: i64,
}

#[derive(Serialize, Clone, Debug)]
pub struct InstalledMod {
    pub folder: String,
    pub path: PathBuf,
    pub enabled: bool,
    /// Set when this app installed it.
    pub marker: Option<Marker>,
}

impl InstalledMod {
    pub fn id(&self) -> Option<&str> {
        self.marker.as_ref().map(|m| m.id.as_str())
    }
}

/// Folder name to install a mod into.
pub fn folder_name_for(m: &ModEntry) -> String {
    let raw = m.folder_name.clone().unwrap_or_else(|| m.title.clone());
    let clean: String = raw
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | ' ' | '.') { c } else { '_' })
        .collect();
    let clean = clean.trim().trim_matches('.').to_string();
    if clean.is_empty() { "mod".into() } else { clean }
}

pub async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let r = client.get(url).send().await?.error_for_status()?;
    Ok(r.bytes().await?.to_vec())
}

/// Unpack a zip safely into `dest` (no paths escaping it).
fn extract_zip(bytes: &[u8], dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(rel) = f.enclosed_name() else { continue };
        if rel.components().any(|c| c.as_os_str() == "__MACOSX") {
            continue;
        }
        let out = dest.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut buf = Vec::with_capacity(f.size() as usize);
            f.read_to_end(&mut buf)?;
            std::fs::write(&out, buf)?;
        }
    }
    Ok(())
}

/// Github "download zip" archives wrap everything in one folder (`repo-main/`).
/// Walk down through single wrapper folders to the real mod root.
fn mod_root(dir: &Path) -> Result<PathBuf> {
    let mut cur = dir.to_path_buf();
    loop {
        let entries: Vec<_> = std::fs::read_dir(&cur)?
            .filter_map(|e| e.ok())
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .collect();
        if entries.len() == 1 && entries[0].path().is_dir() {
            cur = entries[0].path();
        } else {
            return Ok(cur);
        }
    }
}

/// Install a downloaded zip as `mods_dir/<folder>`, replacing what's there.
/// Keeps the enabled/disabled state of an existing install.
pub fn install_zip(mods_dir: &Path, folder: &str, bytes: &[u8], marker: &Marker) -> Result<PathBuf> {
    std::fs::create_dir_all(mods_dir)?;
    let tmp = mods_dir.join(".mm-tmp").join(format!("{}-{}", now_unix(), std::process::id()));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    std::fs::create_dir_all(&tmp)?;
    let result = (|| {
        extract_zip(bytes, &tmp)?;
        let root = mod_root(&tmp)?;
        if std::fs::read_dir(&root)?.next().is_none() {
            return Err(Error::msg("the download was empty"));
        }
        let target = mods_dir.join(folder);
        let was_disabled = target.join(IGNORE).exists();
        if target.exists() {
            std::fs::remove_dir_all(&target)?;
        }
        std::fs::rename(&root, &target)?;
        std::fs::write(target.join(MARKER), serde_json::to_vec_pretty(marker)?)?;
        if was_disabled {
            std::fs::write(target.join(IGNORE), b"")?;
        }
        Ok(target)
    })();
    let _ = std::fs::remove_dir_all(mods_dir.join(".mm-tmp"));
    result
}

/// Download and install one mod.
pub async fn install_mod(client: &reqwest::Client, mods_dir: &Path, m: &ModEntry) -> Result<PathBuf> {
    let bytes = download(client, &m.download_url).await?;
    let marker = Marker {
        id: m.id.clone(),
        title: m.title.clone(),
        version: m.version.clone(),
        source: m.source,
        installed_at: now_unix(),
    };
    let folder = existing_folder(mods_dir, &m.id).unwrap_or_else(|| folder_name_for(m));
    let mods_dir = mods_dir.to_path_buf();
    tokio::task::spawn_blocking(move || install_zip(&mods_dir, &folder, &bytes, &marker))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

/// If this mod id is already installed, its folder (so updates land in place).
fn existing_folder(mods_dir: &Path, id: &str) -> Option<String> {
    list_installed(mods_dir).ok()?.into_iter().find(|m| m.id() == Some(id)).map(|m| m.folder)
}

pub fn list_installed(mods_dir: &Path) -> Result<Vec<InstalledMod>> {
    if !mods_dir.exists() {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    for e in std::fs::read_dir(mods_dir)? {
        let e = e?;
        let folder = e.file_name().to_string_lossy().to_string();
        if !e.path().is_dir() || folder.starts_with('.') || NOT_MODS.contains(&folder.to_ascii_lowercase().as_str()) {
            continue;
        }
        let marker = std::fs::read(e.path().join(MARKER)).ok().and_then(|b| serde_json::from_slice(&b).ok());
        out.push(InstalledMod { enabled: !e.path().join(IGNORE).exists(), path: e.path(), folder, marker });
    }
    out.sort_by_key(|m| m.folder.to_lowercase());
    Ok(out)
}

/// Make sure `path` is a direct child of `mods_dir` before touching it.
fn checked(mods_dir: &Path, folder: &str) -> Result<PathBuf> {
    let p = mods_dir.join(folder);
    let ok = !folder.is_empty()
        && !folder.contains(['/', '\\'])
        && folder != ".."
        && folder != "."
        && p.parent() == Some(mods_dir)
        && p.is_dir();
    if ok { Ok(p) } else { Err(Error::msg(format!("{folder} isn't a mod folder"))) }
}

pub fn set_enabled(mods_dir: &Path, folder: &str, enabled: bool) -> Result<()> {
    let p = checked(mods_dir, folder)?.join(IGNORE);
    if enabled {
        if p.exists() {
            std::fs::remove_file(p)?;
        }
    } else {
        std::fs::write(p, b"")?;
    }
    Ok(())
}

pub fn uninstall(mods_dir: &Path, folder: &str) -> Result<()> {
    std::fs::remove_dir_all(checked(mods_dir, folder)?)?;
    Ok(())
}

/// Is something that satisfies this dependency already there? Handles hand-installed
/// copies of the big ones too (a `smods` folder counts as Steamodded, etc).
pub fn is_satisfied(installed: &[InstalledMod], dep: &ModEntry) -> bool {
    let folder = folder_name_for(dep).to_lowercase();
    let aliases: &[&str] = match dep.id.as_str() {
        crate::index::STEAMODDED_ID => &["smods", "steamodded"],
        crate::index::TALISMAN_ID => &["talisman"],
        _ => &[],
    };
    installed.iter().any(|m| {
        let f = m.folder.to_lowercase();
        m.id() == Some(dep.id.as_str())
            || f == folder
            || aliases.iter().any(|a| f == *a || f.starts_with(&format!("{a}-")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn zip_with(files: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, body) in files {
                z.start_file(*name, opts).unwrap();
                z.write_all(body.as_bytes()).unwrap();
            }
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    fn marker() -> Marker {
        Marker { id: "bmi:a@b".into(), title: "B".into(), version: "1".into(), source: Source::Bmi, installed_at: 0 }
    }

    #[test]
    fn strips_github_wrapper_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("Repo-main/main.lua", "x"), ("Repo-main/assets/1x/a.png", "y")]);
        let p = install_zip(tmp.path(), "Cool", &z, &marker()).unwrap();
        assert!(p.join("main.lua").exists());
        assert!(p.join("assets/1x/a.png").exists());
        assert!(p.join(MARKER).exists());
        assert!(!tmp.path().join(".mm-tmp").exists());
    }

    #[test]
    fn flat_zip_installs_as_is() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("manifest.json", "{}"), ("main.lua", "x")]);
        let p = install_zip(tmp.path(), "Flat", &z, &marker()).unwrap();
        assert!(p.join("main.lua").exists());
    }

    #[test]
    fn reinstall_keeps_disabled_state_and_list_sees_it() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("m/main.lua", "x")]);
        install_zip(tmp.path(), "M", &z, &marker()).unwrap();
        set_enabled(tmp.path(), "M", false).unwrap();
        install_zip(tmp.path(), "M", &z, &marker()).unwrap();
        std::fs::create_dir_all(tmp.path().join("lovely")).unwrap();
        std::fs::create_dir_all(tmp.path().join("HandInstalled")).unwrap();
        let list = list_installed(tmp.path()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].folder, "M");
        assert!(!list[1].enabled);
        assert_eq!(list[1].id(), Some("bmi:a@b"));
        assert!(list[0].marker.is_none());
    }

    #[test]
    fn refuses_to_touch_paths_outside_mods() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(uninstall(tmp.path(), "..").is_err());
        assert!(uninstall(tmp.path(), "a/../..").is_err());
        assert!(set_enabled(tmp.path(), "nope", false).is_err());
    }

    #[test]
    fn zip_slip_is_ignored() {
        let tmp = tempfile::tempdir().unwrap();
        let z = zip_with(&[("../evil.lua", "x"), ("ok/main.lua", "y")]);
        let p = install_zip(&tmp.path().join("Mods"), "Ok", &z, &marker()).unwrap();
        assert!(p.join("main.lua").exists());
        assert!(!tmp.path().join("evil.lua").exists());
    }
}
