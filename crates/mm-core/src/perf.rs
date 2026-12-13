//! Performance helpers: one-click tweaks to Balatro's own options
//! (`settings.jkr`), plus the "skip big score animations" switch in Amulet's
//! config. Nothing here touches the game's code; it only changes the same
//! values the in-game options menu writes.
//!
//! `settings.jkr` is a Lua table (`return { ... }`), raw-deflate compressed
//! the way LÖVE's `love.data.compress("string", "deflate")` writes it. The
//! game also reads it uncompressed, so we keep whichever form we found.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::luatable::{self, Entry, Key, Lua};
use crate::{Error, Result};

/// Settings files over this are not something the game wrote.
const MAX_SETTINGS_BYTES: u64 = 8 * 1024 * 1024;
const ORIGINALS_FILE: &str = "original-values.json";
const RAW_BACKUP_FILE: &str = "settings.jkr.bak";
const AMULET_CONFIG: &str = "amulet.lua";

/// One change we can make to the game's options.
struct TweakDef {
    id: &'static str,
    label: &'static str,
    detail: &'static str,
    /// Key path inside the settings table.
    path: &'static [&'static str],
    /// Ticked by default in the app.
    recommended: bool,
    /// Already as fast as we'd set it?
    is_done: fn(&Lua) -> bool,
    /// The new value, or None if the current one has a type we don't expect.
    target: fn(&Lua) -> Option<Lua>,
}

const TWEAKS: &[TweakDef] = &[
    TweakDef {
        id: "game_speed",
        label: "Game speed 4x",
        detail: "The fastest speed in the normal options menu.",
        path: &["GAMESPEED"],
        recommended: true,
        // speed mods (Handy, Nopeus) can set it higher; never lower it
        is_done: |v| matches!(v, Lua::Number(n) if *n >= 4.0),
        target: |v| matches!(v, Lua::Number(_)).then_some(Lua::Number(4.0)),
    },
    TweakDef {
        id: "crt",
        label: "CRT effect off",
        detail: "The screen-curve shader is the heaviest effect, and turning it to 0% also turns off bloom.",
        path: &["GRAPHICS", "crt"],
        recommended: true,
        is_done: |v| matches!(v, Lua::Number(n) if *n <= 0.0),
        target: |v| matches!(v, Lua::Number(_)).then_some(Lua::Number(0.0)),
    },
    TweakDef {
        id: "shadows",
        label: "Shadows off",
        detail: "Skips drawing a shadow under every card.",
        path: &["GRAPHICS", "shadows"],
        recommended: true,
        is_done: |v| matches!(v, Lua::String(s) if s == "Off"),
        target: |v| matches!(v, Lua::String(_)).then(|| Lua::String("Off".into())),
    },
    TweakDef {
        id: "screenshake",
        label: "Screen shake off",
        detail: "No shaking on big scores.",
        path: &["screenshake"],
        recommended: true,
        is_done: |v| matches!(v, Lua::Number(n) if *n <= 0.0) || matches!(v, Lua::Bool(false)),
        target: |v| match v {
            Lua::Number(_) => Some(Lua::Number(0.0)),
            Lua::Bool(_) => Some(Lua::Bool(false)),
            _ => None,
        },
    },
    TweakDef {
        id: "reduced_motion",
        label: "Reduced motion on",
        detail: "Calms down the wobbly background and card motion.",
        path: &["reduced_motion"],
        recommended: false,
        is_done: |v| matches!(v, Lua::Bool(true)),
        target: |v| matches!(v, Lua::Bool(_)).then_some(Lua::Bool(true)),
    },
    TweakDef {
        id: "pixel_smoothing",
        label: "Pixel art smoothing off",
        detail: "Loads the smaller card textures, which saves video memory on weak GPUs. Cards look more pixelated.",
        path: &["GRAPHICS", "texture_scaling"],
        recommended: false,
        is_done: |v| matches!(v, Lua::Number(n) if *n <= 1.0),
        target: |v| matches!(v, Lua::Number(_)).then_some(Lua::Number(1.0)),
    },
];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TweakState {
    pub id: String,
    pub label: String,
    pub detail: String,
    pub recommended: bool,
    /// The setting exists in this game's settings file.
    pub available: bool,
    /// Already set to the fast value.
    pub done: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PerfStatus {
    /// Balatro has written its settings file (it does on first launch).
    pub settings_found: bool,
    /// Why the settings couldn't be read, if they couldn't.
    pub error: Option<String>,
    pub tweaks: Vec<TweakState>,
    /// We changed something and can put it back.
    pub can_undo: bool,
    /// Amulet's "skip big score animations": None when Amulet isn't installed.
    pub amulet_skip_anims: Option<bool>,
    /// Filled in by the app: Balatro is open right now.
    pub game_running: bool,
}

/// Where we keep the original values, next to the app's own settings.
pub fn state_dir() -> PathBuf {
    crate::config::settings_path().with_file_name("perf")
}

// ---------------------------------------------------------------------------
// settings.jkr encoding
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoding {
    Plain,
    Deflate,
}

fn looks_plain(raw: &[u8]) -> bool {
    let t = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(raw);
    let t = &t[t
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(t.len())..];
    t.starts_with(b"return") || t.starts_with(b"{")
}

fn decode(raw: &[u8]) -> Result<(String, Encoding)> {
    if looks_plain(raw) {
        let s = String::from_utf8(raw.to_vec())
            .map_err(|_| Error::msg("Balatro's settings file isn't readable text"))?;
        return Ok((s, Encoding::Plain));
    }
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(raw)
        .take(MAX_SETTINGS_BYTES + 1)
        .read_to_end(&mut out)
        .map_err(|_| Error::msg("couldn't unpack Balatro's settings file"))?;
    if out.len() as u64 > MAX_SETTINGS_BYTES {
        return Err(Error::msg("Balatro's settings file is too big"));
    }
    let s = String::from_utf8(out)
        .map_err(|_| Error::msg("Balatro's settings file isn't readable text"))?;
    Ok((s, Encoding::Deflate))
}

fn encode(src: &str, enc: Encoding) -> Result<Vec<u8>> {
    match enc {
        Encoding::Plain => Ok(src.as_bytes().to_vec()),
        Encoding::Deflate => {
            let mut e =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            e.write_all(src.as_bytes())?;
            Ok(e.finish()?)
        }
    }
}

struct Loaded {
    table: Lua,
    enc: Encoding,
    raw: Vec<u8>,
}

fn settings_file(save_root: &Path) -> PathBuf {
    save_root.join("settings.jkr")
}

fn load(save_root: &Path) -> Result<Option<Loaded>> {
    let p = settings_file(save_root);
    let meta = match std::fs::metadata(&p) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if meta.len() > MAX_SETTINGS_BYTES {
        return Err(Error::msg("Balatro's settings file is too big"));
    }
    let raw = std::fs::read(&p)?;
    let (src, enc) = decode(&raw)?;
    let table = luatable::parse(&src)?;
    Ok(Some(Loaded { table, enc, raw }))
}

fn save(save_root: &Path, table: &Lua, enc: Encoding) -> Result<()> {
    luatable::validate_serializable(table)?;
    let src = luatable::to_source(table);
    // never write something we can't read back the same way
    if luatable::parse(&src)? != *table {
        return Err(Error::msg(
            "settings didn't survive a round trip, left them alone",
        ));
    }
    crate::write_atomic(&settings_file(save_root), &encode(&src, enc)?)
}

// ---------------------------------------------------------------------------
// Table paths
// ---------------------------------------------------------------------------

fn get<'a>(v: &'a Lua, path: &[&str]) -> Option<&'a Lua> {
    let mut cur = v;
    for k in path {
        let Lua::Table(entries) = cur else {
            return None;
        };
        cur = &entries
            .iter()
            .find(|e| matches!(&e.key, Some(Key::Name(n)) if n == k))?
            .value;
    }
    Some(cur)
}

fn get_mut<'a>(v: &'a mut Lua, path: &[&str]) -> Option<&'a mut Lua> {
    let mut cur = v;
    for k in path {
        let Lua::Table(entries) = cur else {
            return None;
        };
        cur = &mut entries
            .iter_mut()
            .find(|e| matches!(&e.key, Some(Key::Name(n)) if n == k))?
            .value;
    }
    Some(cur)
}

// ---------------------------------------------------------------------------
// Status / apply / undo
// ---------------------------------------------------------------------------

fn read_originals(state_dir: &Path) -> BTreeMap<String, Lua> {
    std::fs::read(state_dir.join(ORIGINALS_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn tweak_states(table: Option<&Lua>) -> Vec<TweakState> {
    TWEAKS
        .iter()
        .map(|t| {
            let cur = table.and_then(|v| get(v, t.path));
            TweakState {
                id: t.id.into(),
                label: t.label.into(),
                detail: t.detail.into(),
                recommended: t.recommended,
                available: cur.is_some_and(|c| (t.target)(c).is_some() || (t.is_done)(c)),
                done: cur.is_some_and(|c| (t.is_done)(c)),
            }
        })
        .collect()
}

/// What the tweaks look like right now.
pub fn status_in(save_root: &Path, mods_dir: Option<&Path>, state_dir: &Path) -> PerfStatus {
    let (table, error, found) = match load(save_root) {
        Ok(Some(l)) => (Some(l.table), None, true),
        Ok(None) => (None, None, false),
        Err(e) => (None, Some(e.to_string()), true),
    };
    PerfStatus {
        settings_found: found,
        error,
        tweaks: tweak_states(table.as_ref()),
        can_undo: !read_originals(state_dir).is_empty(),
        amulet_skip_anims: mods_dir.and_then(|m| amulet_skip_anims(save_root, m)),
        game_running: false,
    }
}

/// Set the chosen tweaks. The first time a value changes, its old value is
/// kept so [`undo_in`] can put it back, and the whole file is copied once.
pub fn apply_in(
    save_root: &Path,
    mods_dir: Option<&Path>,
    state_dir: &Path,
    ids: &[String],
) -> Result<PerfStatus> {
    for id in ids {
        if !TWEAKS.iter().any(|t| t.id == id) {
            return Err(Error::msg(format!("unknown tweak: {id}")));
        }
    }
    let Some(Loaded {
        mut table,
        enc,
        raw,
    }) = load(save_root)?
    else {
        return Err(Error::msg(
            "Balatro hasn't saved its settings yet. start the game once, then try again.",
        ));
    };
    let mut originals = read_originals(state_dir);
    let mut changed = false;
    for t in TWEAKS.iter().filter(|t| ids.iter().any(|i| i == t.id)) {
        let Some(cur) = get_mut(&mut table, t.path) else {
            continue;
        };
        if (t.is_done)(cur) {
            continue;
        }
        let Some(new) = (t.target)(cur) else { continue };
        originals
            .entry(t.id.to_string())
            .or_insert_with(|| cur.clone());
        *cur = new;
        changed = true;
    }
    if changed {
        std::fs::create_dir_all(state_dir)?;
        let bak = state_dir.join(RAW_BACKUP_FILE);
        if !bak.exists() {
            crate::write_atomic(&bak, &raw)?;
        }
        crate::write_atomic(
            &state_dir.join(ORIGINALS_FILE),
            &serde_json::to_vec_pretty(&originals)?,
        )?;
        save(save_root, &table, enc)?;
    }
    Ok(status_in(save_root, mods_dir, state_dir))
}

/// Put back the values the tweaks replaced. Anything else changed in the game
/// since then (volume, resolution...) is kept, and so is a tweaked option the
/// player has changed again themselves (say game speed set to 2 in game, or a
/// speed mod's 8x): only values still equal to what we wrote go back.
pub fn undo_in(save_root: &Path, mods_dir: Option<&Path>, state_dir: &Path) -> Result<PerfStatus> {
    let originals = read_originals(state_dir);
    if !originals.is_empty()
        && let Some(Loaded { mut table, enc, .. }) = load(save_root)?
    {
        for t in TWEAKS {
            if let (Some(old), Some(cur)) = (originals.get(t.id), get_mut(&mut table, t.path))
                && (t.target)(old).as_ref() == Some(&*cur)
            {
                *cur = old.clone();
            }
        }
        save(save_root, &table, enc)?;
    }
    let _ = std::fs::remove_file(state_dir.join(ORIGINALS_FILE));
    let _ = std::fs::remove_file(state_dir.join(RAW_BACKUP_FILE));
    Ok(status_in(save_root, mods_dir, state_dir))
}

// ---------------------------------------------------------------------------
// Amulet (the maintained Talisman fork)
// ---------------------------------------------------------------------------

/// Amulet keeps `config/amulet.lua` in the save folder; its code lives in
/// `<mod>/talisman/configinit.lua`.
fn amulet_installed(mods_dir: &Path) -> bool {
    let Ok(rd) = std::fs::read_dir(mods_dir) else {
        return false;
    };
    rd.flatten().any(|e| {
        let p = e.path().join("talisman").join("configinit.lua");
        std::fs::read_to_string(p).is_ok_and(|s| s.contains(AMULET_CONFIG))
    })
}

fn amulet_config(save_root: &Path) -> PathBuf {
    save_root.join("config").join(AMULET_CONFIG)
}

fn amulet_skip_anims(save_root: &Path, mods_dir: &Path) -> Option<bool> {
    if !amulet_installed(mods_dir) {
        return None;
    }
    let on = std::fs::read_to_string(amulet_config(save_root))
        .ok()
        .and_then(|s| luatable::parse(&s).ok())
        .and_then(|v| match get(&v, &["disable_anims"]) {
            Some(Lua::Bool(b)) => Some(*b),
            _ => None,
        })
        .unwrap_or(false);
    Some(on)
}

/// Turn Amulet's "skip big score animations" on or off. Other Amulet
/// settings are kept; if there's no config yet, Amulet fills in its defaults.
pub fn set_amulet_skip_anims(save_root: &Path, on: bool) -> Result<()> {
    let p = amulet_config(save_root);
    let mut table = match std::fs::read_to_string(&p) {
        Ok(s) => luatable::parse(&s)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Lua::Table(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    match get_mut(&mut table, &["disable_anims"]) {
        Some(v) => *v = Lua::Bool(on),
        None => {
            let Lua::Table(entries) = &mut table else {
                return Err(Error::msg("Amulet's config isn't a table"));
            };
            entries.push(Entry {
                key: Some(Key::Name("disable_anims".into())),
                value: Lua::Bool(on),
            });
        }
    }
    crate::write_atomic(&p, luatable::to_source(&table).as_bytes())
}

// ---------------------------------------------------------------------------
// Is the game open?
// ---------------------------------------------------------------------------

/// Best effort: Balatro writes its settings when it closes, which would undo
/// our changes, so the app asks people to close it first.
pub fn game_running() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq Balatro.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("Balatro.exe"))
    }
    #[cfg(not(windows))]
    {
        // native mac app, or the windows build under Proton
        std::process::Command::new("pgrep")
            .args(["-f", r"Balatro\.app/|Balatro\.exe"])
            .output()
            .is_ok_and(|o| o.status.success())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"return {["GAMESPEED"]=1,["screenshake"]=30,["reduced_motion"]=false,["language"]="en-us",["SOUND"]={["volume"]=50,},["GRAPHICS"]={["texture_scaling"]=2,["shadows"]="On",["crt"]=70,["bloom"]=1,},["ACHIEVEMENTS_EARNED"]={},}"#;

    fn deflate(s: &str) -> Vec<u8> {
        encode(s, Encoding::Deflate).unwrap()
    }

    fn setup(raw: &[u8]) -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let save = d.path().join("Balatro");
        let state = d.path().join("perf");
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(save.join("settings.jkr"), raw).unwrap();
        (d, save, state)
    }

    fn reload(save: &Path) -> Lua {
        load(save).unwrap().unwrap().table
    }

    fn all_ids() -> Vec<String> {
        TWEAKS.iter().map(|t| t.id.to_string()).collect()
    }

    #[test]
    fn status_reads_compressed_settings() {
        let (_d, save, state) = setup(&deflate(SAMPLE));
        let st = status_in(&save, None, &state);
        assert!(st.settings_found);
        assert!(st.error.is_none());
        assert!(st.tweaks.iter().all(|t| t.available && !t.done));
        assert!(!st.can_undo);
        assert_eq!(st.amulet_skip_anims, None);
    }

    #[test]
    fn missing_settings_is_not_an_error() {
        let d = tempfile::tempdir().unwrap();
        let st = status_in(d.path(), None, &d.path().join("perf"));
        assert!(!st.settings_found);
        assert!(st.tweaks.iter().all(|t| !t.available));
        assert!(apply_in(d.path(), None, &d.path().join("perf"), &all_ids()).is_err());
    }

    #[test]
    fn apply_then_undo_round_trips_and_keeps_other_changes() {
        let (_d, save, state) = setup(&deflate(SAMPLE));
        let st = apply_in(&save, None, &state, &all_ids()).unwrap();
        assert!(st.tweaks.iter().all(|t| t.done), "{st:?}");
        assert!(st.can_undo);

        // still compressed, and the game can read it
        let raw = std::fs::read(save.join("settings.jkr")).unwrap();
        assert!(!looks_plain(&raw));
        let t = reload(&save);
        assert_eq!(get(&t, &["GAMESPEED"]), Some(&Lua::Number(4.0)));
        assert_eq!(get(&t, &["GRAPHICS", "crt"]), Some(&Lua::Number(0.0)));
        assert_eq!(
            get(&t, &["GRAPHICS", "shadows"]),
            Some(&Lua::String("Off".into()))
        );
        assert_eq!(get(&t, &["GRAPHICS", "bloom"]), Some(&Lua::Number(1.0)));
        assert_eq!(get(&t, &["language"]), Some(&Lua::String("en-us".into())));

        // the player changes the volume in game, then undoes our tweaks
        let mut t2 = t.clone();
        *get_mut(&mut t2, &["SOUND", "volume"]).unwrap() = Lua::Number(80.0);
        save_for_test(&save, &t2);

        let st = undo_in(&save, None, &state).unwrap();
        assert!(!st.can_undo);
        let t = reload(&save);
        assert_eq!(get(&t, &["GAMESPEED"]), Some(&Lua::Number(1.0)));
        assert_eq!(get(&t, &["GRAPHICS", "crt"]), Some(&Lua::Number(70.0)));
        assert_eq!(
            get(&t, &["GRAPHICS", "shadows"]),
            Some(&Lua::String("On".into()))
        );
        assert_eq!(get(&t, &["screenshake"]), Some(&Lua::Number(30.0)));
        assert_eq!(get(&t, &["SOUND", "volume"]), Some(&Lua::Number(80.0)));
    }

    #[test]
    fn undo_keeps_an_option_the_player_changed_again() {
        let (_d, save, state) = setup(&deflate(SAMPLE));
        apply_in(&save, None, &state, &all_ids()).unwrap();
        let mut t = reload(&save);
        *get_mut(&mut t, &["GAMESPEED"]).unwrap() = Lua::Number(2.0);
        save_for_test(&save, &t);
        let st = undo_in(&save, None, &state).unwrap();
        assert!(!st.can_undo);
        let t = reload(&save);
        assert_eq!(get(&t, &["GAMESPEED"]), Some(&Lua::Number(2.0)));
        assert_eq!(get(&t, &["GRAPHICS", "crt"]), Some(&Lua::Number(70.0)));
    }

    fn save_for_test(save_root: &Path, t: &Lua) {
        save(save_root, t, Encoding::Deflate).unwrap();
    }

    #[test]
    fn applying_twice_keeps_the_first_originals() {
        let (_d, save, state) = setup(&deflate(SAMPLE));
        apply_in(&save, None, &state, &["crt".into()]).unwrap();
        apply_in(&save, None, &state, &["crt".into(), "shadows".into()]).unwrap();
        undo_in(&save, None, &state).unwrap();
        let t = reload(&save);
        assert_eq!(get(&t, &["GRAPHICS", "crt"]), Some(&Lua::Number(70.0)));
        assert_eq!(
            get(&t, &["GRAPHICS", "shadows"]),
            Some(&Lua::String("On".into()))
        );
    }

    #[test]
    fn never_lowers_a_modded_game_speed() {
        let src = SAMPLE.replace(r#"["GAMESPEED"]=1"#, r#"["GAMESPEED"]=64"#);
        let (_d, save, state) = setup(&deflate(&src));
        let st = apply_in(&save, None, &state, &["game_speed".into()]).unwrap();
        assert!(!st.can_undo, "nothing should have changed");
        assert_eq!(
            get(&reload(&save), &["GAMESPEED"]),
            Some(&Lua::Number(64.0))
        );
    }

    #[test]
    fn plain_text_settings_stay_plain() {
        let (_d, save, state) = setup(SAMPLE.as_bytes());
        apply_in(&save, None, &state, &["shadows".into()]).unwrap();
        let raw = std::fs::read(save.join("settings.jkr")).unwrap();
        assert!(looks_plain(&raw));
    }

    #[test]
    fn unknown_keys_are_skipped_not_added() {
        let src = r#"return {["GAMESPEED"]=2,}"#;
        let (_d, save, state) = setup(&deflate(src));
        let st = apply_in(&save, None, &state, &all_ids()).unwrap();
        let speed = st.tweaks.iter().find(|t| t.id == "game_speed").unwrap();
        assert!(speed.done);
        assert!(
            st.tweaks
                .iter()
                .filter(|t| t.id != "game_speed")
                .all(|t| !t.available)
        );
        assert_eq!(
            reload(&save),
            luatable::parse(r#"return {["GAMESPEED"]=4}"#).unwrap()
        );
    }

    #[test]
    fn bad_settings_are_reported_and_left_alone() {
        let (_d, save, state) = setup(b"\x00\x01garbage");
        let st = status_in(&save, None, &state);
        assert!(st.settings_found);
        assert!(st.error.is_some());
        assert!(apply_in(&save, None, &state, &all_ids()).is_err());
        assert_eq!(
            std::fs::read(save.join("settings.jkr")).unwrap(),
            b"\x00\x01garbage"
        );
    }

    #[test]
    fn rejects_unknown_tweak_ids() {
        let (_d, save, state) = setup(&deflate(SAMPLE));
        assert!(apply_in(&save, None, &state, &["format_c".into()]).is_err());
    }

    #[test]
    fn amulet_switch() {
        let d = tempfile::tempdir().unwrap();
        let save = d.path().join("Balatro");
        let mods = save.join("Mods");
        std::fs::create_dir_all(mods.join("Talisman/talisman")).unwrap();
        assert_eq!(amulet_skip_anims(&save, &mods), None);
        std::fs::write(
            mods.join("Talisman/talisman/configinit.lua"),
            "Talisman.config = { file_name = 'config/amulet.lua' }",
        )
        .unwrap();
        assert_eq!(amulet_skip_anims(&save, &mods), Some(false));

        std::fs::create_dir_all(save.join("config")).unwrap();
        set_amulet_skip_anims(&save, true).unwrap();
        assert_eq!(amulet_skip_anims(&save, &mods), Some(true));

        // keeps the other settings
        std::fs::write(
            save.join("config/amulet.lua"),
            r#"return {["disable_anims"]=false,["notation"]="Balatro",}"#,
        )
        .unwrap();
        set_amulet_skip_anims(&save, true).unwrap();
        let t = luatable::parse(&std::fs::read_to_string(save.join("config/amulet.lua")).unwrap())
            .unwrap();
        assert_eq!(get(&t, &["disable_anims"]), Some(&Lua::Bool(true)));
        assert_eq!(get(&t, &["notation"]), Some(&Lua::String("Balatro".into())));
    }
}
