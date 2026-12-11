//! Finding the Balatro install and its Mods folder.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub const STEAM_APP_ID: &str = "2379780";

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    Macos,
    Linux,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::Macos
        } else {
            Platform::Linux
        }
    }
}

#[derive(Serialize, Clone, Debug)]
pub struct GamePaths {
    pub platform: Platform,
    /// Folder with Balatro.exe (or Balatro.app on mac).
    pub game_dir: Option<PathBuf>,
    /// The Mods folder Steamodded/Lovely load from.
    pub mods_dir: Option<PathBuf>,
    /// Running the Windows build through Proton (Linux).
    pub proton: bool,
}

/// Steam library folders listed in `libraryfolders.vdf`.
pub fn parse_library_folders(vdf: &str) -> Vec<PathBuf> {
    vdf.lines()
        .filter_map(|l| {
            let l = l.trim();
            let rest = l.strip_prefix("\"path\"")?.trim();
            let raw = rest.trim_matches('"');
            if raw.is_empty() {
                return None;
            }
            if raw.contains("\\\\") {
                Some(PathBuf::from(raw.replace("\\\\", "\\")))
            } else {
                Some(PathBuf::from(raw))
            }
        })
        .collect()
}

fn steam_roots(platform: Platform) -> Vec<PathBuf> {
    let home = dirs::home_dir().unwrap_or_default();
    match platform {
        Platform::Windows => vec![
            PathBuf::from(r"C:\Program Files (x86)\Steam"),
            PathBuf::from(r"C:\Program Files\Steam"),
        ],
        Platform::Macos => vec![home.join("Library/Application Support/Steam")],
        Platform::Linux => vec![
            home.join(".local/share/Steam"),
            home.join(".steam/steam"),
            home.join(".steam/root"),
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
            home.join("snap/steam/common/.local/share/Steam"),
        ],
    }
}

/// Every steam library we can find (roots plus their extra libraries).
pub fn steam_libraries(platform: Platform) -> Vec<PathBuf> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in steam_roots(platform) {
        if !root.exists() {
            continue;
        }
        let mut found = vec![root.clone()];
        if let Ok(vdf) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            found.extend(parse_library_folders(&vdf));
        }
        for f in found {
            let canon = f.canonicalize().unwrap_or(f);
            if seen.insert(canon.clone()) {
                libs.push(canon);
            }
        }
    }
    libs
}

fn game_exe(platform: Platform, dir: &Path) -> bool {
    match platform {
        Platform::Macos => dir.join("Balatro.app").exists(),
        _ => dir.join("Balatro.exe").exists(),
    }
}

/// Lazily scan Steam roots and their `libraryfolders.vdf` entries, returning
/// as soon as the Balatro install is found (avoiding unnecessary VDF reads and
/// `canonicalize` calls on unrelated libraries).
fn find_game_in_roots(platform: Platform, roots: &[PathBuf]) -> Option<PathBuf> {
    let mut checked: HashSet<PathBuf> = HashSet::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        let direct = root.join("steamapps/common/Balatro");
        if game_exe(platform, &direct) {
            let canon_lib = root.canonicalize().unwrap_or_else(|_| root.clone());
            return Some(canon_lib.join("steamapps/common/Balatro"));
        }
        checked.insert(root.clone());
        if let Ok(vdf) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
            for lib in parse_library_folders(&vdf) {
                if !checked.insert(lib.clone()) {
                    continue;
                }
                let candidate = lib.join("steamapps/common/Balatro");
                if game_exe(platform, &candidate) {
                    let canon_lib = lib.canonicalize().unwrap_or(lib);
                    return Some(canon_lib.join("steamapps/common/Balatro"));
                }
            }
        }
    }
    None
}

/// Mods folder for a given game folder. On Linux it lives in the Proton prefix
/// next to the steam library the game is in.
pub fn mods_dir_for(platform: Platform, game_dir: Option<&Path>) -> Option<PathBuf> {
    match platform {
        Platform::Windows | Platform::Macos => {
            dirs::config_dir().map(|d| d.join("Balatro").join("Mods"))
        }
        Platform::Linux => {
            // <library>/steamapps/common/Balatro -> <library>/steamapps
            let steamapps = game_dir?.parent()?.parent()?;
            Some(
                steamapps
                    .join("compatdata")
                    .join(STEAM_APP_ID)
                    .join("pfx/drive_c/users/steamuser/AppData/Roaming/Balatro/Mods"),
            )
        }
    }
}

/// Best guess at where things are. Settings overrides win.
pub fn detect(game_override: Option<&Path>, mods_override: Option<&Path>) -> GamePaths {
    let platform = Platform::current();
    let game_dir = game_override
        .map(Path::to_path_buf)
        .or_else(|| find_game_in_roots(platform, &steam_roots(platform)));
    let mods_dir = mods_override
        .map(Path::to_path_buf)
        .or_else(|| mods_dir_for(platform, game_dir.as_deref()));
    GamePaths {
        platform,
        proton: platform == Platform::Linux,
        game_dir,
        mods_dir,
    }
}

/// Async wrapper that detects game paths off the Tokio worker threads.
pub async fn detect_async(
    game_override: Option<PathBuf>,
    mods_override: Option<PathBuf>,
) -> GamePaths {
    tokio::task::spawn_blocking(move || detect(game_override.as_deref(), mods_override.as_deref()))
        .await
        .unwrap_or_else(|_| GamePaths {
            platform: Platform::current(),
            proton: Platform::current() == Platform::Linux,
            game_dir: None,
            mods_dir: None,
        })
}

pub fn looks_like_game_dir(dir: &Path) -> bool {
    game_exe(Platform::current(), dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vdf_paths() {
        let vdf = r#""libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
	}
	"1"
	{
		"path"		"/mnt/games/SteamLibrary"
	}
}"#;
        let libs = parse_library_folders(vdf);
        assert_eq!(
            libs,
            vec![
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from("/mnt/games/SteamLibrary")
            ]
        );
    }

    #[test]
    fn linux_mods_dir_is_in_proton_prefix() {
        let game = PathBuf::from("/lib/steamapps/common/Balatro");
        let m = mods_dir_for(Platform::Linux, Some(&game)).unwrap();
        assert!(m.starts_with("/lib/steamapps/compatdata/2379780/pfx"));
        assert!(m.ends_with("Balatro/Mods"));
    }

    #[test]
    fn finds_game_in_direct_root_or_vdf_library() {
        let tmp = tempfile::tempdir().unwrap();
        let steam_root = tmp.path().join("Steam");
        let extra_lib = tmp.path().join("ExtraLib");
        std::fs::create_dir_all(steam_root.join("steamapps")).unwrap();
        let balatro_extra = extra_lib.join("steamapps/common/Balatro");
        std::fs::create_dir_all(&balatro_extra).unwrap();
        std::fs::write(balatro_extra.join("Balatro.exe"), b"").unwrap();

        let escaped = extra_lib.to_string_lossy().replace('\\', "\\\\");
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{escaped}\"\n\t}}\n}}"
        );
        std::fs::write(steam_root.join("steamapps/libraryfolders.vdf"), vdf).unwrap();

        let found = find_game_in_roots(Platform::Windows, std::slice::from_ref(&steam_root)).unwrap();
        assert_eq!(
            found,
            extra_lib
                .canonicalize()
                .unwrap()
                .join("steamapps/common/Balatro")
        );

        // If present directly in root, it returns root's copy immediately
        let direct = steam_root.join("steamapps/common/Balatro");
        std::fs::create_dir_all(&direct).unwrap();
        std::fs::write(direct.join("Balatro.exe"), b"").unwrap();
        let found_direct =
            find_game_in_roots(Platform::Windows, std::slice::from_ref(&steam_root)).unwrap();
        assert_eq!(
            found_direct,
            steam_root
                .canonicalize()
                .unwrap()
                .join("steamapps/common/Balatro")
        );
    }
}
