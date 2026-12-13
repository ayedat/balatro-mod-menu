//! Tests for hand-written code (the code view). A child of `tests`, so it can
//! use the shared sample mods and lua helpers there.

use super::*;

/// A mod with at least one of every item kind that can carry code.
fn every_kind() -> CreatorMod {
    let mut m = round2_mod();
    let setup = setup_mod();
    m.decks = setup.decks;
    m.vouchers = setup.vouchers;
    m.challenges = setup.challenges;
    m.tags = setup.tags;
    m.rarities = vec![rarity("shiny")];
    m.consumable_types = vec![card_type("spell")];
    m.suits = vec![CustomSuit {
        code: Default::default(),
        key: "stars".into(),
        name: "Stars".into(),
        glyph: "*".into(),
        lc_colour: "E44B4B".into(),
        hc_colour: "3D4A6B".into(),
        has_icon: false,
        in_pool: PoolMode::Always,
    }];
    m
}

fn all_codes(m: &mut CreatorMod) -> Vec<&mut ItemCode> {
    let mut out: Vec<&mut ItemCode> = Vec::new();
    out.extend(m.rarities.iter_mut().map(|x| &mut x.code));
    out.extend(m.consumable_types.iter_mut().map(|x| &mut x.code));
    out.extend(m.jokers.iter_mut().map(|x| &mut x.code));
    out.extend(m.consumables.iter_mut().map(|x| &mut x.code));
    out.extend(m.decks.iter_mut().map(|x| &mut x.code));
    out.extend(m.vouchers.iter_mut().map(|x| &mut x.code));
    out.extend(m.challenges.iter_mut().map(|x| &mut x.code));
    out.extend(m.tags.iter_mut().map(|x| &mut x.code));
    out.extend(m.blinds.iter_mut().map(|x| &mut x.code));
    out.extend(m.boosters.iter_mut().map(|x| &mut x.code));
    out.extend(m.enhancements.iter_mut().map(|x| &mut x.code));
    out.extend(m.seals.iter_mut().map(|x| &mut x.code));
    out.extend(m.editions.iter_mut().map(|x| &mut x.code));
    out.extend(m.suits.iter_mut().map(|x| &mut x.code));
    out
}

/// Any SMODS.X call returns its table and records it, like Steamodded's
/// `GameObject:__call`. Then main.lua's after-code and fields are checked.
const CODE_HARNESS: &str = r#"
OBJECTS = {}
AFTER = {}
local function make(kind)
  return function(o)
    o._kind = kind
    OBJECTS[#OBJECTS + 1] = o
    return o
  end
end
SMODS = setmetatable({}, { __index = function(t, k)
  local f = make(k)
  rawset(t, k, f)
  return f
end })
SMODS.current_mod = { prefix = "test" }
function HEX(s) return s end
G = { C = setmetatable({}, { __index = function() return {} end }), ARGS = {}, GAME = {} }
dofile(arg[1])
local n = 0
for _, o in ipairs(OBJECTS) do
  if o._kind ~= "Atlas" then
    n = n + 1
    assert(o.bmm_extra == o.key, "missing extra field on " .. tostring(o.key))
    assert(AFTER[o], "after-code didn't run for " .. tostring(o.key))
  end
end
print("checked\t" .. n)
print("shared\t" .. tostring(SHARED_RAN))
"#;

fn run_code_harness(source: &str) -> Option<String> {
    let bin = ["luajit", "lua5.1", "lua"]
        .into_iter()
        .find(|b| tool_on_path(b))?;
    let dir = tempfile::tempdir().unwrap();
    let main = dir.path().join("main.lua");
    std::fs::write(&main, source).unwrap();
    let harness = dir.path().join("harness.lua");
    std::fs::write(&harness, CODE_HARNESS).unwrap();
    let out = std::process::Command::new(bin)
        .arg(&harness)
        .arg(&main)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        out.status.success(),
        "code harness failed: {}\n{stdout}\n--- main.lua ---\n{source}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(stdout)
}

#[test]
fn no_code_means_same_lua_and_same_project_json() {
    let m = every_kind();
    let json = serde_json::to_string(&m).unwrap();
    assert!(!json.contains("\"code\""), "empty code must not be saved");
    assert!(!json.contains("custom_lua"));
    // explicit empty code emits exactly what the blocks make
    let lua = build(&m).unwrap().main_lua;
    assert!(!lua.contains("local obj ="));
    assert!(!lua.contains("your fields"));
    let mut m2 = m.clone();
    for c in all_codes(&mut m2) {
        c.fields = "   \n".into();
        c.after = "\n".into();
    }
    assert_eq!(build(&m2).unwrap().main_lua, lua);
}

#[test]
fn fields_and_after_code_reach_every_kind() {
    let mut m = every_kind();
    m.custom_lua = "SHARED_RAN = true\nlocal function helper() return 1 end".into();
    for c in all_codes(&mut m) {
        c.fields = "bmm_extra = \"__KEY__\",\n-- a comment at the end".into();
        c.after = "AFTER[obj] = true".into();
    }
    // fields can't know their key up front; fill it in per item
    macro_rules! fix {
        ($($f:ident),*) => {$(
            for x in m.$f.iter_mut() {
                x.code.fields = x.code.fields.replace("__KEY__", &x.key);
            }
        )*};
    }
    fix!(
        rarities,
        consumable_types,
        jokers,
        consumables,
        decks,
        vouchers,
        challenges,
        tags,
        blinds,
        boosters,
        enhancements,
        seals,
        editions,
        suits
    );
    let lua = build(&m).unwrap().main_lua;
    assert!(check_lua(&lua, CodeSlot::Chunk).is_empty(), "{lua}");
    syntax_check(&lua);
    let total = code::code_items(&m).len();
    assert!(total >= 14, "every kind is in the sample ({total})");
    assert_eq!(lua.matches("local obj = SMODS.").count(), total);
    assert!(lua.find("SHARED_RAN").unwrap() < lua.find("SMODS.").unwrap());
    if let Some(out) = run_code_harness(&lua) {
        assert!(out.contains(&format!("checked\t{total}")), "{out}");
        assert!(out.contains("shared\ttrue"), "{out}");
    }
}

#[test]
fn a_field_with_the_same_name_replaces_the_generated_one() {
    let mut m = sample("my_jokers");
    m.jokers[0].rules = vec![rule(
        Trigger::HandScored,
        vec![],
        vec![Effect::Mult { amount: 4.0 }],
    )];
    let plain = build(&m).unwrap().main_lua;
    assert!(plain.contains("  calculate = function(self, card, context)"));
    m.jokers[0].code.fields = "calculate = function(self, card, context)\n  if context.joker_main then return { mult = 99 } end\nend,\ncost = 9".into();
    let lua = build(&m).unwrap().main_lua;
    assert_eq!(lua.matches("calculate = function").count(), 1, "{lua}");
    assert!(lua.contains("mult = 99"));
    assert!(
        !lua.contains("cost = 5,") && lua.contains("cost = 9"),
        "{lua}"
    );
    assert!(check_lua(&lua, CodeSlot::Chunk).is_empty(), "{lua}");
    syntax_check(&lua);
    // `key` is never replaced
    m.jokers[0].code.fields = "key = \"other\",".into();
    let built = build(&m).unwrap();
    assert!(built.main_lua.contains("key = \"lucky_fan\""));
    assert!(
        built
            .warnings
            .iter()
            .any(|w| w.contains("can't change `key`"))
    );
}

#[test]
fn ejected_items_ship_their_own_lua_and_keep_block_edits_out() {
    let mut m = sample("my_jokers");
    let first = item_lua(&m, "jokers", "lucky_fan").unwrap();
    assert_eq!(first.generated, first.current);
    assert!(first.generated.starts_with("SMODS.Atlas"));
    m.jokers[0].code.lua = Some(format!("-- mine\n{}", first.generated));
    m.jokers[0].cost = 7; // a block edit after ejecting
    let lua = build(&m).unwrap().main_lua;
    assert!(lua.contains("-- mine"));
    assert!(
        lua.contains("cost = 5,") && !lua.contains("cost = 7"),
        "{lua}"
    );
    let again = item_lua(&m, "jokers", "lucky_fan").unwrap();
    assert!(again.generated.contains("cost = 7"));
    assert!(again.current.contains("-- mine"));
    assert!(
        build(&m)
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.contains("hand-written"))
    );
    assert!(item_lua(&m, "jokers", "nope").is_err());
}

#[test]
fn syntax_errors_point_at_the_typed_line() {
    assert!(check_lua("local x = 1\nreturn x", CodeSlot::Chunk).is_empty());
    let p = check_lua("local x = 1\nlocal y = = 2", CodeSlot::Chunk);
    assert_eq!(p[0].line, 2, "{p:?}");
    let p = check_lua("if obj then\n  print(1)\n", CodeSlot::After);
    assert!(!p.is_empty());
    assert!(p[0].line <= 2, "{p:?}");
    assert!(check_lua("obj.config.extra.x = 2\nprint(obj.key)", CodeSlot::After).is_empty());
    assert!(check_lua("a = 1,\nb = function() return 2 end", CodeSlot::Fields).is_empty());
    let p = check_lua("a = 1\nb = 2", CodeSlot::Fields);
    assert_eq!(p[0].line, 2, "{p:?}");
    assert!(p[0].message.contains("comma"), "{p:?}");
    // goto and labels are LuaJIT
    assert!(
        check_lua(
            "for i = 1, 3 do\n  if i == 2 then goto skip end\n  ::skip::\nend",
            CodeSlot::Chunk
        )
        .is_empty()
    );
    let p = check_lua("x = \"unclosed", CodeSlot::Chunk);
    assert_eq!(p[0].line, 1, "{p:?}");
}

#[test]
fn install_refuses_broken_code_and_names_the_slot() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("creator"));
    let mods = dir.path().join("Mods");
    std::fs::create_dir_all(&mods).unwrap();
    let mut m = sample("my_jokers");
    m.jokers[0].code.after = "if obj then".into();
    let saved = store.save(m).unwrap();
    let err = store.install(&saved.id, &mods).unwrap_err().to_string();
    assert!(err.starts_with("jokers[0].code.after: line 1"), "{err}");
    let mut m = store.load(&saved.id).unwrap();
    m.jokers[0].code.after = String::new();
    m.custom_lua = "function x(".into();
    store.save(m).unwrap();
    let err = store.install(&saved.id, &mods).unwrap_err().to_string();
    assert!(err.starts_with("custom_lua: line 1"), "{err}");
    let mut m = store.load(&saved.id).unwrap();
    m.custom_lua = "-- fine".into();
    m.jokers[0].code.fields = "in_pool = function() return true end,".into();
    store.save(m).unwrap();
    let res = store.install(&saved.id, &mods).unwrap();
    let lua = std::fs::read_to_string(mods.join(&res.folder).join("main.lua")).unwrap();
    assert!(lua.contains("in_pool = function() return true end"));
}

#[test]
fn code_round_trips_through_project_json_and_crlf_is_normalised() {
    let mut m = sample("my_jokers");
    m.custom_lua = "local a = 1\r\nlocal b = 2".into();
    m.jokers[0].code.after = "print(obj.key)".into();
    m.jokers[0].code.lua = None;
    let json = serde_json::to_string(&m).unwrap();
    let back: CreatorMod = serde_json::from_str(&json).unwrap();
    assert_eq!(back, m);
    let lua = build(&m).unwrap().main_lua;
    assert!(lua.contains("local a = 1\nlocal b = 2"));
    assert!(!lua.contains('\r'));
    // an ejected but empty item still round-trips as ejected
    m.jokers[0].code = ItemCode {
        lua: Some(String::new()),
        ..Default::default()
    };
    let back: CreatorMod = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    assert_eq!(back.jokers[0].code.lua.as_deref(), Some(""));
}

#[test]
fn remix_prefix_rename_only_touches_whole_prefixes() {
    let mut m = sample("my_jokers");
    m.prefix = "ab".into();
    m.custom_lua = "local r = \"ab_shiny\"\nlocal tab_x = 1\nlocal k = \"j_ab_fan\"".into();
    m.jokers[0].code.lua = Some("rarity = \"ab_shiny\",".into());
    rename_prefix(&mut m, "ab", "abrx");
    assert_eq!(
        m.custom_lua,
        "local r = \"abrx_shiny\"\nlocal tab_x = 1\nlocal k = \"j_abrx_fan\""
    );
    assert_eq!(
        m.jokers[0].code.lua.as_deref(),
        Some("rarity = \"abrx_shiny\",")
    );
}
