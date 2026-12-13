//! Sounds and music (`SMODS.Sound`).
//!
//! Checked against Steamodded `main` on 2026-12-12 (`src/game_object.lua`,
//! `lovely/sound.toml`):
//! `required_params` are `key` and `path`. Files load from
//! `assets/sounds/<path>`. `replace` is either a vanilla sound code or
//! `{ key, times, args }`. A string replace plays the new sound with the
//! caller's pitch (`play_sound` in `game_object.lua`). `args = { pitch, volume }`
//! is how a replacement applies its own pitch and volume, so that is what we
//! emit: the vanilla code is still `replace.key`. `pitch` and `volume` on the
//! object are also sent at inject as `per` and `vol` on the sound source
//! (`lovely/sound.toml` uses those for music).
//! `select_music_track` must exist only when `key` contains `music`
//! (`Sound:register` asserts `self.key:find('music')`). `get_current_music`
//! keeps the highest numeric priority. `lovely/sound.toml` inserts
//! `SMODS.Sound:get_current_music()` in front of the vanilla track pick, so a
//! returned priority replaces `music1`..`music5` while the `when` holds.
//!
//! `when` reads `G.STATE` / `G.STATES` and `G.GAME.blind.boss`, the same
//! names `src/utils.lua` already uses (`SHOP`, `SMODS_BOOSTER_OPENED`,
//! `TAROT_PACK`, `SELECTING_HAND`, `HAND_PLAYED`, `DRAW_TO_HAND`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::lua::{Buf, format_number, lua_quote};
use super::{
    CreatorMod, MusicWhen, Result, SoundAsset, SoundKind, check_display_name, check_key, field_err,
};

const MAX_SOUND_BYTES: usize = 20 * 1024 * 1024;

/// Vanilla `play_sound` codes, typed by hand. Not a dump of the game's files.
const VANILLA_SOUNDS: &[&str] = &[
    "button",
    "cancel",
    "card1",
    "card3",
    "cardSlide1",
    "cardSlide2",
    "chips1",
    "chips2",
    "coin1",
    "coin2",
    "coin3",
    "coin4",
    "coin5",
    "coin6",
    "foil1",
    "foil2",
    "generic1",
    "glass1",
    "glass2",
    "gold_seal",
    "highlight1",
    "highlight2",
    "magic_wand",
    "multhit1",
    "multhit2",
    "music1",
    "music2",
    "music3",
    "music4",
    "music5",
    "other1",
    "paper1",
    "slice1",
    "tarot1",
    "tarot2",
    "timpani",
    "whoosh1",
    "whoosh2",
    "win",
];

pub(super) fn normalise_sound(
    i: usize,
    s: &mut SoundAsset,
    seen: &mut HashSet<String>,
    object_keys: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("sounds[{i}]");
    s.key = s.key.trim().to_string();
    s.name = s.name.trim().to_string();
    check_key(&format!("{p}.key"), &s.key, seen)?;
    check_display_name(&format!("{p}.name"), &s.name)?;
    if let Some(ext) = s.ext.as_mut() {
        *ext = ext.trim().to_ascii_lowercase();
        if ext != "ogg" && ext != "wav" {
            return Err(field_err(&format!("{p}.ext"), "must be ogg or wav"));
        }
    }
    check_unit(&format!("{p}.volume"), s.volume, 0.0, 1.0)?;
    check_unit(&format!("{p}.pitch"), s.pitch, 0.5, 2.0)?;
    match s.kind {
        SoundKind::Replace => {
            if s.when.is_some() {
                return Err(field_err(
                    &format!("{p}.when"),
                    "must be empty unless kind is music",
                ));
            }
            let Some(rep) = s.replaces.as_mut() else {
                return Err(field_err(
                    &format!("{p}.replaces"),
                    "must be a vanilla sound key",
                ));
            };
            *rep = rep.trim().to_string();
            if !VANILLA_SOUNDS.contains(&rep.as_str()) {
                return Err(field_err(
                    &format!("{p}.replaces"),
                    "must be a vanilla sound key",
                ));
            }
        }
        SoundKind::Music => {
            if s.replaces.as_ref().is_some_and(|r| !r.trim().is_empty()) {
                return Err(field_err(
                    &format!("{p}.replaces"),
                    "must be empty unless kind is replace",
                ));
            }
            s.replaces = None;
            if s.when.is_none() {
                return Err(field_err(
                    &format!("{p}.when"),
                    "must be always, shop, boss, booster, or main_menu",
                ));
            }
        }
    }
    let object = object_key(s);
    if !object_keys.insert(object) {
        return Err(field_err(
            &format!("{p}.key"),
            "collides with another sound",
        ));
    }
    Ok(())
}

fn check_unit(path: &str, n: f64, lo: f64, hi: f64) -> Result<()> {
    if !n.is_finite() || n < lo || n > hi {
        return Err(field_err(path, &format!("must be {lo}..{hi}")));
    }
    Ok(())
}

pub(super) fn object_key(s: &SoundAsset) -> String {
    if s.kind == SoundKind::Music && !s.key.contains("music") {
        format!("music_{}", s.key)
    } else {
        s.key.clone()
    }
}

pub(super) fn emit_sound(buf: &mut Buf, s: &SoundAsset) {
    let ext = s.ext.as_deref().unwrap_or("ogg");
    let key = object_key(s);
    buf.line(0, "SMODS.Sound {");
    buf.line(1, &format!("key = {},", lua_quote(&key)));
    buf.line(
        1,
        &format!("path = {},", lua_quote(&format!("{}.{}", s.key, ext))),
    );
    buf.line(1, &format!("volume = {},", format_number(s.volume)));
    buf.line(1, &format!("pitch = {},", format_number(s.pitch)));
    if s.kind == SoundKind::Replace
        && let Some(rep) = &s.replaces
    {
        buf.line(1, "replace = {");
        buf.line(2, &format!("key = {},", lua_quote(rep)));
        buf.line(
            2,
            &format!(
                "args = {{ pitch = {}, volume = {} }},",
                format_number(s.pitch),
                format_number(s.volume)
            ),
        );
        buf.line(1, "},");
    }
    if s.kind == SoundKind::Music {
        emit_select(buf, s.when.unwrap_or(MusicWhen::Always));
    }
    buf.line(0, "}");
}

fn emit_select(buf: &mut Buf, when: MusicWhen) {
    buf.line(1, "select_music_track = function(self)");
    match when {
        MusicWhen::Always => {
            buf.line(2, "return 1");
            buf.line(1, "end,");
            return;
        }
        MusicWhen::Shop => {
            buf.line(2, "local states = (G and G.STATES) or {}");
            buf.line(2, "if G and G.STATE == states.SHOP then return 10 end");
        }
        MusicWhen::Boss => {
            buf.line(2, "local states = (G and G.STATES) or {}");
            buf.line(2, "local blind = G and G.GAME and G.GAME.blind");
            buf.line(
                2,
                "local playing = G and (G.STATE == states.SELECTING_HAND or G.STATE == states.HAND_PLAYED or G.STATE == states.DRAW_TO_HAND)",
            );
            buf.line(2, "if blind and blind.boss and playing then return 10 end");
        }
        MusicWhen::Booster => {
            buf.line(2, "local states = (G and G.STATES) or {}");
            buf.line(2, "local s = G and G.STATE");
            buf.line(
                2,
                "if s == states.SMODS_BOOSTER_OPENED or s == states.TAROT_PACK or s == states.PLANET_PACK or s == states.SPECTRAL_PACK or s == states.STANDARD_PACK or s == states.BUFFOON_PACK then return 10 end",
            );
        }
        MusicWhen::MainMenu => {
            buf.line(2, "local states = (G and G.STATES) or {}");
            buf.line(2, "if G and G.STATE == states.MENU then return 10 end");
        }
    }
    buf.line(2, "return nil");
    buf.line(1, "end,");
}

pub(super) fn sound_dir(project: &Path) -> PathBuf {
    project.join("assets").join("sounds")
}

pub(super) fn find_ext(dir: &Path, key: &str) -> Option<String> {
    for ext in ["ogg", "wav"] {
        if dir.join(format!("{key}.{ext}")).is_file() {
            return Some(ext.to_string());
        }
    }
    None
}

pub(super) fn sync_sounds(
    project: &Path,
    old: Option<&CreatorMod>,
    new: &mut CreatorMod,
) -> Result<()> {
    let dir = sound_dir(project);
    let old_keys: Vec<&str> = old
        .map(|m| m.sounds.iter().map(|s| s.key.as_str()).collect())
        .unwrap_or_default();
    let new_keys: Vec<&str> = new.sounds.iter().map(|s| s.key.as_str()).collect();
    let old_set: HashSet<&str> = old_keys.iter().copied().collect();
    let new_set: HashSet<&str> = new_keys.iter().copied().collect();
    let removed: Vec<&str> = old_keys
        .iter()
        .copied()
        .filter(|k| !new_set.contains(k))
        .collect();
    let added: Vec<&str> = new_keys
        .iter()
        .copied()
        .filter(|k| !old_set.contains(k))
        .collect();
    let pairs = removed.len().min(added.len());
    if pairs > 0 || !removed.is_empty() {
        std::fs::create_dir_all(&dir)?;
    }
    for i in 0..pairs {
        move_sound(&dir, removed[i], added[i])?;
    }
    for key in removed.iter().skip(pairs) {
        remove_sound(&dir, key)?;
    }
    for s in &mut new.sounds {
        s.ext = find_ext(&dir, &s.key);
        s.has_file = s.ext.is_some();
    }
    Ok(())
}

fn move_sound(dir: &Path, from: &str, to: &str) -> Result<()> {
    for ext in ["ogg", "wav"] {
        let src = dir.join(format!("{from}.{ext}"));
        let dst = dir.join(format!("{to}.{ext}"));
        if src.is_file() {
            if dst.is_file() {
                std::fs::remove_file(&dst)?;
            }
            std::fs::rename(&src, &dst)?;
        }
    }
    Ok(())
}

fn remove_sound(dir: &Path, key: &str) -> Result<()> {
    for ext in ["ogg", "wav"] {
        let p = dir.join(format!("{key}.{ext}"));
        if p.is_file() {
            std::fs::remove_file(p)?;
        }
    }
    Ok(())
}

pub(super) fn decode_sound(data: &str, ext: &str) -> Result<Vec<u8>> {
    let ext = ext.trim().to_ascii_lowercase();
    if ext != "ogg" && ext != "wav" {
        return Err(field_err("ext", "must be ogg or wav"));
    }
    let trimmed = data.trim();
    let payload = if let Some(i) = trimmed.find("base64,") {
        &trimmed[i + "base64,".len()..]
    } else {
        trimmed
    };
    let clean: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() {
        return Err(field_err("data", "must be base64 audio"));
    }
    let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &clean)
        .map_err(|_| field_err("data", "must be base64 audio"))?;
    if bytes.len() > MAX_SOUND_BYTES {
        return Err(field_err("data", "file is too large"));
    }
    let ok = match ext.as_str() {
        "ogg" => bytes.starts_with(b"OggS"),
        "wav" => bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE",
        _ => false,
    };
    if !ok {
        return Err(field_err("data", &format!("must be a {ext} file")));
    }
    Ok(bytes)
}

pub(super) fn sound_files(project: &Path, m: &CreatorMod) -> Result<Vec<(String, Vec<u8>)>> {
    let dir = sound_dir(project);
    let mut files = Vec::new();
    for (i, s) in m.sounds.iter().enumerate() {
        let Some(ext) = find_ext(&dir, &s.key).or_else(|| s.ext.clone()) else {
            return Err(field_err(
                &format!("sounds[{i}].has_file"),
                "audio file is missing",
            ));
        };
        let path = dir.join(format!("{}.{ext}", s.key));
        let bytes = std::fs::read(&path)
            .map_err(|_| field_err(&format!("sounds[{i}].has_file"), "audio file is missing"))?;
        files.push((format!("assets/sounds/{}.{ext}", s.key), bytes));
    }
    Ok(files)
}

pub(super) fn apply_disk_exts(project: &Path, m: &mut CreatorMod) {
    let dir = sound_dir(project);
    for s in &mut m.sounds {
        if let Some(ext) = find_ext(&dir, &s.key) {
            s.ext = Some(ext);
        }
    }
}
