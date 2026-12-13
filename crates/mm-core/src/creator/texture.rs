//! Texture patches (`SMODS.Atlas` overrides) and the installed-game atlases.
//!
//! Checked against Steamodded `main` on 2026-12-12 (`src/game_object.lua`,
//! `lovely/atlas.toml`):
//! `SMODS.Atlas` requires `key`, `path`, `px`, `py`. `inject` loads
//! `<mod>/assets/<texture_scaling>x/<path>` and writes the object onto
//! `G[atlas_table]` (`ASSET_ATLAS` by default, `ANIMATION_ATLAS` for
//! `blind_chips`). `raw_key` is deprecated; `prefix_config = { key = false }`
//! is what `SMODS.add_prefixes` honours, so the vanilla key is replaced
//! instead of becoming `<prefix>_<key>`.
//!
//! Vanilla pixels are never stored in the project or in an export.
//! Install composites patches onto a copy of the user's own atlas (read from
//! `Balatro.exe` / `Balatro.love`, which is a zip, at
//! `resources/textures/1x|2x/<file>`) and ships that image.
//! Export is feasible: LÖVE's `love.image.newImageData` reads the fused game
//! archive, `ImageData:paste` stamps the patch, and `ImageData:encode("png")`
//! plus `NFS.write` drops the result in the mod folder before `Atlas:inject`
//! (`lovely/atlas.toml` injects atlases from `Game:set_render_settings`, after
//! mod lua has run). The export zip ships only the patch sprites and that
//! compositor. Cell sizes below are typed by hand. Columns and rows come from
//! the png on disk.

use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::Serialize;

use super::lua::{Buf, lua_quote};
use super::{
    CreatorMod, Result, TexturePatch, check_key, decode_png_rgb, encode_rgb_png, field_err,
    png_size,
};

#[derive(Clone, Copy, Debug)]
struct AtlasDef {
    key: &'static str,
    file: &'static str,
    px: u32,
    py: u32,
    frames: Option<u32>,
    animation: bool,
}

/// Vanilla atlas key, archive file name, and cell size. File names are the
/// usual ones inside `resources/textures`. The reader also matches case.
const ATLASES: &[AtlasDef] = &[
    AtlasDef {
        key: "Joker",
        file: "Jokers.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "Tarot",
        file: "Tarots.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "Planet",
        file: "Tarots.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "Spectral",
        file: "Tarots.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "cards_1",
        file: "8BitDeck.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "cards_2",
        file: "8BitDeck_opt2.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "centers",
        file: "Enhancers.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "Enhancers",
        file: "Enhancers.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "Booster",
        file: "boosters.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "Voucher",
        file: "Vouchers.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "tags",
        file: "tags.png",
        px: 34,
        py: 34,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "stickers",
        file: "stickers.png",
        px: 71,
        py: 95,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "chips",
        file: "chips.png",
        px: 29,
        py: 29,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "icons",
        file: "icons.png",
        px: 66,
        py: 66,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "ui_1",
        file: "ui_assets.png",
        px: 18,
        py: 18,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "ui_2",
        file: "ui_assets_opt2.png",
        px: 18,
        py: 18,
        frames: None,
        animation: false,
    },
    AtlasDef {
        key: "blind_chips",
        file: "BlindChips.png",
        px: 34,
        py: 34,
        frames: Some(21),
        animation: true,
    },
    AtlasDef {
        key: "shop_sign",
        file: "ShopSignAnimation.png",
        px: 113,
        py: 57,
        frames: Some(4),
        animation: true,
    },
];

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct AtlasInfo {
    pub key: String,
    pub path: String,
    pub px: u32,
    pub py: u32,
    pub cols: u32,
    pub rows: u32,
}

pub(super) fn cell_size(key: &str) -> Option<(u32, u32)> {
    ATLASES.iter().find(|a| a.key == key).map(|a| (a.px, a.py))
}

pub(super) fn known_atlas(key: &str) -> bool {
    ATLASES.iter().any(|a| a.key == key)
}

pub fn list_atlases(game_dir: Option<&Path>) -> Result<Vec<AtlasInfo>> {
    let mut archive = open_archive(game_dir)?;
    let mut out = Vec::new();
    for def in ATLASES {
        let Some(bytes) = read_atlas(&mut archive, "1", def.file)? else {
            continue;
        };
        let Some((w, h)) = png_size(&bytes) else {
            continue;
        };
        if def.px == 0 || def.py == 0 || w < def.px || h < def.py {
            continue;
        }
        out.push(AtlasInfo {
            key: def.key.to_string(),
            path: def.file.to_string(),
            px: def.px,
            py: def.py,
            cols: w / def.px,
            rows: h / def.py,
        });
    }
    if out.is_empty() {
        return Err(super::Error::msg(
            "found the game, but none of the texture atlases were in it",
        ));
    }
    Ok(out)
}

pub fn atlas_image(game_dir: Option<&Path>, key: &str) -> Result<String> {
    let def = ATLASES
        .iter()
        .find(|a| a.key == key)
        .ok_or_else(|| field_err("key", "unknown vanilla atlas"))?;
    let mut archive = open_archive(game_dir)?;
    let Some(bytes) = read_atlas(&mut archive, "1", def.file)? else {
        return Err(super::Error::msg(format!(
            "atlas {} is not in this game's textures",
            def.key
        )));
    };
    Ok(format!("data:image/png;base64,{}", BASE64.encode(bytes)))
}

pub(super) fn normalise_texture(
    i: usize,
    t: &mut TexturePatch,
    seen: &mut HashSet<String>,
) -> Result<()> {
    let p = format!("textures[{i}]");
    t.key = t.key.trim().to_string();
    t.atlas = t.atlas.trim().to_string();
    check_key(&format!("{p}.key"), &t.key, seen)?;
    if !known_atlas(&t.atlas) {
        return Err(field_err(&format!("{p}.atlas"), "unknown vanilla atlas"));
    }
    if t.x < 0 {
        return Err(field_err(&format!("{p}.x"), "must be at least 0"));
    }
    if t.y < 0 {
        return Err(field_err(&format!("{p}.y"), "must be at least 0"));
    }
    if t.x > 64 {
        return Err(field_err(&format!("{p}.x"), "must be at most 64"));
    }
    if t.y > 64 {
        return Err(field_err(&format!("{p}.y"), "must be at most 64"));
    }
    Ok(())
}

pub(super) fn emit_atlases(buf: &mut Buf, m: &CreatorMod) {
    for def in grouped(m) {
        buf.line(0, "SMODS.Atlas {");
        buf.line(1, &format!("key = {},", lua_quote(def.def.key)));
        buf.line(
            1,
            &format!("path = {},", lua_quote(&format!("{}.png", def.def.key))),
        );
        buf.line(1, &format!("px = {},", def.def.px));
        buf.line(1, &format!("py = {},", def.def.py));
        if def.def.animation {
            buf.line(1, "atlas_table = \"ANIMATION_ATLAS\",");
        }
        if let Some(frames) = def.def.frames {
            buf.line(1, &format!("frames = {frames},"));
        }
        buf.line(1, "prefix_config = { key = false },");
        buf.line(0, "}");
    }
}

struct Group<'a> {
    def: &'a AtlasDef,
    patches: Vec<&'a TexturePatch>,
}

fn grouped(m: &CreatorMod) -> Vec<Group<'_>> {
    let mut out = Vec::new();
    for def in ATLASES {
        let patches: Vec<&TexturePatch> =
            m.textures.iter().filter(|t| t.atlas == def.key).collect();
        if !patches.is_empty() {
            out.push(Group { def, patches });
        }
    }
    out
}

pub(super) fn compositor_lua(m: &CreatorMod) -> String {
    let groups = grouped(m);
    if groups.is_empty() {
        return String::new();
    }
    let mut s = String::from(
        r#"-- Texture patches are composited onto the installed game's atlas at load.
-- Vanilla pixels are not stored in this export. love.image.newImageData reads
-- resources/textures from the game archive; ImageData:paste stamps the patch;
-- NFS.write puts the result where SMODS.Atlas:inject will read it.
local function bmm_find_atlas(scale, file)
  local dir = "resources/textures/" .. scale .. "x"
  if not (love and love.filesystem and love.filesystem.getDirectoryItems) then
    error("texture patches need love.filesystem")
  end
  local want = string.lower(file)
  for _, name in ipairs(love.filesystem.getDirectoryItems(dir)) do
    if string.lower(name) == want then
      return dir .. "/" .. name
    end
  end
  error("couldn't read " .. dir .. "/" .. file .. " from the game")
end
local function bmm_paint(scale, vanilla_file, out_file, px, py, patches)
  local vanilla = bmm_find_atlas(scale, vanilla_file)
  local data = love.image.newImageData(vanilla)
  local nfs = NFS or (SMODS and SMODS.NFS)
  if not nfs then error("texture patches need NFS") end
  local root = SMODS.current_mod.path
  if string.sub(root, -1) ~= "/" and string.sub(root, -1) ~= "\\" then
    root = root .. "/"
  end
  for i = 1, #patches do
    local p = patches[i]
    local rel = root .. "assets/patches/" .. scale .. "x/" .. p.file
    local fd = nfs.newFileData(rel)
    if not fd then error("missing texture patch " .. p.file) end
    local patch = love.image.newImageData(fd)
    data:paste(patch, p.x * px, p.y * py, 0, 0, px, py)
  end
  local folder = root .. "assets/" .. scale .. "x"
  if nfs.createDirectory then nfs.createDirectory(folder) end
  local png = data:encode("png")
  nfs.write(folder .. "/" .. out_file, png:getString())
end
"#,
    );
    for g in &groups {
        for scale in ["1", "2"] {
            let mul: i64 = if scale == "1" { 1 } else { 2 };
            s.push_str(&format!(
                "bmm_paint({sc}, {vanilla}, {out}, {px}, {py}, {{\n",
                sc = lua_quote(scale),
                vanilla = lua_quote(g.def.file),
                out = lua_quote(&format!("{}.png", g.def.key)),
                px = g.def.px as i64 * mul,
                py = g.def.py as i64 * mul,
            ));
            for p in &g.patches {
                s.push_str(&format!(
                    "  {{ file = {}, x = {}, y = {} }},\n",
                    lua_quote(&format!("{}.png", p.key)),
                    p.x,
                    p.y
                ));
            }
            s.push_str("})\n");
        }
    }
    s
}

pub(super) fn install_atlases(
    m: &CreatorMod,
    art: &Path,
    game_dir: Option<&Path>,
) -> Result<Vec<(String, Vec<u8>)>> {
    let groups = grouped(m);
    if groups.is_empty() {
        return Ok(vec![]);
    }
    let mut archive = open_archive(game_dir)?;
    let mut files = Vec::new();
    for g in groups {
        for (i, p) in g.patches.iter().enumerate() {
            let (w, h) = png_size_of_atlas(&mut archive, "1", g.def.file)?;
            let cols = w / g.def.px;
            let rows = h / g.def.py;
            let path = format!("textures[{}]", patch_index(m, &p.key).unwrap_or(i));
            if p.x as u32 >= cols {
                return Err(field_err(&format!("{path}.x"), "cell is outside the atlas"));
            }
            if p.y as u32 >= rows {
                return Err(field_err(&format!("{path}.y"), "cell is outside the atlas"));
            }
        }
        for scale in ["1", "2"] {
            let mul = if scale == "1" { 1 } else { 2 };
            let Some(base) = read_atlas(&mut archive, scale, g.def.file)? else {
                return Err(super::Error::msg(format!(
                    "atlas {} has no {}x texture in the game",
                    g.def.key, scale
                )));
            };
            let mut stamped = base;
            for p in &g.patches {
                let name = if scale == "1" {
                    format!("{}.png", p.key)
                } else {
                    format!("{}@2x.png", p.key)
                };
                let patch = std::fs::read(art.join(&name)).map_err(|_| {
                    field_err(
                        &format!("textures[{}].has_art", patch_index(m, &p.key).unwrap_or(0)),
                        "art is missing",
                    )
                })?;
                let dx = p.x as u32 * g.def.px * mul;
                let dy = p.y as u32 * g.def.py * mul;
                stamped = paste_png(&stamped, dx, dy, &patch).map_err(|_| {
                    field_err(
                        &format!("textures[{}].x", patch_index(m, &p.key).unwrap_or(0)),
                        "cell is outside the atlas",
                    )
                })?;
            }
            files.push((format!("assets/{scale}x/{}.png", g.def.key), stamped));
        }
    }
    Ok(files)
}

pub(super) fn export_patches(m: &CreatorMod, art: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let mut files = Vec::new();
    for (i, p) in m.textures.iter().enumerate() {
        let p1 = art.join(format!("{}.png", p.key));
        let p2 = art.join(format!("{}@2x.png", p.key));
        let b1 = std::fs::read(&p1)
            .map_err(|_| field_err(&format!("textures[{i}].has_art"), "art is missing"))?;
        let b2 = std::fs::read(&p2)
            .map_err(|_| field_err(&format!("textures[{i}].has_art"), "art is missing"))?;
        files.push((format!("assets/patches/1x/{}.png", p.key), b1));
        files.push((format!("assets/patches/2x/{}.png", p.key), b2));
    }
    Ok(files)
}

fn patch_index(m: &CreatorMod, key: &str) -> Option<usize> {
    m.textures.iter().position(|t| t.key == key)
}

fn png_size_of_atlas(
    archive: &mut zip::ZipArchive<File>,
    scale: &str,
    file: &str,
) -> Result<(u32, u32)> {
    let Some(bytes) = read_atlas(archive, scale, file)? else {
        return Err(super::Error::msg(format!(
            "atlas file {file} is not in the game"
        )));
    };
    png_size(&bytes).ok_or_else(|| super::Error::msg(format!("couldn't read {file}")))
}

/// Stamp `patch` onto `base` at pixel `(dx, dy)`. Both images are decoded to
/// RGB. Returns an error when the patch does not fit.
pub(super) fn paste_png(base: &[u8], dx: u32, dy: u32, patch: &[u8]) -> Result<Vec<u8>> {
    let (bw, bh, mut rgb) = decode_png_rgb(base)?;
    let (pw, ph, prgb) = decode_png_rgb(patch)?;
    let fits =
        dx.checked_add(pw).is_some_and(|r| r <= bw) && dy.checked_add(ph).is_some_and(|b| b <= bh);
    if !fits {
        return Err(field_err("png", "patch does not fit"));
    }
    for y in 0..ph {
        for x in 0..pw {
            let si = ((y * pw + x) * 3) as usize;
            let di = (((dy + y) * bw + (dx + x)) * 3) as usize;
            rgb[di..di + 3].copy_from_slice(&prgb[si..si + 3]);
        }
    }
    encode_rgb_png(bw, bh, &rgb)
}

fn open_archive(game_dir: Option<&Path>) -> Result<zip::ZipArchive<File>> {
    let dir = game_dir.ok_or_else(|| {
        super::Error::msg("can't find Balatro. texture atlases are read from the installed game.")
    })?;
    if !crate::game::looks_like_game_dir(dir) {
        return Err(super::Error::msg(
            "can't find Balatro. texture atlases are read from the installed game.",
        ));
    }
    let path = archive_path(dir).ok_or_else(|| {
        super::Error::msg("found the Balatro folder, but not Balatro.exe or Balatro.love.")
    })?;
    let file = File::open(&path)?;
    zip::ZipArchive::new(file).map_err(|_| {
        super::Error::msg(
            "couldn't read the game archive. Balatro.exe / Balatro.love should be a zip.",
        )
    })
}

fn archive_path(dir: &Path) -> Option<PathBuf> {
    let candidates = [
        dir.join("Balatro.exe"),
        dir.join("Balatro.love"),
        dir.join("balatro.exe"),
        dir.join("balatro.love"),
        dir.join("Balatro.app")
            .join("Contents")
            .join("Resources")
            .join("Balatro.love"),
        dir.join("Balatro.app")
            .join("Contents")
            .join("Resources")
            .join("game.love"),
    ];
    candidates.into_iter().find(|p| p.is_file())
}

fn read_atlas(
    archive: &mut zip::ZipArchive<File>,
    scale: &str,
    file: &str,
) -> Result<Option<Vec<u8>>> {
    let want = format!("resources/textures/{scale}x/{file}");
    let mut index = None;
    for i in 0..archive.len() {
        let name = archive
            .by_index(i)?
            .name()?
            .replace('\\', "/")
            .trim_start_matches("./")
            .to_string();
        if name.eq_ignore_ascii_case(&want) {
            index = Some(i);
            break;
        }
    }
    let Some(i) = index else {
        return Ok(None);
    };
    let mut zf = archive.by_index(i)?;
    let mut buf = Vec::new();
    zf.read_to_end(&mut buf)?;
    Ok(Some(buf))
}
