use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    /// The community Balatro Mod Index (github, `Author@Mod` folders).
    Bmi,
    /// thunderstore.io's Balatro community.
    Thunderstore,
    /// Hardcoded entries for things the index is missing (e.g. Talisman).
    Builtin,
    /// Found on github by the index builder (repos tagged as balatro mods).
    Github,
    /// Added by the user from a link.
    Url,
}

/// One mod as the app sees it, whatever source it came from.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct ModEntry {
    /// Stable id: `bmi:Author@Mod`, `ts:Owner-Name` or `builtin:name`.
    pub id: String,
    pub source: Source,
    pub title: String,
    pub author: String,
    /// One-line blurb for cards.
    pub summary: String,
    /// Full markdown description, when we already have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub categories: Vec<String>,
    pub version: String,
    pub download_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
    /// Folder name to install into, if the index asks for a specific one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_name: Option<String>,
    /// Unix seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downloads: Option<u64>,
    /// Other entry ids that must be installed first.
    #[serde(default)]
    pub requires: Vec<String>,
    /// Steamodded mod ids this provides (from its manifest), used to match
    /// other mods' dependencies to it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mod_ids: Vec<String>,
    /// Raw dependency strings from its Steamodded manifest, like
    /// `"Talisman (>=2.0)"` or `"Cryptid | Talisman"`. Resolved at install time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deps: Vec<String>,
    /// Mods this one doesn't work with (Steamodded manifest `conflicts`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<String>,
    /// Unix seconds when the index builder last checked this against github.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked_at: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ModIndex {
    /// Unix seconds when this index was built.
    pub generated_at: i64,
    pub mods: Vec<ModEntry>,
}

impl ModIndex {
    pub fn get(&self, id: &str) -> Option<&ModEntry> {
        self.mods.iter().find(|m| m.id == id)
    }
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
