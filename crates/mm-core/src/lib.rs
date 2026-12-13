//! Core logic for the mod manager. Nothing in here depends on Tauri, so it can
//! be tested on its own and reused by the index builder.

pub mod bulk;
pub mod changelog;
pub mod clash;
pub mod config;
pub mod crash;
pub mod creator;
pub mod diagnostics;
pub mod error;
pub mod game;
pub mod github;
pub mod index;
pub mod install;
pub mod lovely;
pub mod luatable;
pub mod manifest;
pub mod model;
pub mod modpack;
pub mod modpage;
pub mod perf;
pub mod saves;
pub mod share;
pub mod snapshot;

pub use error::{Error, Result};

/// Shared HTTP client with a sane user agent and stall/overall timeouts.
pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("balatro-mod-menu/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(30))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .expect("http client")
}

/// Write `data` to `path` via a sibling temporary file and atomic rename, so a
/// partial write or failure never leaves an existing file truncated or corrupt.
pub(crate) fn write_atomic(path: &std::path::Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(parent)?;

    let base = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let pid = std::process::id();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".{base}.{pid}.{seq}.tmp"));

    let write_res = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// Returns true if `name` (or its stem before `.`) is a reserved Windows device
/// name (`CON`, `PRN`, `AUX`, `NUL`, `COM1`..`COM9`, `LPT1`..`LPT9`).
pub(crate) fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_creates_and_replaces_without_leaving_temp_files() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("nested").join("data.json");
        write_atomic(&target, b"first").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"first");
        write_atomic(&target, b"second").unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"second");
        let entries: Vec<_> = std::fs::read_dir(target.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn detects_windows_reserved_names() {
        assert!(is_windows_reserved_name("con"));
        assert!(is_windows_reserved_name("NUL.json"));
        assert!(is_windows_reserved_name("COM1"));
        assert!(is_windows_reserved_name("lpt9.bmmpack"));
        assert!(!is_windows_reserved_name("console"));
        assert!(!is_windows_reserved_name("COM0"));
        assert!(!is_windows_reserved_name("COM10"));
    }

    #[test]
    fn http_client_builds() {
        let _ = http_client();
    }
}
