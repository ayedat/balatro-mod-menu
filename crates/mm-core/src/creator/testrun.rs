//! One-click test runs: install a creator project, then start Balatro
//! straight into a fresh run with chosen items already in play.
//!
//! The app writes a tiny helper mod, [`TEST_MOD_FOLDER`], next to the
//! creation. Its `main.lua` (`testrun.lua`) reads `plan.lua` once at boot,
//! deletes it, starts a run from the main menu and hands out the items. It
//! pauses every save for that session, so real profiles are not touched.
//! The app removes the folder again on the next normal launch.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::lua::lua_quote;
use super::{
    CreatorMod, ItemRef, ItemSource, RefClass, check_item_ref, field_err, full_item_key, is_id,
    mod_has,
};
use crate::Result;

/// Folder under Mods. Listed in `install::NOT_MODS` so it never shows up as
/// an installed mod and can't be toggled or uninstalled by hand.
pub const TEST_MOD_FOLDER: &str = "bmm-test-run";

const MAIN_LUA: &str = include_str!("testrun.lua");
const MAX_PER_LIST: usize = 64;
const MAX_DOLLARS: i64 = 100_000;

/// What the test run starts with. Item keys are this mod's bare keys.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(default)]
pub struct TestPlan {
    pub jokers: Vec<String>,
    pub consumables: Vec<String>,
    pub vouchers: Vec<String>,
    pub tags: Vec<String>,
    /// The first one opens right away; the rest go in the first shop.
    pub boosters: Vec<String>,
    /// Enhancements, seals and editions go on half the starting deck.
    pub enhancements: Vec<String>,
    pub seals: Vec<String>,
    pub editions: Vec<String>,
    /// A vanilla deck (`b_red`) or one from this mod. Ignored with a challenge.
    pub deck: Option<ItemRef>,
    pub challenge: Option<String>,
    /// Boss blind for ante 1.
    pub blind: Option<String>,
    /// 1 (white) to 8 (gold). 0 means white.
    pub stake: u8,
    /// Extra money at the start.
    pub dollars: i64,
    /// Only open the game (sounds, textures): no run.
    pub menu_only: bool,
}

impl TestPlan {
    fn is_empty_run(&self) -> bool {
        self.jokers.is_empty()
            && self.consumables.is_empty()
            && self.vouchers.is_empty()
            && self.tags.is_empty()
            && self.boosters.is_empty()
            && self.enhancements.is_empty()
            && self.seals.is_empty()
            && self.editions.is_empty()
            && self.deck.is_none()
            && self.challenge.is_none()
            && self.blind.is_none()
    }
}

fn check_keys(path: &str, class: Option<RefClass>, keys: &[String], m: &CreatorMod) -> Result<()> {
    if keys.len() > MAX_PER_LIST {
        return Err(field_err(path, &format!("at most {MAX_PER_LIST} items")));
    }
    for (i, key) in keys.iter().enumerate() {
        let p = format!("{path}[{i}]");
        if !is_id(key) {
            return Err(field_err(&p, "must match [a-z0-9_]{1,32}"));
        }
        let known = match class {
            Some(c) => mod_has(m, c, key),
            None => m.challenges.iter().any(|c| c.key == *key),
        };
        if !known {
            return Err(field_err(&p, "must be a key in this mod"));
        }
    }
    Ok(())
}

/// Validate `plan` against the project it tests.
pub fn check_plan(m: &CreatorMod, plan: &TestPlan) -> Result<()> {
    check_keys("plan.jokers", Some(RefClass::Joker), &plan.jokers, m)?;
    check_keys(
        "plan.consumables",
        Some(RefClass::Consumable),
        &plan.consumables,
        m,
    )?;
    check_keys("plan.vouchers", Some(RefClass::Voucher), &plan.vouchers, m)?;
    check_keys("plan.tags", Some(RefClass::Tag), &plan.tags, m)?;
    check_keys("plan.boosters", Some(RefClass::Booster), &plan.boosters, m)?;
    check_keys(
        "plan.enhancements",
        Some(RefClass::Enhancement),
        &plan.enhancements,
        m,
    )?;
    check_keys("plan.seals", Some(RefClass::Seal), &plan.seals, m)?;
    check_keys("plan.editions", Some(RefClass::Edition), &plan.editions, m)?;
    if let Some(deck) = &plan.deck {
        check_item_ref("plan.deck", RefClass::Deck, deck, m)?;
    }
    if let Some(c) = &plan.challenge {
        check_keys("plan.challenge", None, std::slice::from_ref(c), m)?;
    }
    if let Some(b) = &plan.blind {
        check_keys(
            "plan.blind",
            Some(RefClass::Blind),
            std::slice::from_ref(b),
            m,
        )?;
    }
    if plan.stake > 8 {
        return Err(field_err("plan.stake", "must be 1 to 8"));
    }
    if !(0..=MAX_DOLLARS).contains(&plan.dollars) {
        return Err(field_err(
            "plan.dollars",
            &format!("must be 0 to {MAX_DOLLARS}"),
        ));
    }
    Ok(())
}

fn full_keys(m: &CreatorMod, class: RefClass, keys: &[String]) -> Vec<String> {
    keys.iter()
        .map(|k| {
            full_item_key(
                &m.prefix,
                class,
                &ItemRef {
                    source: ItemSource::Mod,
                    key: k.clone(),
                },
            )
        })
        .collect()
}

fn lua_list(keys: &[String]) -> String {
    let items: Vec<String> = keys.iter().map(|k| lua_quote(k)).collect();
    format!("{{ {} }}", items.join(", "))
}

fn lua_opt(v: Option<&str>) -> String {
    v.map(lua_quote).unwrap_or_else(|| "nil".into())
}

/// The `plan.lua` the helper mod reads. `created` is a unix time; the mod
/// ignores plans older than ten minutes.
pub fn plan_lua(m: &CreatorMod, plan: &TestPlan, created: i64) -> Result<String> {
    check_plan(m, plan)?;
    let menu_only = plan.menu_only || plan.is_empty_run();
    let deck = plan
        .deck
        .as_ref()
        .map(|d| full_item_key(&m.prefix, RefClass::Deck, d));
    let challenge = plan
        .challenge
        .as_ref()
        .map(|c| format!("c_{}_{c}", m.prefix));
    let blind = plan
        .blind
        .as_ref()
        .map(|b| full_keys(m, RefClass::Blind, std::slice::from_ref(b)).remove(0));
    let mut card_mods = Vec::new();
    for (kind, class, keys) in [
        ("enhancement", RefClass::Enhancement, &plan.enhancements),
        ("seal", RefClass::Seal, &plan.seals),
        ("edition", RefClass::Edition, &plan.editions),
    ] {
        for key in full_keys(m, class, keys) {
            card_mods.push(format!(
                "{{ kind = {}, key = {} }}",
                lua_quote(kind),
                lua_quote(&key)
            ));
        }
    }
    let mut out = String::new();
    out.push_str("-- Written by balatro mod menu for one test run. Safe to delete.\n");
    out.push_str("return {\n");
    out.push_str(&format!("    created = {created},\n"));
    out.push_str(&format!("    mod = {},\n", lua_quote(&m.name)));
    out.push_str(&format!("    menu_only = {menu_only},\n"));
    out.push_str(&format!("    stake = {},\n", plan.stake.max(1)));
    out.push_str(&format!("    dollars = {},\n", plan.dollars));
    out.push_str(&format!("    deck = {},\n", lua_opt(deck.as_deref())));
    out.push_str(&format!(
        "    challenge = {},\n",
        lua_opt(challenge.as_deref())
    ));
    out.push_str(&format!("    blind = {},\n", lua_opt(blind.as_deref())));
    for (name, class, keys) in [
        ("jokers", RefClass::Joker, &plan.jokers),
        ("consumables", RefClass::Consumable, &plan.consumables),
        ("vouchers", RefClass::Voucher, &plan.vouchers),
        ("tags", RefClass::Tag, &plan.tags),
        ("boosters", RefClass::Booster, &plan.boosters),
    ] {
        out.push_str(&format!(
            "    {name} = {},\n",
            lua_list(&full_keys(m, class, keys))
        ));
    }
    out.push_str(&format!(
        "    card_mods = {{ {} }},\n",
        card_mods.join(", ")
    ));
    out.push_str("}\n");
    Ok(out)
}

fn manifest() -> String {
    serde_json::json!({
        "id": "bmm_test_run",
        "name": "Test run (balatro mod menu)",
        "author": ["balatro mod menu"],
        "description": "Starts one test run from the Create tab. Saving is paused while it's open. The app removes this the next time you press Play.",
        "prefix": "bmmtestrun",
        "main_file": "main.lua",
        "version": "1.0.0",
        "priority": 1000,
        "badge_colour": "8a71e1",
        "dependencies": [super::STEAMODDED_DEPENDENCY],
    })
    .to_string()
}

/// Write the helper mod with `plan_lua` into `mods_dir`.
pub fn write_test_mod(mods_dir: &Path, plan_lua: &str) -> Result<()> {
    let dir = mods_dir.join(TEST_MOD_FOLDER);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("manifest.json"), manifest())?;
    std::fs::write(dir.join("main.lua"), MAIN_LUA)?;
    std::fs::write(dir.join("plan.lua"), plan_lua)?;
    Ok(())
}

/// Remove the helper mod. Missing is fine.
pub fn remove_test_mod(mods_dir: &Path) -> Result<()> {
    let dir = mods_dir.join(TEST_MOD_FOLDER);
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CreatorMod {
        let mut m = super::super::tests::sample("demo");
        m.name = "Demo \"mod\"".into();
        m.prefix = "demo".into();
        m.jokers[0].key = "snow".into();
        m
    }

    #[test]
    fn plan_needs_known_keys() {
        let m = sample();
        let ok = TestPlan {
            jokers: vec!["snow".into()],
            ..Default::default()
        };
        assert!(check_plan(&m, &ok).is_ok());
        let bad = TestPlan {
            jokers: vec!["nope".into()],
            ..Default::default()
        };
        assert!(check_plan(&m, &bad).is_err());
        let bad_deck = TestPlan {
            deck: Some(ItemRef {
                source: ItemSource::Vanilla,
                key: "b_nope".into(),
            }),
            ..Default::default()
        };
        assert!(check_plan(&m, &bad_deck).is_err());
        let bad_key = TestPlan {
            jokers: vec!["x\"); os.exit()--".into()],
            ..Default::default()
        };
        assert!(check_plan(&m, &bad_key).is_err());
        let bad_stake = TestPlan {
            stake: 9,
            ..Default::default()
        };
        assert!(check_plan(&m, &bad_stake).is_err());
        let bad_money = TestPlan {
            dollars: -1,
            ..Default::default()
        };
        assert!(check_plan(&m, &bad_money).is_err());
    }

    #[test]
    fn plan_lua_uses_full_keys() {
        let m = sample();
        let plan = TestPlan {
            jokers: vec!["snow".into()],
            deck: Some(ItemRef {
                source: ItemSource::Vanilla,
                key: "b_blue".into(),
            }),
            stake: 0,
            dollars: 25,
            ..Default::default()
        };
        let lua = plan_lua(&m, &plan, 1_700_000_000).unwrap();
        assert!(lua.contains("created = 1700000000,"));
        assert!(lua.contains("jokers = { \"j_demo_snow\" },"));
        assert!(lua.contains("deck = \"b_blue\","));
        assert!(lua.contains("stake = 1,"));
        assert!(lua.contains("dollars = 25,"));
        assert!(lua.contains("menu_only = false,"));
        assert!(lua.contains("mod = \"Demo \\\"mod\\\"\","));
    }

    #[test]
    fn empty_plan_only_opens_the_game() {
        let m = sample();
        let lua = plan_lua(&m, &TestPlan::default(), 1).unwrap();
        assert!(lua.contains("menu_only = true,"));
    }

    #[test]
    fn writes_and_removes_helper_mod() {
        let tmp = tempfile::tempdir().unwrap();
        write_test_mod(tmp.path(), "return {}").unwrap();
        let dir = tmp.path().join(TEST_MOD_FOLDER);
        assert!(dir.join("main.lua").exists());
        assert!(dir.join("plan.lua").exists());
        let manifest: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(manifest["main_file"], "main.lua");
        assert!(
            crate::install::list_installed(tmp.path())
                .unwrap()
                .is_empty(),
            "helper mod must not show as installed"
        );
        remove_test_mod(tmp.path()).unwrap();
        assert!(!dir.exists());
        remove_test_mod(tmp.path()).unwrap();
    }

    /// Runs the helper mod in a stand-in for Balatro + Steamodded. Skipped
    /// when no lua interpreter is on PATH.
    fn run_harness(plan: &str) -> Option<String> {
        let bin = ["luajit", "lua5.1", "lua", "lua5.4"].into_iter().find(|b| {
            std::process::Command::new(b)
                .arg("-v")
                .output()
                .is_ok_and(|o| o.status.success())
        });
        let Some(bin) = bin else {
            eprintln!("skipping test run harness; lua not on PATH");
            return None;
        };
        let tmp = tempfile::tempdir().unwrap();
        write_test_mod(tmp.path(), plan).unwrap();
        let harness = tmp.path().join("harness.lua");
        std::fs::write(&harness, include_str!("testrun_harness.lua")).unwrap();
        let out = std::process::Command::new(bin)
            .arg(&harness)
            .arg(tmp.path().join(TEST_MOD_FOLDER))
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        assert!(
            out.status.success(),
            "harness failed: {stdout}{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Some(stdout)
    }

    #[test]
    fn helper_mod_starts_a_run_and_blocks_saves() {
        let m = sample();
        let plan = TestPlan {
            jokers: vec!["snow".into()],
            deck: Some(ItemRef {
                source: ItemSource::Vanilla,
                key: "b_blue".into(),
            }),
            stake: 3,
            dollars: 25,
            ..Default::default()
        };
        let lua = plan_lua(&m, &plan, crate::model::now_unix()).unwrap();
        let Some(out) = run_harness(&lua) else { return };
        assert!(out.contains("pushed=kill\n"), "{out}");
        assert!(out.contains("written=config/foo.jkr\n"), "{out}");
        assert!(out.contains("plan_left=false"), "{out}");
        assert!(
            out.contains("start_run deck=Blue Deck stake=3 challenge=nil"),
            "{out}"
        );
        assert!(out.contains("dollars 25"), "{out}");
        assert!(out.contains("add_card j_demo_snow"), "{out}");
        assert_eq!(out.matches("start_run").count(), 1, "{out}");
    }

    #[test]
    fn helper_mod_ignores_stale_plans() {
        let m = sample();
        let plan = TestPlan {
            jokers: vec!["snow".into()],
            ..Default::default()
        };
        let lua = plan_lua(&m, &plan, 1).unwrap();
        let Some(out) = run_harness(&lua) else { return };
        assert!(!out.contains("start_run"), "{out}");
        assert!(out.contains("pushed=save_run,kill"), "{out}");
        assert!(out.contains("plan_left=false"), "{out}");
    }

    #[test]
    fn helper_mod_full_plan_in_fake_game() {
        // Hand-written plan with every kind, as plan_lua would emit it.
        let lua = format!(
            r#"return {{ created = {}, menu_only = false, stake = 1, dollars = 0,
                deck = nil, challenge = "c_demo_hard", blind = "bl_demo_wall",
                jokers = {{ "j_demo_snow" }}, consumables = {{ "c_demo_gild" }},
                vouchers = {{ "v_demo_v" }}, tags = {{ "tag_demo_t" }},
                boosters = {{ "p_demo_pack", "p_demo_pack2" }},
                card_mods = {{ {{ kind = "enhancement", key = "m_demo_glass" }},
                               {{ kind = "seal", key = "demo_s" }} }} }}"#,
            crate::model::now_unix()
        );
        let Some(out) = run_harness(&lua) else { return };
        for want in [
            "challenge=c_demo_hard",
            "boss bl_demo_wall",
            "next boss bl_vanilla_boss",
            "redeem voucher",
            "add_card c_demo_gild",
            "tag tag_demo_t immediate",
            "card2 enh",
            "card4 seal demo_s",
            "open p_demo_pack\n",
            "shop booster p_demo_pack2",
        ] {
            assert!(out.contains(want), "missing {want}: {out}");
        }
        assert_eq!(out.matches("shop booster").count(), 1, "{out}");
    }
}
