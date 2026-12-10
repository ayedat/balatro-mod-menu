use std::path::PathBuf;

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

impl Settings {
    pub fn load() -> Self {
        std::fs::read(settings_path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<()> {
        let p = settings_path();
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(p, serde_json::to_vec_pretty(self)?)?;
        Ok(())
    }
}
