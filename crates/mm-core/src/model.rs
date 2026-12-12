use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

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

    /// Build a zero-clone O(1) lookup view over this index for batch queries
    /// (dependency resolution, install plans, modpack resolution).
    pub fn lookup(&self) -> ModLookup<'_> {
        ModLookup::new(self)
    }
}

/// Rank used when multiple index entries share a Steamodded mod id or name.
/// Lower is preferred.
#[inline]
pub(crate) fn source_rank(source: Source) -> u8 {
    match source {
        Source::Bmi => 0,
        Source::Github => 1,
        Source::Thunderstore => 2,
        _ => 3,
    }
}

/// Normalize a mod name/id for fuzzy matching (alphanumeric, lowercase),
/// writing into a caller-provided buffer to avoid repeated allocations.
pub(crate) fn normalize_mod_name_into(s: &str, out: &mut String) {
    out.clear();
    if s.is_ascii() {
        out.reserve(s.len());
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() {
                out.push(b.to_ascii_lowercase() as char);
            }
        }
    } else {
        let filtered: String = s.chars().filter(|c| c.is_alphanumeric()).collect();
        out.push_str(&filtered.to_lowercase());
    }
}

/// Normalize a mod name/id for fuzzy matching (alphanumeric, lowercase).
pub fn normalize_mod_name(s: &str) -> String {
    let mut out = String::new();
    normalize_mod_name_into(s, &mut out);
    out
}

/// Zero-allocation check whether `normalize_mod_name(s) == norm_key`.
#[inline]
pub(crate) fn eq_normalized_mod_name(s: &str, norm_key: &str) -> bool {
    if s.is_ascii() && norm_key.is_ascii() {
        let mut ki = norm_key.bytes();
        for b in s.bytes() {
            if b.is_ascii_alphanumeric() && ki.next() != Some(b.to_ascii_lowercase()) {
                return false;
            }
        }
        return ki.next().is_none();
    }
    normalize_mod_name(s) == norm_key
}

#[derive(Debug)]
struct NormalizedMaps {
    by_mod_id: HashMap<String, usize>,
    by_name: HashMap<String, usize>,
}

impl NormalizedMaps {
    fn build(mods: &[ModEntry]) -> Self {
        let mut by_mod_id: HashMap<String, usize> = HashMap::with_capacity(mods.len());
        let mut by_name: HashMap<String, usize> = HashMap::with_capacity(mods.len() * 2);
        let mut buf = String::new();

        let insert_best = |map: &mut HashMap<String, usize>, key: &str, idx: usize, rank: u8| {
            if let Some(&existing) = map.get(key) {
                if rank < source_rank(mods[existing].source)
                    && let Some(slot) = map.get_mut(key)
                {
                    *slot = idx;
                }
            } else {
                map.insert(key.to_string(), idx);
            }
        };

        for (idx, m) in mods.iter().enumerate() {
            let rank = source_rank(m.source);
            for mid in &m.mod_ids {
                normalize_mod_name_into(mid, &mut buf);
                insert_best(&mut by_mod_id, &buf, idx, rank);
            }
            normalize_mod_name_into(&m.title, &mut buf);
            insert_best(&mut by_name, &buf, idx, rank);
            if let Some(folder) = &m.folder_name {
                normalize_mod_name_into(folder, &mut buf);
                insert_best(&mut by_name, &buf, idx, rank);
            }
        }
        Self { by_mod_id, by_name }
    }

    fn resolve<'a>(
        &self,
        mods: &'a [ModEntry],
        get_by_id: impl FnOnce(&str) -> Option<&'a ModEntry>,
        norm_key: &str,
    ) -> Option<&'a ModEntry> {
        match norm_key {
            "steamodded" | "smods" => return get_by_id(crate::index::STEAMODDED_ID),
            "talisman" | "amulet" | "cdataman" => return get_by_id(crate::index::TALISMAN_ID),
            _ => {}
        }
        self.by_mod_id
            .get(norm_key)
            .or_else(|| self.by_name.get(norm_key))
            .map(|&idx| &mods[idx])
    }
}

/// Borrowed O(1) lookup tables over a [`ModIndex`].
///
/// ID lookups borrow directly from `index` with zero string clones; normalized
/// Steamodded mod-id/name tables are built lazily on first use.
#[derive(Debug)]
pub struct ModLookup<'a> {
    index: &'a ModIndex,
    by_id: HashMap<&'a str, usize>,
    norm_maps: OnceLock<NormalizedMaps>,
}

impl<'a> ModLookup<'a> {
    pub fn new(index: &'a ModIndex) -> Self {
        let mut by_id = HashMap::with_capacity(index.mods.len());
        for (idx, m) in index.mods.iter().enumerate() {
            by_id.entry(m.id.as_str()).or_insert(idx);
        }
        Self {
            index,
            by_id,
            norm_maps: OnceLock::new(),
        }
    }

    pub fn index(&self) -> &'a ModIndex {
        self.index
    }

    #[inline]
    pub fn get(&self, id: &str) -> Option<&'a ModEntry> {
        self.by_id.get(id).map(|&idx| &self.index.mods[idx])
    }

    #[inline]
    pub fn contains(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }

    /// O(1) equivalent of [`crate::manifest::find_by_mod_id`].
    pub fn find_by_mod_id(&self, id: &str) -> Option<&'a ModEntry> {
        let key = normalize_mod_name(id);
        self.find_by_normalized_key(&key)
    }

    pub(crate) fn find_by_normalized_key(&self, norm_key: &str) -> Option<&'a ModEntry> {
        match norm_key {
            "steamodded" | "smods" => return self.get(crate::index::STEAMODDED_ID),
            "talisman" | "amulet" | "cdataman" => return self.get(crate::index::TALISMAN_ID),
            _ => {}
        }
        let maps = self
            .norm_maps
            .get_or_init(|| NormalizedMaps::build(&self.index.mods));
        maps.resolve(&self.index.mods, |id| self.get(id), norm_key)
    }
}

/// Owned, `Send + Sync` indexed wrapper around `Arc<ModIndex>` suitable for
/// long-lived application state (e.g., Tauri managed state).
#[derive(Debug)]
pub struct IndexedModIndex {
    index: Arc<ModIndex>,
    by_id: HashMap<String, usize>,
    norm_maps: OnceLock<NormalizedMaps>,
}

impl IndexedModIndex {
    pub fn new(index: Arc<ModIndex>) -> Self {
        let mut by_id = HashMap::with_capacity(index.mods.len());
        for (idx, m) in index.mods.iter().enumerate() {
            by_id.entry(m.id.clone()).or_insert(idx);
        }
        Self {
            index,
            by_id,
            norm_maps: OnceLock::new(),
        }
    }

    pub fn from_index(index: ModIndex) -> Self {
        Self::new(Arc::new(index))
    }

    #[inline]
    pub fn index(&self) -> &Arc<ModIndex> {
        &self.index
    }

    #[inline]
    pub fn get(&self, id: &str) -> Option<&ModEntry> {
        self.by_id.get(id).map(|&idx| &self.index.mods[idx])
    }

    #[inline]
    pub fn contains(&self, id: &str) -> bool {
        self.by_id.contains_key(id)
    }

    /// O(1) equivalent of [`crate::manifest::find_by_mod_id`].
    pub fn find_by_mod_id(&self, id: &str) -> Option<&ModEntry> {
        let key = normalize_mod_name(id);
        match key.as_str() {
            "steamodded" | "smods" => return self.get(crate::index::STEAMODDED_ID),
            "talisman" | "amulet" | "cdataman" => return self.get(crate::index::TALISMAN_ID),
            _ => {}
        }
        let maps = self
            .norm_maps
            .get_or_init(|| NormalizedMaps::build(&self.index.mods));
        maps.resolve(&self.index.mods, |id| self.get(id), &key)
    }
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{STEAMODDED_ID, TALISMAN_ID};

    fn entry(
        id: &str,
        title: &str,
        folder: Option<&str>,
        source: Source,
        mod_ids: &[&str],
    ) -> ModEntry {
        ModEntry {
            id: id.into(),
            title: title.into(),
            folder_name: folder.map(String::from),
            source,
            mod_ids: mod_ids.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn lookup_and_indexed_match_linear_semantics() {
        let index = ModIndex {
            generated_at: 42,
            mods: vec![
                entry(
                    STEAMODDED_ID,
                    "Steamodded",
                    Some("smods"),
                    Source::Bmi,
                    &["Steamodded"],
                ),
                entry(
                    TALISMAN_ID,
                    "Amulet",
                    Some("Talisman"),
                    Source::Builtin,
                    &["Amulet", "Talisman"],
                ),
                entry(
                    "ts:a-Cryptid",
                    "Cryptid",
                    Some("a-Cryptid"),
                    Source::Thunderstore,
                    &["Cryptid"],
                ),
                entry(
                    "gh:x/Cryptid",
                    "Cryptid",
                    Some("Cryptid"),
                    Source::Github,
                    &["Cryptid"],
                ),
                entry(
                    "bmi:x@Cryptid",
                    "Cryptid",
                    Some("Cryptid"),
                    Source::Bmi,
                    &["Cryptid"],
                ),
                entry(
                    "bmi:y@DupRank",
                    "Same Title",
                    Some("DupA"),
                    Source::Bmi,
                    &[],
                ),
                entry(
                    "bmi:z@DupRank2",
                    "Same Title",
                    Some("DupB"),
                    Source::Bmi,
                    &[],
                ),
                entry(
                    "ts:c-FolderOnly",
                    "Fancy Display",
                    Some("My_Folder"),
                    Source::Thunderstore,
                    &[],
                ),
            ],
        };
        let lookup = index.lookup();
        let indexed = IndexedModIndex::from_index(index.clone());

        for q in [
            "Steamodded",
            "smods",
            "Talisman",
            "Amulet",
            "cdataman",
            "Cryptid",
            "Same Title",
            "my_folder",
            "unknown",
        ] {
            let linear = crate::manifest::find_by_mod_id(&index, q).map(|m| m.id.as_str());
            assert_eq!(
                lookup.find_by_mod_id(q).map(|m| m.id.as_str()),
                linear,
                "lookup mismatch for {q}"
            );
            assert_eq!(
                indexed.find_by_mod_id(q).map(|m| m.id.as_str()),
                linear,
                "indexed mismatch for {q}"
            );
        }
        assert_eq!(
            lookup.get("bmi:x@Cryptid").map(|m| m.id.as_str()),
            Some("bmi:x@Cryptid")
        );
        assert_eq!(
            indexed.get("bmi:x@Cryptid").map(|m| m.id.as_str()),
            Some("bmi:x@Cryptid")
        );
        assert!(lookup.contains(STEAMODDED_ID));
        assert!(!indexed.contains("missing"));
    }

    #[test]
    fn eq_normalized_matches_normalize_mod_name() {
        for (a, b, expected) in [
            ("Lib_Thing", "libthing", true),
            ("Super Mod 42!", "supermod42", true),
            ("Super Mod 42!", "supermod4", false),
            ("Café-Mod", "cafémod", true),
            ("", "", true),
        ] {
            assert_eq!(normalize_mod_name(a) == b, expected);
            assert_eq!(eq_normalized_mod_name(a, b), expected);
        }
    }
}
