use std::io::{Read, Write};

use super::*;

fn bare() -> CreatorMod {
    serde_json::from_str(
        r#"{
            "id": "my_jokers",
            "name": "My Jokers",
            "author": "ayedat",
            "description": "desc",
            "version": "1.0.0",
            "prefix": "myjokers",
            "badge_colour": "E5484D",
            "created_at": 1,
            "updated_at": 1,
            "jokers": []
        }"#,
    )
    .unwrap()
}

fn must_err(m: &CreatorMod, needle: &str) {
    let err = build(m).unwrap_err().to_string();
    assert!(err.contains(needle), "expected {needle:?} in {err}");
}

fn suit(key: &str) -> CustomSuit {
    CustomSuit {
        code: Default::default(),
        key: key.into(),
        name: "Stars".into(),
        glyph: "*".into(),
        lc_colour: "E44B4B".into(),
        hc_colour: "3D4A6B".into(),
        has_icon: false,
        in_pool: PoolMode::Always,
    }
}

fn rank(key: &str, after: CardRank) -> CustomRank {
    CustomRank {
        key: key.into(),
        name: "Knight".into(),
        shorthand: "Kn".into(),
        nominal: 10,
        face: false,
        after,
        straight_edge: false,
        in_pool: PoolMode::Always,
    }
}

fn solid(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut buf = vec![0u8; (w * h * 3) as usize];
    for px in buf.chunks_mut(3) {
        px.copy_from_slice(&rgb);
    }
    encode_rgb_png(w, h, &buf).unwrap()
}

fn write_fake_game(dir: &std::path::Path, png1: &[u8], png2: &[u8]) {
    let exe = dir.join("Balatro.exe");
    let file = std::fs::File::create(&exe).unwrap();
    let mut z = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    z.start_file("resources/textures/1x/Jokers.png", opts)
        .unwrap();
    z.write_all(png1).unwrap();
    z.start_file("resources/textures/2x/Jokers.png", opts)
        .unwrap();
    z.write_all(png2).unwrap();
    z.finish().unwrap();
}

#[test]
fn round3_validation_names_fields_and_old_json_loads() {
    let suits: Vec<CardSuit> = serde_json::from_str(r#"["Spades","stars"]"#).unwrap();
    assert!(matches!(suits[0], CardSuit::Vanilla(Suit::Spades)));
    assert!(matches!(suits[1], CardSuit::Mod(ref k) if k == "stars"));
    let ranks: Vec<CardRank> = serde_json::from_str(r#"[14,"knight",10]"#).unwrap();
    assert!(matches!(ranks[0], CardRank::Vanilla(14)));
    assert!(matches!(ranks[1], CardRank::Mod(ref k) if k == "knight"));
    assert!(matches!(ranks[2], CardRank::Vanilla(10)));

    let mut m = bare();
    m.suits = vec![CustomSuit {
        glyph: String::new(),
        ..suit("stars")
    }];
    must_err(&m, "suits[0].glyph");
    m.suits[0].glyph = "*".into();
    m.suits[0].lc_colour = "zz".into();
    must_err(&m, "suits[0].lc_colour");
    m.suits[0].lc_colour = "E44B4B".into();

    m.ranks = vec![rank("knight", CardRank::Vanilla(10))];
    m.ranks[0].nominal = 99;
    must_err(&m, "ranks[0].nominal");
    m.ranks[0].nominal = 10;
    m.ranks[0].after = CardRank::Mod("knight".into());
    must_err(&m, "ranks[0].after: cycle");
    m.ranks.push(rank("squire", CardRank::Mod("knight".into())));
    m.ranks[0].after = CardRank::Mod("squire".into());
    must_err(&m, "ranks[0].after: cycle");
    m.ranks[1].after = CardRank::Mod("missing".into());
    must_err(&m, "ranks[1].after: must be 2..14 or a rank in this mod");

    m.ranks.clear();
    m.sounds = vec![SoundAsset {
        key: "hit".into(),
        name: "Hit".into(),
        kind: SoundKind::Replace,
        replaces: None,
        when: None,
        volume: 2.0,
        pitch: 1.0,
        has_file: false,
        ext: None,
    }];
    must_err(&m, "sounds[0].volume");
    m.sounds[0].volume = 1.0;
    must_err(&m, "sounds[0].replaces");
    m.sounds[0].replaces = Some("chips1".into());
    m.sounds[0].when = Some(MusicWhen::Shop);
    must_err(&m, "sounds[0].when");

    m.sounds.clear();
    m.textures = vec![TexturePatch {
        key: "ink".into(),
        atlas: "nope".into(),
        x: -1,
        y: 0,
        has_art: false,
    }];
    must_err(&m, "textures[0].atlas");
    m.textures[0].atlas = "Joker".into();
    must_err(&m, "textures[0].x: must be at least 0");
}

#[test]
fn round3_lua_prefixes_refs_and_art_sizes() {
    let mut m = bare();
    let mut stars = suit("stars");
    stars.in_pool = PoolMode::DeckOnly;
    m.suits = vec![stars];
    let mut knight = rank("knight", CardRank::Vanilla(10));
    knight.face = true;
    m.ranks = vec![knight];
    m.sounds = vec![
        SoundAsset {
            key: "hit".into(),
            name: "Hit".into(),
            kind: SoundKind::Replace,
            replaces: Some("chips1".into()),
            when: None,
            volume: 0.5,
            pitch: 1.2,
            has_file: false,
            ext: Some("ogg".into()),
        },
        SoundAsset {
            key: "theme".into(),
            name: "Theme".into(),
            kind: SoundKind::Music,
            replaces: None,
            when: Some(MusicWhen::Shop),
            volume: 1.0,
            pitch: 1.0,
            has_file: false,
            ext: None,
        },
    ];
    m.textures = vec![TexturePatch {
        key: "ink".into(),
        atlas: "Joker".into(),
        x: 0,
        y: 0,
        has_art: false,
    }];
    m.decks = vec![Deck {
        code: Default::default(),
        key: "starry".into(),
        name: "Starry Deck".into(),
        description: vec![],
        description_auto: true,
        placeholder: Placeholder::default(),
        has_art: false,
        start: DeckStart {
            suits: Some(vec![
                CardSuit::Vanilla(Suit::Spades),
                CardSuit::Mod("stars".into()),
            ]),
            ranks: Some(vec![CardRank::Vanilla(14), CardRank::Mod("knight".into())]),
            ..DeckStart::default()
        },
    }];
    m.challenges = vec![Challenge {
        code: Default::default(),
        key: "trial".into(),
        name: "Trial".into(),
        deck: ItemRef {
            source: ItemSource::Vanilla,
            key: "b_red".into(),
        },
        rules: vec![],
        modifiers: ChallengeModifiers::default(),
        jokers: vec![],
        consumables: vec![],
        vouchers: vec![],
        banned: ChallengeBanned::default(),
        suits: Some(vec![
            CardSuit::Vanilla(Suit::Spades),
            CardSuit::Mod("stars".into()),
        ]),
        ranks: Some(vec![CardRank::Vanilla(14), CardRank::Mod("knight".into())]),
    }];
    let lua = build(&m).unwrap().main_lua;
    assert!(lua.contains("SMODS.Suit"));
    assert!(lua.contains("SMODS.Rank:take_ownership"));
    assert!(lua.contains("select_music_track"));
    assert!(lua.contains("prefix_config = { key = false }"));
    assert!(lua.contains("\"myjokers_stars\""));
    assert!(lua.contains("\"myjokers_knight\""));
    assert!(lua.contains("[\"S\"] = true"));
    assert!(lua.contains("\"Spades\""));
    assert!(lua.contains("music_theme"));
    assert!(lua.contains("replace = {"));

    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    store.save(m).unwrap();
    let suit_png = solid(18, 18, [10, 20, 30]);
    let suit2 = solid(36, 36, [10, 20, 30]);
    let big = solid(71, 95, [1, 2, 3]);
    let big2 = solid(142, 190, [1, 2, 3]);
    let err = store
        .set_art(
            "my_jokers",
            "stars",
            &BASE64.encode(&big),
            &BASE64.encode(&big2),
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("png1x: must be 18x18"), "{err}");
    store
        .set_art(
            "my_jokers",
            "stars",
            &BASE64.encode(&suit_png),
            &BASE64.encode(&suit2),
        )
        .unwrap();
    assert!(store.load("my_jokers").unwrap().suits[0].has_icon);
    let err = store
        .set_art(
            "my_jokers",
            "ink",
            &BASE64.encode(&suit_png),
            &BASE64.encode(&suit2),
        )
        .unwrap_err()
        .to_string();
    assert!(err.contains("png1x: must be 71x95"), "{err}");
}

#[test]
fn round3_paste_lists_atlases_and_composites() {
    let red = solid(4, 2, [255, 0, 0]);
    let blue = solid(2, 2, [0, 0, 255]);
    let stamped = texture::paste_png(&red, 2, 0, &blue).unwrap();
    let (_, _, rgb) = decode_png_rgb(&stamped).unwrap();
    assert_eq!(&rgb[0..3], &[255, 0, 0]);
    assert_eq!(&rgb[6..9], &[0, 0, 255]);

    let err = list_atlases(None).unwrap_err().to_string();
    assert!(err.contains("can't find"), "{err}");

    let game = tempfile::tempdir().unwrap();
    let one = solid(71, 95, [255, 0, 0]);
    let two = solid(142, 190, [255, 0, 0]);
    write_fake_game(game.path(), &one, &two);
    let listed = list_atlases(Some(game.path())).unwrap();
    let joker = listed.iter().find(|a| a.key == "Joker").unwrap();
    assert_eq!(joker.path, "Jokers.png");
    assert_eq!((joker.px, joker.py, joker.cols, joker.rows), (71, 95, 1, 1));
    assert!(
        atlas_image(Some(game.path()), "Joker")
            .unwrap()
            .starts_with("data:image/png;base64,")
    );

    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    let mut m = bare();
    m.textures = vec![TexturePatch {
        key: "ink".into(),
        atlas: "Joker".into(),
        x: 0,
        y: 0,
        has_art: false,
    }];
    m.suits = vec![suit("stars")];
    store.save(m).unwrap();
    let patch = solid(71, 95, [0, 0, 255]);
    let patch2 = solid(142, 190, [0, 0, 255]);
    store
        .set_art(
            "my_jokers",
            "ink",
            &BASE64.encode(&patch),
            &BASE64.encode(&patch2),
        )
        .unwrap();
    let icon = solid(18, 18, [9, 8, 7]);
    let icon2 = solid(36, 36, [9, 8, 7]);
    store
        .set_art(
            "my_jokers",
            "stars",
            &BASE64.encode(&icon),
            &BASE64.encode(&icon2),
        )
        .unwrap();

    let mods = tempfile::tempdir().unwrap();
    let installed = store
        .install_at("my_jokers", mods.path(), Some(game.path()))
        .unwrap();
    let folder = mods.path().join(&installed.folder);
    let baked = std::fs::read(folder.join("assets/1x/Joker.png")).unwrap();
    let (_, _, rgb) = decode_png_rgb(&baked).unwrap();
    assert_eq!(&rgb[0..3], &[0, 0, 255]);
    let lua = std::fs::read_to_string(folder.join("main.lua")).unwrap();
    assert!(lua.contains("prefix_config = { key = false }"));
    assert!(!tmp.path().join("my_jokers").join("Jokers.png").exists());
    let face = std::fs::read(folder.join("assets/1x/stars_lc.png")).unwrap();
    assert_eq!(png_size(&face), Some((13 * 71, 95)));
    let ui = std::fs::read(folder.join("assets/1x/stars_ui.png")).unwrap();
    assert_eq!(ui, icon);

    let dest = tempfile::tempdir().unwrap();
    let zip_path = store.export_to("my_jokers", dest.path()).unwrap();
    let file = std::fs::File::open(&zip_path).unwrap();
    let mut archive = zip::ZipArchive::new(file).unwrap();
    let mut names = Vec::new();
    let mut main = String::new();
    for i in 0..archive.len() {
        let mut zf = archive.by_index(i).unwrap();
        let name = zf.name().unwrap().to_string();
        if name.ends_with("main.lua") {
            zf.read_to_string(&mut main).unwrap();
        }
        names.push(name);
    }
    assert!(
        names
            .iter()
            .any(|n| n.contains("assets/patches/1x/ink.png"))
    );
    assert!(!names.iter().any(|n| n.contains("assets/1x/Joker.png")));
    assert!(main.contains("love.image.newImageData"));
    assert!(main.contains(":paste"));
}

#[test]
fn round3_sound_roundtrip() {
    let tmp = tempfile::tempdir().unwrap();
    let store = Store::new(tmp.path());
    let mut m = bare();
    m.sounds = vec![SoundAsset {
        key: "hit".into(),
        name: "Hit".into(),
        kind: SoundKind::Replace,
        replaces: Some("card1".into()),
        when: None,
        volume: 1.0,
        pitch: 1.0,
        has_file: false,
        ext: None,
    }];
    store.save(m).unwrap();
    let err = store
        .set_sound("my_jokers", "hit", "AAAA", "ogg")
        .unwrap_err()
        .to_string();
    assert!(err.contains("data"), "{err}");
    let ogg = BASE64.encode(b"OggSnot-really");
    store
        .set_sound(
            "my_jokers",
            "hit",
            &format!("data:audio/ogg;base64,{ogg}"),
            "ogg",
        )
        .unwrap();
    let url = store.get_sound("my_jokers", "hit").unwrap().unwrap();
    assert!(url.starts_with("data:audio/ogg;base64,"));
    assert!(store.load("my_jokers").unwrap().sounds[0].has_file);
    let mut wav = b"RIFF".to_vec();
    wav.extend_from_slice(&[0, 0, 0, 0]);
    wav.extend_from_slice(b"WAVE");
    store
        .set_sound("my_jokers", "hit", &BASE64.encode(&wav), "wav")
        .unwrap();
    let url = store.get_sound("my_jokers", "hit").unwrap().unwrap();
    assert!(url.starts_with("data:audio/wav;base64,"));
    assert!(
        !tmp.path()
            .join("my_jokers")
            .join("assets")
            .join("sounds")
            .join("hit.ogg")
            .exists()
    );
}

#[test]
fn round3_asset_hooks_run_in_fake_game() {
    let bin = ["lua", "lua5.4", "lua5.1", "luajit"]
        .into_iter()
        .find(|b| tool_on_path(b));
    let Some(bin) = bin else {
        eprintln!("skipping round 3 fake game; lua not on PATH");
        return;
    };
    let mut m = bare();
    let mut stars = suit("stars");
    stars.in_pool = PoolMode::DeckOnly;
    m.suits = vec![stars];
    m.ranks = vec![rank("knight", CardRank::Vanilla(10))];
    m.sounds = vec![SoundAsset {
        key: "theme".into(),
        name: "Theme".into(),
        kind: SoundKind::Music,
        replaces: None,
        when: Some(MusicWhen::Shop),
        volume: 1.0,
        pitch: 1.0,
        has_file: false,
        ext: None,
    }];
    m.textures = vec![TexturePatch {
        key: "ink".into(),
        atlas: "Joker".into(),
        x: 0,
        y: 0,
        has_art: false,
    }];
    let lua = build(&m).unwrap().main_lua;
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.lua");
    std::fs::write(&main, lua).unwrap();
    let harness = dir.path().join("harness.lua");
    std::fs::write(&harness, ASSET_HARNESS).unwrap();
    let out = std::process::Command::new(bin)
        .arg(&harness)
        .arg(&main)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "asset hooks failed: {}\n{stdout}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(stdout.contains("round3 ok"), "{stdout}");
}

fn tool_on_path(bin: &str) -> bool {
    std::process::Command::new(bin)
        .arg("-v")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

const ASSET_HARNESS: &str = r#"
local recorded = {}
local function call(kind)
  return setmetatable({}, {
    __call = function(_, obj)
      obj.kind = kind
      recorded[#recorded + 1] = obj
      return obj
    end
  })
end
SMODS = { current_mod = { prefix = "myjokers" } }
SMODS.Atlas = call("atlas")
SMODS.Suit = call("suit")
SMODS.Rank = call("rank")
SMODS.Sound = call("sound")
function SMODS.Rank:take_ownership(key, obj)
  recorded[#recorded + 1] = { kind = "own", key = key, next = obj.next }
end
assert(loadfile(arg[1]))()
local suit
for _, o in ipairs(recorded) do
  if o.kind == "suit" and o.in_pool then suit = o end
end
assert(suit, "no deck_only suit")
G = { GAME = { selected_back = { effect = { center = { initial_deck = { suits = { suit.key } } } } } } }
assert(suit:in_pool({ initial_deck = true }) == true)
G.GAME.selected_back.effect.center.initial_deck.suits = { "nope" }
assert(suit:in_pool({ initial_deck = true }) == false)
local sound
for _, o in ipairs(recorded) do
  if o.kind == "sound" and o.select_music_track then sound = o end
end
G.STATES = { SHOP = 1 }
G.STATE = G.STATES.SHOP
assert(sound:select_music_track() == 10)
G.STATE = 0
assert(sound:select_music_track() == nil)
local atlas
for _, o in ipairs(recorded) do
  if o.kind == "atlas" and o.prefix_config then atlas = o end
end
assert(atlas and atlas.prefix_config.key == false)
local owned = false
for _, o in ipairs(recorded) do
  if o.kind == "own" then owned = true end
end
assert(owned)
print("round3 ok")
"#;
