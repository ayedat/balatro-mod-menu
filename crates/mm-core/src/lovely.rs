//! Installing, updating and removing Lovely, the injector Steamodded and most
//! mods need. Releases: https://github.com/ethangreen-dev/lovely-injector/releases

use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::game::Platform;
use crate::{Error, Result};

const REPO: &str = "https://github.com/ethangreen-dev/lovely-injector";
/// Dlls lovely has shipped as on windows, newest first. Older releases used
/// `version.dll`; newer ones use `winmm.dll`.
const WINDOWS_DLLS: &[&str] = &["winmm.dll", "version.dll"];

/// Steam launch option the Proton build needs so the game loads lovely's dll.
pub fn linux_launch_option(dll: &str) -> String {
    let name = dll.trim_end_matches(".dll");
    format!("WINEDLLOVERRIDES=\"{name}=n,b\" %command%")
}

#[derive(Serialize, Clone, Debug)]
pub struct LovelyStatus {
    pub installed: bool,
    /// Version we installed, if this app installed it (`v0.9.0`).
    pub version: Option<String>,
    /// Extra step the user has to do themselves, if any.
    pub note: Option<String>,
    /// Text the user should paste into steam's launch options (linux).
    pub launch_option: Option<String>,
}

const MAC_FILES: &[&str] = &["liblovely.dylib", "run_lovely_macos.sh"];

/// The windows dll lovely is installed as in `game_dir`, if any.
fn installed_dll(game_dir: &Path) -> Option<&'static str> {
    WINDOWS_DLLS
        .iter()
        .copied()
        .find(|d| game_dir.join(d).exists())
}

fn note(platform: Platform) -> Option<String> {
    match platform {
        Platform::Windows => None,
        Platform::Linux => {
            Some("one more step: paste this into Balatro's launch options in steam.".into())
        }
        Platform::Macos => Some(
            "start the game with run_lovely_macos.sh in the game folder (not through steam)."
                .into(),
        ),
    }
}

// ---------------------------------------------------------------------------
// Which version is installed. Lovely itself doesn't say, so we remember the
// version we put in each game folder.
// ---------------------------------------------------------------------------

fn versions_path() -> PathBuf {
    crate::config::settings_path().with_file_name("lovely.json")
}

fn load_versions() -> HashMap<String, String> {
    std::fs::read(versions_path())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn save_version(game_dir: &Path, version: Option<&str>) {
    let mut v = load_versions();
    let key = game_dir.to_string_lossy().to_string();
    match version {
        Some(ver) => v.insert(key, ver.to_string()),
        None => v.remove(&key),
    };
    let p = versions_path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(json) = serde_json::to_vec_pretty(&v) {
        let _ = std::fs::write(p, json);
    }
}

pub fn status(platform: Platform, game_dir: &Path) -> LovelyStatus {
    let dll = installed_dll(game_dir);
    let installed = match platform {
        Platform::Macos => game_dir.join(MAC_FILES[0]).exists(),
        _ => dll.is_some(),
    };
    let version = installed
        .then(|| load_versions().remove(&game_dir.to_string_lossy().to_string()))
        .flatten();
    LovelyStatus {
        installed,
        version,
        note: installed.then(|| note(platform)).flatten(),
        launch_option: (installed && platform == Platform::Linux)
            .then(|| linux_launch_option(dll.unwrap_or(WINDOWS_DLLS[0]))),
    }
}

// ---------------------------------------------------------------------------
// Downloading
// ---------------------------------------------------------------------------

fn asset(platform: Platform) -> &'static str {
    match platform {
        Platform::Macos if cfg!(target_arch = "aarch64") => "lovely-aarch64-apple-darwin.tar.gz",
        Platform::Macos => "lovely-x86_64-apple-darwin.tar.gz",
        // linux runs the windows build through proton
        _ => "lovely-x86_64-pc-windows-msvc.zip",
    }
}

/// `https://github.com/o/r/releases/tag/v0.9.0` -> `v0.9.0`
pub fn tag_from_url(url: &str) -> Option<String> {
    let tag = url
        .split("/releases/tag/")
        .nth(1)?
        .split(['?', '#', '/'])
        .next()?;
    (!tag.is_empty()).then(|| tag.to_string())
}

/// Newest lovely release tag. Follows github's `releases/latest` redirect,
/// which doesn't count against the API rate limit.
pub async fn latest_version(client: &reqwest::Client) -> Result<String> {
    let resp = client
        .get(format!("{REPO}/releases/latest"))
        .send()
        .await?
        .error_for_status()?;
    tag_from_url(resp.url().as_str())
        .ok_or_else(|| Error::msg("couldn't tell which lovely version is newest"))
}

fn friendly(e: std::io::Error, what: &str) -> Error {
    if e.kind() == std::io::ErrorKind::PermissionDenied {
        Error::msg(format!(
            "can't {what} while Balatro is open. close the game and try again."
        ))
    } else {
        e.into()
    }
}

/// Pull the files we want out of a release archive into `game_dir`.
pub fn unpack(platform: Platform, archive: &[u8], game_dir: &Path) -> Result<()> {
    let mac = platform == Platform::Macos;
    let wanted: &[&str] = if mac { MAC_FILES } else { WINDOWS_DLLS };
    let mut got: Vec<String> = Vec::new();
    let mut save = |name: &str, data: Vec<u8>| -> Result<()> {
        let base = Path::new(name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if wanted.contains(&base) {
            let out = game_dir.join(base);
            std::fs::write(&out, data).map_err(|e| friendly(e, "install lovely"))?;
            #[cfg(unix)]
            if base.ends_with(".sh") {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755))?;
            }
            got.push(base.to_string());
        }
        Ok(())
    };
    if asset(platform).ends_with(".zip") {
        let mut z = zip::ZipArchive::new(Cursor::new(archive))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let name = f.name()?.to_string();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            save(&name, buf)?;
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(Cursor::new(archive)));
        for e in t.entries()? {
            let mut e = e?;
            let name = e.path()?.to_string_lossy().to_string();
            let mut buf = Vec::new();
            e.read_to_end(&mut buf)?;
            save(&name, buf)?;
        }
    }
    let complete = if mac {
        got.len() == MAC_FILES.len()
    } else {
        got.len() == 1
    };
    if !complete {
        return Err(Error::msg(
            "the lovely download didn't have the files we expected",
        ));
    }
    if !mac {
        // an old lovely dll left next to the new one would load lovely twice
        for old in WINDOWS_DLLS.iter().filter(|d| !got.iter().any(|g| g == *d)) {
            let p = game_dir.join(old);
            if p.exists() {
                std::fs::remove_file(&p).map_err(|e| friendly(e, "update lovely"))?;
            }
        }
    }
    Ok(())
}

/// Install or update to the newest lovely.
pub async fn install(
    client: &reqwest::Client,
    platform: Platform,
    game_dir: &Path,
) -> Result<LovelyStatus> {
    if !game_dir.exists() {
        return Err(Error::msg(
            "can't find the game folder. set it in settings first.",
        ));
    }
    let tag = latest_version(client).await.ok();
    let url = match &tag {
        Some(t) => format!("{REPO}/releases/download/{t}/{}", asset(platform)),
        None => format!("{REPO}/releases/latest/download/{}", asset(platform)),
    };
    let bytes = crate::install::download(client, &url).await?;
    unpack(platform, &bytes, game_dir)?;
    save_version(game_dir, tag.as_deref());
    Ok(status(platform, game_dir))
}

/// Take lovely out of the game folder (mods stop loading; the game runs vanilla).
pub fn uninstall(platform: Platform, game_dir: &Path) -> Result<LovelyStatus> {
    let files: &[&str] = if platform == Platform::Macos {
        MAC_FILES
    } else {
        WINDOWS_DLLS
    };
    for f in files {
        let p = game_dir.join(f);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| friendly(e, "remove lovely"))?;
        }
    }
    save_version(game_dir, None);
    Ok(status(platform, game_dir))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn unpacks_and_removes_windows_zip() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file("version.dll", zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"dll").unwrap();
            z.finish().unwrap();
        }
        let tmp = tempfile::tempdir().unwrap();
        unpack(Platform::Windows, buf.get_ref(), tmp.path()).unwrap();
        assert!(status(Platform::Windows, tmp.path()).installed);
        let s = uninstall(Platform::Windows, tmp.path()).unwrap();
        assert!(!s.installed);
        assert!(!tmp.path().join("version.dll").exists());
    }

    fn zip_with(name: &str) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            z.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(b"dll").unwrap();
            z.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn handles_winmm_and_replaces_old_version_dll() {
        let tmp = tempfile::tempdir().unwrap();
        unpack(Platform::Linux, &zip_with("version.dll"), tmp.path()).unwrap();
        assert_eq!(
            status(Platform::Linux, tmp.path()).launch_option.as_deref(),
            Some("WINEDLLOVERRIDES=\"version=n,b\" %command%")
        );
        unpack(Platform::Linux, &zip_with("winmm.dll"), tmp.path()).unwrap();
        assert!(!tmp.path().join("version.dll").exists());
        assert_eq!(
            status(Platform::Linux, tmp.path()).launch_option.as_deref(),
            Some("WINEDLLOVERRIDES=\"winmm=n,b\" %command%")
        );
        assert!(!uninstall(Platform::Linux, tmp.path()).unwrap().installed);
        assert!(!tmp.path().join("winmm.dll").exists());
    }

    #[test]
    fn rejects_archive_without_dll() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(unpack(Platform::Windows, &zip_with("readme.txt"), tmp.path()).is_err());
    }

    #[test]
    fn reads_tag_from_redirect() {
        assert_eq!(
            tag_from_url("https://github.com/ethangreen-dev/lovely-injector/releases/tag/v0.9.0")
                .as_deref(),
            Some("v0.9.0")
        );
        assert_eq!(
            tag_from_url("https://github.com/ethangreen-dev/lovely-injector/releases"),
            None
        );
    }
}
