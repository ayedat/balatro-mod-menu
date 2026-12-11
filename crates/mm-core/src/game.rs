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

/// Parse one VDF quoted string starting at `"`, returning `(unescaped, rest)`.
fn parse_vdf_quoted(s: &str) -> Option<(String, &str)> {
    let mut chars = s.char_indices();
    if chars.next()?.1 != '"' {
        return None;
    }
    let mut out = String::new();
    while let Some((idx, c)) = chars.next() {
        match c {
            '"' => return Some((out, &s[idx + 1..])),
            '\\' => match chars.next()?.1 {
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                'n' => out.push('\n'),
                't' => out.push('\t'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            },
            other => out.push(other),
        }
    }
    None
}

/// Steam library folders listed in `libraryfolders.vdf`.
pub fn parse_library_folders(vdf: &str) -> Vec<PathBuf> {
    let vdf = vdf.strip_prefix('\u{feff}').unwrap_or(vdf);
    vdf.lines()
        .filter_map(|l| {
            let l = l.trim_start();
            let (key, rest) = parse_vdf_quoted(l)?;
            if !key.eq_ignore_ascii_case("path") {
                return None;
            }
            let (val, _) = parse_vdf_quoted(rest.trim_start())?;
            (!val.is_empty()).then(|| PathBuf::from(val))
        })
        .collect()
}

/// Strip Windows `\\?\` verbatim prefixes produced by `Path::canonicalize()`,
/// which break forward-slash joins in Win32 APIs and mismatch user-facing paths.
fn clean_canonical(p: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        if let Some(s) = p.to_str() {
            if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
                return PathBuf::from(format!(r"\\{unc}"));
            }
            if let Some(rest) = s.strip_prefix(r"\\?\") {
                return PathBuf::from(rest);
            }
        }
    }
    p
}

fn steam_roots(platform: Platform) -> Vec<PathBuf> {
    match platform {
        Platform::Windows => {
            let mut roots = Vec::new();
            for var in ["PROGRAMFILES(X86)", "PROGRAMFILES"] {
                if let Some(base) = std::env::var_os(var).filter(|v| !v.is_empty()) {
                    let p = PathBuf::from(base).join("Steam");
                    if !roots.contains(&p) {
                        roots.push(p);
                    }
                }
            }
            for fallback in [r"C:\Program Files (x86)\Steam", r"C:\Program Files\Steam"] {
                let p = PathBuf::from(fallback);
                if !roots.contains(&p) {
                    roots.push(p);
                }
            }
            roots
        }
        Platform::Macos => dirs::home_dir()
            .map(|h| vec![h.join("Library").join("Application Support").join("Steam")])
            .unwrap_or_default(),
        Platform::Linux => dirs::home_dir()
            .map(|home| {
                vec![
                    home.join(".local").join("share").join("Steam"),
                    home.join(".steam").join("steam"),
                    home.join(".steam").join("root"),
                    home.join(".var")
                        .join("app")
                        .join("com.valvesoftware.Steam")
                        .join(".local")
                        .join("share")
                        .join("Steam"),
                    home.join("snap")
                        .join("steam")
                        .join("common")
                        .join(".local")
                        .join("share")
                        .join("Steam"),
                ]
            })
            .unwrap_or_default(),
    }
}

fn steam_libraries_from_roots(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut libs: Vec<PathBuf> = Vec::new();
    for root in roots {
        if !root.exists() {
            continue;
        }
        let mut found = vec![root.clone()];
        for rel in [
            ["steamapps", "libraryfolders.vdf"],
            ["SteamApps", "libraryfolders.vdf"],
            ["config", "libraryfolders.vdf"],
        ] {
            let vdf_path = root.join(rel[0]).join(rel[1]);
            if let Ok(vdf) = std::fs::read_to_string(vdf_path) {
                found.extend(parse_library_folders(&vdf));
            }
        }
        for f in found {
            let canon = f.canonicalize().map(clean_canonical).unwrap_or(f);
            if !libs.contains(&canon) {
                libs.push(canon);
            }
        }
    }
    libs
}

/// Every steam library we can find (roots plus their extra libraries).
pub fn steam_libraries(platform: Platform) -> Vec<PathBuf> {
    steam_libraries_from_roots(&steam_roots(platform))
}

fn game_exe(platform: Platform, dir: &Path) -> bool {
    match platform {
        Platform::Macos => dir.join("Balatro.app").exists(),
        _ => dir.join("Balatro.exe").exists(),
    }
}

fn library_app_dirs(platform: Platform) -> &'static [&'static str] {
    match platform {
        Platform::Linux => &["steamapps", "SteamApps"],
        _ => &["steamapps"],
    }
}

/// Game folder under an already-resolved library (multi-component join).
/// `detect` uses [`find_game_in_roots`]; this checks libraries that were already cleaned.
#[cfg(test)]
fn find_game_in_libraries(platform: Platform, libs: &[PathBuf]) -> Option<PathBuf> {
    for lib in libs {
        for apps in library_app_dirs(platform) {
            let d = lib.join(apps).join("common").join("Balatro");
            if game_exe(platform, &d) {
                return Some(d);
            }
        }
    }
    None
}

/// Canonicalize and strip `\\?\` only after the install is found, so misses
/// do not pay for `canonicalize`.
fn game_dir_in(platform: Platform, lib: &Path) -> Option<PathBuf> {
    for apps in library_app_dirs(platform) {
        let dir = lib.join(apps).join("common").join("Balatro");
        if game_exe(platform, &dir) {
            let base = lib
                .canonicalize()
                .map(clean_canonical)
                .unwrap_or_else(|_| lib.to_path_buf());
            return Some(base.join(apps).join("common").join("Balatro"));
        }
    }
    None
}

/// Scan Steam roots until Balatro is found. An earlier root that already
/// contains the game skips later roots' VDF reads and canonicalization.
/// Still checks `steamapps`, `SteamApps`, and `config` libraryfolders, and
/// still returns a cleaned multi-component path.
fn find_game_in_roots(platform: Platform, roots: &[PathBuf]) -> Option<PathBuf> {
    let mut checked: HashSet<PathBuf> = HashSet::new();
    for root in roots {
        if !root.exists() || !checked.insert(root.clone()) {
            continue;
        }
        if let Some(found) = game_dir_in(platform, root) {
            return Some(found);
        }
        for rel in [
            ["steamapps", "libraryfolders.vdf"],
            ["SteamApps", "libraryfolders.vdf"],
            ["config", "libraryfolders.vdf"],
        ] {
            let vdf_path = root.join(rel[0]).join(rel[1]);
            let Ok(vdf) = std::fs::read_to_string(vdf_path) else {
                continue;
            };
            for lib in parse_library_folders(&vdf) {
                if !checked.insert(lib.clone()) {
                    continue;
                }
                if let Some(found) = game_dir_in(platform, &lib) {
                    return Some(found);
                }
            }
        }
    }
    None
}

fn proton_mods_dir(steamapps: &Path) -> PathBuf {
    steamapps
        .join("compatdata")
        .join(STEAM_APP_ID)
        .join("pfx")
        .join("drive_c")
        .join("users")
        .join("steamuser")
        .join("AppData")
        .join("Roaming")
        .join("Balatro")
        .join("Mods")
}

fn mods_dir_for_linux(game_dir: &Path, libs: &[PathBuf]) -> Option<PathBuf> {
    // <library>/steamapps/common/Balatro -> <library>/steamapps
    let derived = game_dir.parent()?.parent()?;
    let derived_compat = derived.join("compatdata").join(STEAM_APP_ID);
    if derived_compat.exists() {
        return Some(proton_mods_dir(derived));
    }
    // External Steam libraries on Linux may store compatdata in another library (e.g. main Steam root).
    for lib in libs {
        for apps in ["steamapps", "SteamApps"] {
            let sa = lib.join(apps);
            if sa.join("compatdata").join(STEAM_APP_ID).exists() {
                return Some(proton_mods_dir(&sa));
            }
        }
    }
    Some(proton_mods_dir(derived))
}

/// Mods folder for a given game folder. On Linux it lives in the Proton prefix
/// next to the steam library the game is in (or another Steam library's compatdata).
pub fn mods_dir_for(platform: Platform, game_dir: Option<&Path>) -> Option<PathBuf> {
    match platform {
        Platform::Windows | Platform::Macos => {
            dirs::config_dir().map(|d| d.join("Balatro").join("Mods"))
        }
        Platform::Linux => {
            let game_dir = game_dir?;
            mods_dir_for_linux(game_dir, &steam_libraries(Platform::Linux))
        }
    }
}

/// Best guess at where things are. Settings overrides win.
pub fn detect(game_override: Option<&Path>, mods_override: Option<&Path>) -> GamePaths {
    let platform = Platform::current();
    let game_dir = game_override
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .or_else(|| find_game_in_roots(platform, &steam_roots(platform)));
    let mods_dir = mods_override
        .filter(|p| !p.as_os_str().is_empty())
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
        let balatro_extra = extra_lib.join("steamapps").join("common").join("Balatro");
        std::fs::create_dir_all(&balatro_extra).unwrap();
        std::fs::write(balatro_extra.join("Balatro.exe"), b"").unwrap();

        let escaped = extra_lib.to_string_lossy().replace('\\', "\\\\");
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{escaped}\"\n\t}}\n}}"
        );
        std::fs::write(steam_root.join("steamapps").join("libraryfolders.vdf"), vdf).unwrap();

        let expect = |lib: &Path| {
            clean_canonical(lib.canonicalize().unwrap())
                .join("steamapps")
                .join("common")
                .join("Balatro")
        };

        let found =
            find_game_in_roots(Platform::Windows, std::slice::from_ref(&steam_root)).unwrap();
        assert_eq!(found, expect(&extra_lib));
        assert!(
            !found.to_string_lossy().starts_with(r"\\?\"),
            "verbatim prefix leaked: {found:?}"
        );

        // If present directly in root, it returns root's copy immediately.
        let direct = steam_root.join("steamapps").join("common").join("Balatro");
        std::fs::create_dir_all(&direct).unwrap();
        std::fs::write(direct.join("Balatro.exe"), b"").unwrap();
        let found_direct =
            find_game_in_roots(Platform::Windows, std::slice::from_ref(&steam_root)).unwrap();
        assert_eq!(found_direct, expect(&steam_root));
        assert!(
            !found_direct.to_string_lossy().starts_with(r"\\?\"),
            "verbatim prefix leaked: {found_direct:?}"
        );
    }

    #[test]
    fn parses_vdf_case_insensitive_comments_escapes_and_unicode() {
        let vdf = "\u{feff}\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"Path\"\t\t\"D:\\\\Juegos\\\\Café \\\"Steam\\\"\" // external\n\t}\n\t\"1\"\n\t{\n\t\t\"path\" \"/mnt/日本語/Steam Library\" // unicode\n\t}\n}";
        let libs = parse_library_folders(vdf);
        assert_eq!(
            libs,
            vec![
                PathBuf::from("D:\\Juegos\\Café \"Steam\""),
                PathBuf::from("/mnt/日本語/Steam Library"),
            ]
        );
    }

    #[test]
    fn detect_ignores_empty_path_overrides() {
        let res = detect(Some(Path::new("")), Some(Path::new("")));
        assert_ne!(res.game_dir.as_deref(), Some(Path::new("")));
        assert_ne!(res.mods_dir.as_deref(), Some(Path::new("")));
    }

    #[test]
    fn canonicalized_windows_library_finds_balatro_without_verbatim_prefix() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("Steam");
        let game = root.join("steamapps").join("common").join("Balatro");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Balatro.exe"), b"").unwrap();
        // Simulate what steam_libraries produces via canonicalize()
        let libs = steam_libraries_from_roots(&[root]);
        assert_eq!(libs.len(), 1);
        assert!(
            !libs[0].to_string_lossy().starts_with(r"\\?\"),
            "verbatim prefix leaked: {:?}",
            libs[0]
        );
        let found = find_game_in_libraries(Platform::Windows, &libs);
        assert_eq!(
            found.as_deref().and_then(|p| p.canonicalize().ok()),
            game.canonicalize().ok()
        );
    }

    #[test]
    fn reads_config_vdf_and_finds_external_proton_compatdata() {
        let tmp = tempfile::tempdir().unwrap();
        let main_lib = tmp.path().join("main");
        let ext_lib = tmp.path().join("ext");
        std::fs::create_dir_all(main_lib.join("config")).unwrap();
        std::fs::create_dir_all(
            main_lib
                .join("steamapps")
                .join("compatdata")
                .join(STEAM_APP_ID)
                .join("pfx"),
        )
        .unwrap();
        std::fs::create_dir_all(ext_lib.join("steamapps").join("common").join("Balatro")).unwrap();
        let vdf = format!(
            "\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\" \"{}\"\n\t}}\n}}",
            ext_lib.to_string_lossy().replace('\\', "\\\\")
        );
        std::fs::write(main_lib.join("config").join("libraryfolders.vdf"), vdf).unwrap();

        let libs = steam_libraries_from_roots(std::slice::from_ref(&main_lib));
        assert_eq!(libs.len(), 2);

        let ext_game = ext_lib.join("steamapps").join("common").join("Balatro");
        let mods = mods_dir_for_linux(&ext_game, &libs).unwrap();
        assert!(
            mods.starts_with(
                main_lib
                    .join("steamapps")
                    .join("compatdata")
                    .join(STEAM_APP_ID)
            )
        );
    }
}
