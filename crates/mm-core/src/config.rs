use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::Result;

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

fn non_empty_path(p: Option<PathBuf>) -> Option<PathBuf> {
    p.filter(|p| !p.as_os_str().is_empty())
}

impl Settings {
    pub fn load() -> Self {
        Self::load_from(&settings_path())
    }

    fn load_from(path: &Path) -> Self {
        let mut s: Self = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        s.game_dir = non_empty_path(s.game_dir);
        s.mods_dir = non_empty_path(s.mods_dir);
        s
    }

    pub fn save(&self) -> Result<()> {
        self.save_to(&settings_path())
    }

    fn save_to(&self, path: &Path) -> Result<()> {
        crate::write_atomic(path, &serde_json::to_vec_pretty(self)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_normalizes_empty_path_overrides_and_survives_corrupt_json() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("settings.json");

        std::fs::write(&p, r#"{"game_dir":"","mods_dir":"","auto_update_mods":true}"#).unwrap();
        let s = Settings::load_from(&p);
        assert_eq!(s.game_dir, None);
        assert_eq!(s.mods_dir, None);
        assert!(s.auto_update_mods);

        std::fs::write(&p, b"{not valid json").unwrap();
        let fallback = Settings::load_from(&p);
        assert_eq!(fallback.index_url, DEFAULT_INDEX_URL);
    }

    #[test]
    fn save_round_trips_atomically() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("dir").join("settings.json");
        let s = Settings {
            game_dir: Some(PathBuf::from("/games/Balatro")),
            auto_update_mods: true,
            ..Default::default()
        };
        s.save_to(&p).unwrap();
        let loaded = Settings::load_from(&p);
        assert_eq!(loaded.game_dir, Some(PathBuf::from("/games/Balatro")));
        assert!(loaded.auto_update_mods);
    }
}
