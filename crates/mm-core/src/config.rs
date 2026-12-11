use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Where the prebuilt index lives. Built by `.github/workflows/index.yml`
/// in this repo and pushed to the `index` branch.
pub const DEFAULT_INDEX_URL: &str =
    "https://raw.githubusercontent.com/ayedat/balatro-mod-menu/index/index.json";
/// Fallback: build the index live from the community index repo.
pub const DEFAULT_BMI_REPO: &str = "skyline69/balatro-mod-index";

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub game_dir: Option<PathBuf>,
    pub mods_dir: Option<PathBuf>,
    pub index_url: String,
    pub bmi_repo: String,
    pub use_thunderstore: bool,
    /// Update installed mods automatically when the app starts.
    pub auto_update_mods: bool,
    /// Starred mod ids.
    pub favorites: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            game_dir: None,
            mods_dir: None,
            index_url: DEFAULT_INDEX_URL.into(),
            bmi_repo: DEFAULT_BMI_REPO.into(),
            use_thunderstore: true,
            auto_update_mods: false,
            favorites: vec![],
        }
    }
}

fn app_dir(base: Option<PathBuf>) -> PathBuf {
    base.unwrap_or_else(std::env::temp_dir)
        .join("balatro-mod-menu")
}

pub fn settings_path() -> PathBuf {
    app_dir(dirs::config_dir()).join("settings.json")
}

pub fn cache_dir() -> PathBuf {
    app_dir(dirs::cache_dir())
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

impl Settings {
    pub fn load() -> Self {
        Self::load_from(&settings_path())
    }

    /// Load settings from a specific path, falling back to defaults if missing or invalid.
    pub fn load_from(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&settings_path())
    }

    /// Atomically write settings to `path` using buffered streaming serialization.
    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_file_name(format!(".settings.{}.{seq}.tmp", std::process::id()));
        let write_result = (|| -> Result<()> {
            let file = std::fs::File::create(&tmp)?;
            let mut writer = BufWriter::new(file);
            serde_json::to_writer_pretty(&mut writer, self)?;
            writer.flush()?;
            Ok(())
        })();
        if let Err(e) = write_result {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if std::fs::rename(&tmp, path).is_err() {
            let copy_res = std::fs::copy(&tmp, path);
            let _ = std::fs::remove_file(&tmp);
            copy_res?;
        }
        Ok(())
    }

    /// Async wrapper that loads settings off the Tokio worker threads.
    pub async fn load_async() -> Result<Self> {
        tokio::task::spawn_blocking(Self::load)
            .await
            .map_err(|e| Error::msg(e.to_string()))
    }

    /// Async wrapper that persists settings off the Tokio worker threads.
    pub async fn save_async(&self) -> Result<()> {
        let cloned = self.clone();
        tokio::task::spawn_blocking(move || cloned.save())
            .await
            .map_err(|e| Error::msg(e.to_string()))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_atomic_save() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nested").join("settings.json");
        assert_eq!(Settings::load_from(&path).index_url, DEFAULT_INDEX_URL);

        let mut s = Settings {
            use_thunderstore: false,
            auto_update_mods: true,
            favorites: vec!["bmi:a@b".into()],
            ..Default::default()
        };
        s.save_to(&path).unwrap();

        let loaded = Settings::load_from(&path);
        assert!(!loaded.use_thunderstore);
        assert!(loaded.auto_update_mods);
        assert_eq!(loaded.favorites, vec!["bmi:a@b"]);

        // Overwrite existing file cleanly without leaving temp files behind
        s.favorites.push("ts:c-d".into());
        s.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path).favorites.len(), 2);
        let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(leftovers.len(), 1);
    }
}
