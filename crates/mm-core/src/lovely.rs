//! Installing Lovely, the injector Steamodded and most mods need.
//! Releases: https://github.com/ethangreen-dev/lovely-injector/releases

use std::io::{Cursor, Read};
use std::path::Path;

use serde::Serialize;

use crate::game::Platform;
use crate::{Error, Result};

const RELEASES: &str = "https://github.com/ethangreen-dev/lovely-injector/releases/latest/download";

#[derive(Serialize, Clone, Debug)]
pub struct LovelyStatus {
    pub installed: bool,
    /// Extra step the user has to do themselves, if any.
    pub note: Option<String>,
}

fn files(platform: Platform) -> &'static [&'static str] {
    match platform {
        Platform::Macos => &["liblovely.dylib", "run_lovely_macos.sh"],
        _ => &["version.dll"],
    }
}

fn note(platform: Platform) -> Option<String> {
    match platform {
        Platform::Windows => None,
        Platform::Linux => Some(
            "in steam, set Balatro's launch options to: WINEDLLOVERRIDES=\"version=n,b\" %command%"
                .into(),
        ),
        Platform::Macos => Some(
            "start the game with run_lovely_macos.sh in the game folder (not through steam)."
                .into(),
        ),
    }
}

pub fn status(platform: Platform, game_dir: &Path) -> LovelyStatus {
    let installed = game_dir.join(files(platform)[0]).exists();
    LovelyStatus {
        installed,
        note: installed.then(|| note(platform)).flatten(),
    }
}

fn asset(platform: Platform) -> &'static str {
    match platform {
        Platform::Macos if cfg!(target_arch = "aarch64") => "lovely-aarch64-apple-darwin.tar.gz",
        Platform::Macos => "lovely-x86_64-apple-darwin.tar.gz",
        // linux runs the windows build through proton
        _ => "lovely-x86_64-pc-windows-msvc.zip",
    }
}

/// Pull the files we want out of a release archive into `game_dir`.
pub fn unpack(platform: Platform, archive: &[u8], game_dir: &Path) -> Result<()> {
    let wanted = files(platform);
    let mut got = 0;
    let mut save = |name: &str, data: Vec<u8>| -> Result<()> {
        let base = Path::new(name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if wanted.contains(&base) {
            let out = game_dir.join(base);
            std::fs::write(&out, data)?;
            #[cfg(unix)]
            if base.ends_with(".sh") {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755))?;
            }
            got += 1;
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
    if got < wanted.len() {
        return Err(Error::msg(
            "the lovely download didn't have the files we expected",
        ));
    }
    Ok(())
}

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
    let url = format!("{RELEASES}/{}", asset(platform));
    let bytes = crate::install::download(client, &url).await?;
    unpack(platform, &bytes, game_dir)?;
    Ok(LovelyStatus {
        installed: true,
        note: note(platform),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn unpacks_windows_zip() {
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
    }
}
