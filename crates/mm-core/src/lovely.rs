//! Installing, updating and removing Lovely, the injector Steamodded and most
//! mods need. Releases: https://github.com/ethangreen-dev/lovely-injector/releases

use std::collections::HashMap;
use std::io::{BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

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

static VERSION_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn save_version(game_dir: &Path, version: Option<&str>) {
    let mut v = load_versions();
    let key = game_dir.to_string_lossy().into_owned();
    match version {
        Some(ver) => v.insert(key, ver.to_string()),
        None => v.remove(&key),
    };
    let p = versions_path();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let seq = VERSION_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = p.with_file_name(format!(".lovely.{}.{seq}.tmp", std::process::id()));
    let ok = (|| -> std::io::Result<()> {
        let mut w = BufWriter::new(std::fs::File::create(&tmp)?);
        serde_json::to_writer_pretty(&mut w, &v).map_err(std::io::Error::other)?;
        w.flush()
    })()
    .is_ok();
    if ok {
        if std::fs::rename(&tmp, &p).is_err() {
            let _ = std::fs::copy(&tmp, &p);
            let _ = std::fs::remove_file(&tmp);
        }
    } else {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn build_status(
    platform: Platform,
    installed: bool,
    dll: Option<&'static str>,
    version: Option<String>,
) -> LovelyStatus {
    LovelyStatus {
        installed,
        version,
        note: installed.then(|| note(platform)).flatten(),
        launch_option: (installed && platform == Platform::Linux)
            .then(|| linux_launch_option(dll.unwrap_or(WINDOWS_DLLS[0]))),
    }
}

pub fn status(platform: Platform, game_dir: &Path) -> LovelyStatus {
    let (installed, dll) = match platform {
        Platform::Macos => (game_dir.join(MAC_FILES[0]).exists(), None),
        _ => {
            let dll = installed_dll(game_dir);
            (dll.is_some(), dll)
        }
    };
    let version = installed
        .then(|| load_versions().remove(game_dir.to_string_lossy().as_ref()))
        .flatten();
    build_status(platform, installed, dll, version)
}

/// Async wrapper for [`status`] off the Tokio worker threads.
pub async fn status_async(platform: Platform, game_dir: PathBuf) -> Result<LovelyStatus> {
    tokio::task::spawn_blocking(move || status(platform, &game_dir))
        .await
        .map_err(|e| Error::msg(e.to_string()))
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
/// which doesn't count against the API rate limit. Uses HEAD first to avoid
/// downloading the full HTML release page, falling back to GET if needed.
pub async fn latest_version(client: &reqwest::Client) -> Result<String> {
    latest_version_from(client, &format!("{REPO}/releases/latest")).await
}

async fn latest_version_from(client: &reqwest::Client, url: &str) -> Result<String> {
    if let Ok(resp) = client.head(url).send().await
        && resp.status().is_success()
        && let Some(tag) = tag_from_url(resp.url().as_str())
    {
        return Ok(tag);
    }
    let resp = client.get(url).send().await?.error_for_status()?;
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

fn stream_to_file(reader: &mut impl Read, out: &Path, buf: &mut [u8]) -> Result<()> {
    let file = std::fs::File::create(out).map_err(|e| friendly(e, "install lovely"))?;
    let mut writer = BufWriter::with_capacity(64 * 1024, file);
    loop {
        let n = reader.read(buf)?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| friendly(e, "install lovely"))?;
    }
    writer
        .flush()
        .map_err(|e| friendly(e, "install lovely"))?;
    Ok(())
}

/// Pull the files we want out of a release archive into `game_dir`.
pub fn unpack(platform: Platform, archive: &[u8], game_dir: &Path) -> Result<()> {
    let _ = unpack_returning_dll(platform, archive, game_dir)?;
    Ok(())
}

fn unpack_returning_dll(
    platform: Platform,
    archive: &[u8],
    game_dir: &Path,
) -> Result<Option<&'static str>> {
    let mac = platform == Platform::Macos;
    let wanted: &[&'static str] = if mac { MAC_FILES } else { WINDOWS_DLLS };
    let expected = if mac { MAC_FILES.len() } else { 1 };
    let mut got: Vec<&'static str> = Vec::with_capacity(expected);
    let mut copy_buf = vec![0u8; 64 * 1024];

    if asset(platform).ends_with(".zip") {
        let mut z = zip::ZipArchive::new(Cursor::new(archive))?;
        for i in 0..z.len() {
            let mut f = z.by_index(i)?;
            let name = f.name()?;
            let base = Path::new(name.as_ref())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            let Some(&matched) = wanted.iter().find(|&&w| w == base) else {
                continue;
            };
            let out = game_dir.join(matched);
            stream_to_file(&mut f, &out, &mut copy_buf)?;
            #[cfg(unix)]
            if matched.ends_with(".sh") {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755))?;
            }
            if !got.contains(&matched) {
                got.push(matched);
            }
            if got.len() == expected {
                break;
            }
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(Cursor::new(archive)));
        for e in t.entries()? {
            let mut e = e?;
            let path = e.path()?;
            let base = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let Some(&matched) = wanted.iter().find(|&&w| w == base) else {
                continue;
            };
            let out = game_dir.join(matched);
            stream_to_file(&mut e, &out, &mut copy_buf)?;
            #[cfg(unix)]
            if matched.ends_with(".sh") {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o755))?;
            }
            if !got.contains(&matched) {
                got.push(matched);
            }
            if got.len() == expected {
                break;
            }
        }
    }
    if got.len() != expected {
        return Err(Error::msg(
            "the lovely download didn't have the files we expected",
        ));
    }
    let installed_dll = if mac {
        None
    } else {
        // an old lovely dll left next to the new one would load lovely twice
        for old in WINDOWS_DLLS.iter().filter(|d| !got.contains(*d)) {
            let p = game_dir.join(old);
            if p.exists() {
                std::fs::remove_file(&p).map_err(|e| friendly(e, "update lovely"))?;
            }
        }
        got.first().copied()
    };
    Ok(installed_dll)
}

/// Install or update to the newest lovely.
pub async fn install(
    client: &reqwest::Client,
    platform: Platform,
    game_dir: &Path,
) -> Result<LovelyStatus> {
    let dir_check = game_dir.to_path_buf();
    let exists = tokio::task::spawn_blocking(move || dir_check.exists())
        .await
        .map_err(|e| Error::msg(e.to_string()))?;
    if !exists {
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
    let game_dir = game_dir.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let dll = unpack_returning_dll(platform, &bytes, &game_dir)?;
        save_version(&game_dir, tag.as_deref());
        Ok(build_status(platform, true, dll, tag))
    })
    .await
    .map_err(|e| Error::msg(e.to_string()))?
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
    Ok(build_status(platform, false, None, None))
}

/// Async wrapper for [`uninstall`] off the Tokio worker threads.
pub async fn uninstall_async(platform: Platform, game_dir: PathBuf) -> Result<LovelyStatus> {
    tokio::task::spawn_blocking(move || uninstall(platform, &game_dir))
        .await
        .map_err(|e| Error::msg(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[tokio::test]
    async fn latest_version_uses_head_redirect() {
        use std::io::BufRead;
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = std::io::BufReader::new(&stream);
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let mut hdr = String::new();
                while reader.read_line(&mut hdr).unwrap() > 0 {
                    if hdr.trim().is_empty() {
                        break;
                    }
                    hdr.clear();
                }
                if line.starts_with("HEAD /releases/latest") {
                    let resp = format!(
                        "HTTP/1.1 302 Found\r\nLocation: http://{addr}/releases/tag/v0.9.1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    stream.write_all(resp.as_bytes()).unwrap();
                } else {
                    stream
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        )
                        .unwrap();
                }
            }
        });

        let client = crate::http_client();
        let tag = latest_version_from(&client, &format!("http://{addr}/releases/latest"))
            .await
            .unwrap();
        assert_eq!(tag, "v0.9.1");
        handle.join().unwrap();
    }

    #[test]
    #[ignore = "perf benchmark"]
    fn bench_lovely_unpack() {
        use std::time::Instant;

        let mut buf = Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            let noise_a: Vec<u8> = (0..1_000_000u32)
                .map(|i| (i.wrapping_mul(31) % 251) as u8)
                .collect();
            let noise_b: Vec<u8> = (0..500_000u32)
                .map(|i| (i.wrapping_mul(17) % 251) as u8)
                .collect();
            let dll: Vec<u8> = (0..256_000u32)
                .map(|i| (i.wrapping_mul(13) % 251) as u8)
                .collect();
            z.start_file("extra_symbols.pdb", opts).unwrap();
            z.write_all(&noise_a).unwrap();
            z.start_file("README.md", opts).unwrap();
            z.write_all(&noise_b).unwrap();
            z.start_file("winmm.dll", opts).unwrap();
            z.write_all(&dll).unwrap();
            z.finish().unwrap();
        }
        let archive = buf.into_inner();
        let tmp = tempfile::tempdir().unwrap();
        let iters = 20;
        let t0 = Instant::now();
        for _ in 0..iters {
            unpack(Platform::Windows, &archive, tmp.path()).unwrap();
        }
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "[bench:lovely] unpack iters={iters} total={ms:.2}ms ({:.2}ms/op)",
            ms / iters as f64
        );
    }
}
