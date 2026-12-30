mod common;

use common::{assert_same, invoke, try_invoke};
use serde_json::{Value, json};
use std::sync::LazyLock;
use tools_core::{character, formation, masters, quest, resource, tactics};

static BASELINE: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("fixtures/python_baseline.json")).expect("fixture JSON")
});

#[test]
fn formation_python() {
    let x = &BASELINE["formation"];
    assert_eq!(
        invoke("formation.normalize", json!({"csv":x["input"]}))["csv"],
        x["expected"]
    );
}

#[test]
fn formation_effects_drop_zero_modifiers_and_reject_conflicts() {
    assert_eq!(
        formation::normalize_effect("BOTH_ALL_SPDUP0|ATKDOWN5").unwrap(),
        "BOTH_ALL_ATKDOWN5"
    );
    assert!(formation::normalize_effect("CB_ALL_ATKDOWN1|ATKUP10").is_err());
}

#[test]
fn gacha_python() {
    let x = &BASELINE["gacha"];
    assert_eq!(
        invoke(
            "gacha.validate",
            json!({"table":x["table"],"valid_ids":x["valid_ids"]})
        ),
        x["expected"]
    );
}

#[test]
fn gacha_rejects_duplicate_characters_across_rarities() {
    let input = json!({
        "table": {"R":[1000], "SR":[1000], "SSR":[1002], "UR":[1003]},
        "valid_ids": [1000, 1001, 1002, 1003]
    });
    assert!(try_invoke("gacha.validate", input).is_err());
}

#[test]
fn character_id_variant_must_match_bp() {
    assert_eq!(
        character::character_id(1_311_234, Some(13)).unwrap(),
        (13, 1, 1234)
    );
    assert!(character::character_id(1_311_234, Some(12)).is_err());
}

#[test]
fn character_speed_accepts_32_and_rejects_33() {
    let validate = |speed| {
        let rows = json!([[1000, 0, 10, 100, 20, 30, speed, 0, 0, 0, 0, 0, 0, 0]]);
        character::validate_rows(&rows, character::References::default())
    };
    assert!(validate(32).is_ok());
    assert!(validate(33).is_err());
}

#[test]
fn character_names_follow_individual_collection_and_chara_no() {
    let collections = json!({
        "1234": {"name": "Title Alice", "charaNo": 2002},
        "1235": {"charaNo": 2002},
        "1236": {"name": "Bob", "charaNo": 2000},
        "1237": {"charaNo": 2000},
        "1238": {"charaNo": 2999},
        "1239": {"name": "Unmatched", "charaNo": 2002},
        "STICK": {"unitList": [{"charaName": "Wrong"}, {"charaName": "Alice"}]}
    });
    assert_eq!(
        character::display_names(
            &[1234, 11234, 1301234, 1235, 1236, 1237, 1238, 1239, 2002],
            &collections
        ),
        json!({"1234":"Title Alice","11234":"Title Alice","1301234":"Title Alice",
               "1235":"Alice","1236":"Bob","1239":"Unmatched"})
    );
    assert_eq!(
        character::collection_groups(&[1234, 1301234])[&1234],
        vec![1234, 1301234]
    );
    assert_eq!(
        character::preview_path(&collections["1234"]).unwrap(),
        "assets/image/character/sprite/mini_2002_r.ExportJson"
    );
}

#[test]
fn skill_rows_match_python() {
    assert_eq!(
        invoke(
            "masters.validate",
            json!({"kind":"skill","rows":BASELINE["skill"]["rows"]})
        ),
        BASELINE["skill"]["expected"]
    );
}

#[test]
fn ability_rules_match_python() {
    assert_eq!(
        invoke(
            "effects.validate",
            json!({"kind":"ability","rules":BASELINE["effect_dictionary"]["rules"]})
        ),
        BASELINE["effect_dictionary"]["rules"]
    );
}

#[test]
fn tactics_classifies_strength_and_control_effects() {
    assert_eq!(
        tactics::effect_kind("ON_CB_BUFF_ATK"),
        Some(tactics::EffectKind::Strength)
    );
    assert_eq!(
        tactics::effect_kind("BLOCK_SURPRISE"),
        Some(tactics::EffectKind::Control)
    );
}

#[test]
fn tactics_rejects_excessive_time_limits() {
    assert!(tactics::validate_limit("Time", "71582789").is_err());
}

#[test]
fn offline_item_rejects_an_alias_for_gold() {
    assert!(
        masters::validate_rows(
            masters::Kind::OfflineItem,
            &[vec!["2".into(), "別名".into(), "".into()]],
            &Default::default()
        )
        .is_err()
    );
}

#[test]
fn quest_generation_python() {
    let x = &BASELINE["quest_random"];
    let got = invoke(
        "quest.generate",
        json!({"config":x["config"],"enemy_ids":x["enemy_ids"],"skill_ids":x["skill_ids"],"item_ids":x["item_ids"]}),
    );
    assert_eq!(got, x["expected"]);
    for doc in got.as_array().unwrap() {
        assert!(quest::validate(doc).is_empty());
        let encoded = quest::serialize(doc).unwrap();
        let reparsed = quest::parse(encoded.as_bytes()).unwrap();
        assert!(quest::validate(&reparsed).is_empty());
    }
}

#[test]
fn quest_speed_entries_match_python() {
    assert_eq!(quest::speed_entries(), BASELINE["speed"]);
}

fn quest_with_multi_slot_enemy() -> Value {
    json!({
        "ap_cost":10, "clear_rewards":[],
        "enemy_status":{"1000":{
            "attribute":0, "hp":100, "attack":10, "defense":5, "speed":12, "skill1":0,
            "skill2":0, "gold":1, "objecttype":0, "animationeffect":0
        }},
        "wave1":{"placement":{"mode":"fixed","slots":{"1":{
            "id":1000, "multi":[2], "drop":{"2":{"probability":0.5,"count":3}}, "bosstype":0
        }}}}
    })
}

#[test]
fn quest_drop_plan_preserves_counts_and_rejects_reapplication() {
    let doc = quest_with_multi_slot_enemy();
    assert!(quest::validate(&doc).is_empty());
    let plan = quest::plan_drop_rates(&doc, "quest", "", "2", "25", false, "1").unwrap();
    assert_eq!(plan.changes.len(), 1);
    let changed = quest::apply_drop_rates(&doc, &plan).unwrap();
    assert_eq!(
        changed["wave1"]["placement"]["slots"]["1"]["drop"]["2"]["probability"],
        json!(0.25)
    );
    assert_eq!(
        changed["wave1"]["placement"]["slots"]["1"]["drop"]["2"]["count"],
        3
    );
    assert!(quest::apply_drop_rates(&changed, &plan).is_err());
}

#[test]
fn quest_rejects_a_second_enemy_in_an_occupied_slot() {
    let mut doc = quest_with_multi_slot_enemy();
    doc["wave1"]["placement"]["slots"]["2"] = json!({"id":1000,"multi":[],"drop":{},"bosstype":0});
    assert!(
        quest::validate(&doc)
            .iter()
            .any(|f| f.code == "QUEST_SLOT_OCCUPIED")
    );
}

#[test]
fn motion_python() {
    let x = &BASELINE["motion"];
    let timeline = invoke("motion.timeline", json!({"project":x["project"]}));
    assert_same(&timeline, &x["expected"], "timeline");
    let position = invoke(
        "motion.position_at_tick",
        json!({"project":x["project"],"actor_id":"actor","tick":7}),
    );
    assert_same(&position, &x["position_at_tick_7"], "position");
}

#[test]
fn json_rejects_duplicate_keys_and_nan() {
    assert!(tools_core::json::parse(br#"{"a":1,"a":2}"#, 100).is_err());
    assert!(tools_core::json::parse(br#"{"a":NaN}"#, 100).is_err());
}

#[test]
fn csv_rejects_unterminated_quotes_and_preserves_quoted_newlines() {
    assert!(tools_core::csv::parse("a,\"unterminated", 1024, 10).is_err());
    let rows = tools_core::csv::parse("a,\"b\r\nc\"\r\n", 1024, 10).unwrap();
    assert_eq!(rows, vec![vec!["a".to_owned(), "b\r\nc".to_owned()]]);
}

#[test]
fn offline_item_icon_column_is_exact_and_rejects_paths() {
    let kind = masters::Kind::OfflineItem;
    let rows =
        masters::parse_csv(kind, b"ID,Name,IconFileName\n5,\"a,b\",item.png\n6,,\n").unwrap();
    assert!(masters::validate_rows(kind, &rows, &Default::default()).is_ok());
    for invalid in [
        "../item.png",
        "folder/item.png",
        "folder\\item.png",
        "https://host/item.png",
        "item",
    ] {
        let rows = vec![vec!["5".into(), "Item".into(), invalid.into()]];
        assert!(masters::validate_rows(kind, &rows, &Default::default()).is_err());
    }
    for raw in [
        "ID,Name,Description\n5,Item,",
        "ID,Name,IconFileName,\n5,Item,,",
        "ID,Name,IconFileName\n5,Item,,",
    ] {
        assert!(masters::parse_csv(kind, raw.as_bytes()).is_err());
    }
}

#[test]
fn boss_limit_uses_worst_case_across_all_waves() {
    let mut doc = BASELINE["quest_random"]["expected"][0].clone();
    let boss = json!({"id":1000,"multi":[],"drop":{},"bosstype":1});
    let fixed = json!({"placement":{"mode":"fixed","slots":{"1":boss}}});
    for wave in 1..=4 {
        doc[format!("wave{wave}")] = fixed.clone();
    }
    doc["wave1"]["placement"]["slots"]["1"]["multi"] = json!([3]);
    let has_finding = |doc: &Value, code| {
        quest::validate(doc)
            .iter()
            .any(|finding| finding.code == code)
    };
    assert!(
        quest::validate(&doc).is_empty(),
        "{:?}",
        quest::validate(&doc)
    );
    let mut excessive_total = doc.clone();
    excessive_total["wave5"] = fixed.clone();
    assert!(has_finding(&excessive_total, "QUEST_BOSS_COUNT"));
    let mut excessive_fixed = doc.clone();
    excessive_fixed["wave1"]["placement"]["slots"]["2"] = boss;
    assert!(has_finding(&excessive_fixed, "QUEST_WAVE_BOSS_COUNT"));
    doc["wave2"]["placement"] = json!({"mode":"auto","min_count":1,"max_count":1,
        "candidates":[{"id":1000,"drop":{"2":{"probability":0,"count":1}},"bosstype":3}]});
    assert!(quest::validate(&doc).is_empty());
    doc["wave2"]["placement"]["max_count"] = json!(2);
    assert!(has_finding(&doc, "QUEST_WAVE_BOSS_COUNT"));
    doc["wave2"]["placement"]["candidates"][0]["bosstype"] = json!(0);
    assert!(quest::validate(&doc).is_empty());
}

#[test]
fn quest_reward_capacity_includes_ap_based_drops() {
    let mut doc = BASELINE["quest_random"]["expected"][0].clone();
    doc["ap_cost"] = json!(1);
    doc["clear_rewards"] = json!([{"item_id":3,"count":9007199254740991u64}]);
    assert!(quest::reward_capacity(&doc).is_err());
    doc["ap_cost"] = json!(0);
    assert!(quest::reward_capacity(&doc).is_ok());
}

#[test]
fn dictionary_grouping() {
    let hash = resource::sha256(b"a");
    let other = resource::sha256(b"b");
    let files = vec![
        resource::AssetMetadata {
            path: "b/x.png".into(),
            sha256: hash.clone(),
        },
        resource::AssetMetadata {
            path: "a/x.png".into(),
            sha256: hash.clone(),
        },
        resource::AssetMetadata {
            path: "c/x.png".into(),
            sha256: other.clone(),
        },
        resource::AssetMetadata {
            path: "root.png".into(),
            sha256: other.clone(),
        },
    ];
    let d = resource::compile_dictionary(&files).unwrap();
    let png = &d["outputs"]["out/dict/png/assets_dict.json"];
    assert_eq!(
        png["directories"],
        json!(["./assets", "./assets/a", "./assets/b", "./assets/c"])
    );
    assert_eq!(png["files"], json!({"root.png":[0], "x.png":[1,2,3]}));
    assert_eq!(
        png["hash_groups"],
        json!({"x.png":{(hash):[1,2],(other.clone()):[3]}})
    );
    assert_eq!(
        d["outputs"]["out/dict/jpg/assets_dict.json"],
        json!({"directories":[],"files":{},"hash_groups":{}})
    );
    let mut reversed = files;
    reversed.reverse();
    assert_eq!(d, resource::compile_dictionary(&reversed).unwrap());
    reversed.push(resource::AssetMetadata {
        path: "d/X.PNG".into(),
        sha256: other,
    });
    assert!(resource::compile_dictionary(&reversed).is_err());
    assert!(
        resource::compile_compact_dictionary(vec![
            ("a/x.png".into(), None),
            ("b/X.PNG".into(), None)
        ])
        .is_err()
    );
}
