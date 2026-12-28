use serde_json::{json, Value};
use std::collections::BTreeSet;
use tools_core::{decimal, dispatch, motion_edit, quest};
mod common;
use common::same;

#[test]
fn quest_publication_reports_the_first_skill_field_and_its_raw_value() {
    let raw = br#"{"enemy_status":{"1000":{"skill1":"15","skill2":false}}}"#;
    let error = tools_core::public_data::publish_quest(raw, 12, &BTreeSet::new(), &BTreeSet::new())
        .unwrap_err();
    assert_eq!(
        error,
        "Quest 12/EnemyID 1000/skill1: \"15\": Skill Master ID missing"
    );
}
fn fixture() -> Value {
    tools_core::json::parse(
        include_bytes!("fixtures/phase2b_baseline.json"),
        32 * 1024 * 1024,
    )
    .expect("phase2b fixture")
}
fn call(op: &str, v: Value) -> Value {
    dispatch::invoke(&json!({"operation":op,"input":v})).unwrap_or_else(|e| panic!("{op}: {e}"))
}
#[test]
fn description_oracle() {
    let f = fixture();
    for row in f["descriptions"].as_array().unwrap() {
        let got = call(
            "masters.description",
            json!({"kind":row["kind"],"description":row["description"],"row":row["row"],"schema":row["schema"]}),
        );
        assert!(
            same(&got, &row["expected"]),
            "{}: got {got}; expected {}",
            row["description"],
            row["expected"]
        );
    }
}
#[test]
fn statistics_oracle() {
    let f = fixture();
    let s = &f["statistics"];
    assert!(same(
        &call("character.statistics", json!({"rows":s["rows"]})),
        &s["expected"]
    ));
}
#[test]
fn motion_edits_oracle() {
    let f = fixture();
    let m = &f["motion"];
    let ids = (1..=6).map(|i| format!("stage_{i}")).collect();
    let p = motion_edit::new_project(ids).unwrap();
    assert!(same(&p, &m["initial"]));
    let p = motion_edit::edit(
        &p,
        "activate_preview",
        &json!({"key":"normal_attack"}),
        vec![],
    )
    .unwrap();
    assert!(same(&p, &m["activated"]));
    let mut p = p;
    p["sequences"][0]["action"] = json!("custom_sequence");
    p["sequences"][0]["approved"] = json!(true);
    let p = motion_edit::edit(&p, "commit_preview", &json!({}), vec![]).unwrap();
    assert!(same(&p, &m["committed"]));
    let p = motion_edit::edit(
        &p,
        "reorder_stage",
        &json!({"sequence_id":"preset_normal_attack","source_index":0,"target_index":2}),
        vec![],
    )
    .unwrap();
    assert!(same(&p, &m["reordered"]));
    let p = motion_edit::edit(
        &p,
        "insert_stage",
        &json!({"sequence_id":"preset_normal_attack","motion":"damage","index":1}),
        vec!["stage_new".into()],
    )
    .unwrap();
    let p = motion_edit::edit(
        &p,
        "set_wait",
        &json!({"sequence_id":"preset_normal_attack","index":0,"ticks":15}),
        vec![],
    )
    .unwrap();
    assert_eq!(p["sequences"][0]["wait_after_ticks"][0], 15);
    let p = motion_edit::edit(
        &p,
        "remove_stage",
        &json!({"sequence_id":"preset_normal_attack","index":1}),
        vec![],
    )
    .unwrap();
    assert_eq!(p["sequences"][0]["stages"].as_array().unwrap().len(), 3);
}
#[test]
fn exact_quest_decimal() {
    let nested = tools_core::json::parse(
        br#"{"a":[-0,1.2300e-3,{"b":"a\nb","c":null}], "d":[]}"#,
        256,
    )
    .unwrap();
    assert_eq!(
        decimal::emit(&nested).unwrap(),
        r#"{"a":[0,0.00123,{"b":"a\nb","c":null}],"d":[]}"#
    );
    let f = fixture();
    let d = &f["decimal"];
    let doc = quest::parse(d["document"].as_str().unwrap().as_bytes()).unwrap();
    assert_eq!(
        quest::serialize(&doc).unwrap(),
        d["serialized"].as_str().unwrap()
    );
    for s in ["1.00000000000000000001", "1e-400", "-1e-400"] {
        let v = quest::parse(s.as_bytes()).unwrap();
        assert!(quest::ensure_probability(&v).is_err());
    }
    assert!(quest::ensure_probability(&quest::parse(b"1e-40").unwrap()).is_ok());
    assert!(quest::parse(br#"{"a":1,"\u0061":2}"#).is_err());
    assert_eq!(
        decimal::Decimal::parse("1.23000e-3")
            .unwrap()
            .plain()
            .unwrap(),
        "0.00123"
    );
}
#[test]
fn quest_index_oracle() {
    let f = fixture();
    let expected = &f["index"];
    let mut entries = expected["items"].clone();
    for row in entries.as_array_mut().unwrap() {
        row.as_object_mut().unwrap().remove("title");
    }
    let got = call(
        "quest.index",
        json!({"entries":entries,"titles":{},"unmanaged_files":[],"locked":false}),
    );
    assert_eq!(got, *expected);
}
#[test]
fn preset_and_preview_oracle() {
    let f = fixture();
    let p = &f["presets"];
    let got = call("quest.presets_change", json!({"request":p["request"]}));
    assert_eq!(got["content"], p["expected_content"]);
    assert_eq!(got["sha256"], p["expected_sha256"]);
    let prev = &f["preview"];
    let got = call(
        "quest.preview",
        json!({"config":prev["config"],"entries":[],"revision":prev["expected"]["revision"],"enemy_ids":prev["enemy_ids"],"skill_ids":prev["skill_ids"],"items":prev["items"]}),
    );
    assert!(same(&got, &prev["expected"]), "preview {got}");
}
#[test]
fn public_bytes_oracle() {
    let f = fixture();
    let p = &f["public"];
    let got = call(
        "public.collect",
        json!({"input_bytes":p["input_bytes"],"assets":p["assets"],"options":{"include_quests":true,"include_dictionaries":true}}),
    );
    assert_eq!(got["outputs"], p["outputs"]);
}

#[test]
fn public_gacha_rejects_initial_distribution_characters() {
    let f = fixture();
    let mut input = f["public"]["input_bytes"].clone();
    let master = "out/assets/data/character/character_master.csv";
    let raw: Vec<u8> = serde_json::from_value(input[master].clone()).unwrap();
    let mut csv = String::from_utf8(raw).unwrap();
    for (id, bp) in [(1002, 1), (1003, 1), (1004, 1), (1005, 0)] {
        csv.push_str(&format!("{id},0,{bp},100,10,10,1,1,0,1,0,0,0,0\n"));
    }
    input[master] = json!(csv.as_bytes());
    for kind in ["rare", "normal"] {
        let path = tools_core::tool_catalog::gacha_path(kind, 0).unwrap();
        input[path] = json!(json!({"R":[1001],"SR":[1002],"SSR":[1003],"UR":[1004]})
            .to_string()
            .as_bytes());
    }
    let request = |input: Value| json!({"operation":"public.collect","input":{"input_bytes":input,"assets":[],"options":{"include_gacha":true}}});
    assert!(tools_core::dispatch::invoke(&request(input.clone())).is_ok());
    let path = tools_core::tool_catalog::gacha_path("rare", 0).unwrap();
    input[path] = json!(json!({"R":[1005],"SR":[1002],"SSR":[1003],"UR":[1004]})
        .to_string()
        .as_bytes());
    assert!(tools_core::dispatch::invoke(&request(input))
        .unwrap_err()
        .contains("BP=0"));
}
#[test]
fn quest_route_and_draft() {
    let result = call(
        "quest.route_import",
        json!({"format":"tsv","content":"button_key\tquest_id\nbutton-a\t110001\n"}),
    );
    assert_eq!(result, json!([["button-a", 110001]]));
    assert_eq!(
        call("quest.route_classify", json!({"id":11000102})),
        json!({"kind":"ゼロ","part":1,"incremental":"00","episode":1,"section":2})
    );
    let draft = call(
        "draft.create",
        json!({"tool":"quest","path":"out/quest/1.json","data":{},"saved_at":"2026-12-16T00:00:00+00:00"}),
    );
    let remap = call(
        "draft.remap_quest",
        json!({"content":draft["content"],"from":"out/quest/1.json","to":"out/quest/2.json"}),
    );
    let doc = tools_core::json::parse(remap["content"].as_str().unwrap().as_bytes(), 4096).unwrap();
    assert_eq!(doc["source_path"], "out/quest/2.json");
}

#[test]
fn quest_editor_repairs_exact_tokens_before_javascript_conversion() {
    let raw = r#"{"clear_rewards":[{"item_id":1,"count":9007199254740990.9}],"enemy_status":{"5":{"objecttype":0.0}},"wave1":{"placement":{"mode":"fixed","slots":{}}}}"#;
    let opened = call("quest.editor_open", json!({"content":raw}));
    assert_eq!(
        opened["document"]["clear_rewards"][0]["count"],
        "9007199254740990.9"
    );
    assert_eq!(opened["document"]["enemy_status"]["5"]["objecttype"], "0.0");
    assert!(dispatch::invoke(
        &json!({"operation":"quest.editor_json_check","input":{"content":raw}})
    )
    .is_err());
    let doc = json!({"clear_rewards":[],"enemy_status":{},"wave2":{"placement":{"mode":"fixed","slots":{}}},"wave4":{"placement":{"mode":"auto","candidates":[],"min_count":1,"max_count":1}}});
    let result = call(
        "quest.editor_wave_change",
        json!({"document":doc,"selected":"wave2","action":"copy"}),
    );
    assert_eq!(result["selected"], "wave2");
    assert_eq!(result["document"]["wave1"], result["document"]["wave2"]);
    assert_eq!(result["document"]["wave3"], doc["wave4"]);
    let dropped = call("quest.editor_drop_tsv", json!({"text":"301\t12.5\t2"}));
    assert_eq!(dropped, json!({"301":{"probability":0.125,"count":2}}));
}

#[test]
fn formation_editor_keeps_effects_when_swapping_grids() {
    let csv = "ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect\r\n7,Test,,1,BATTLE_ALL_ATKUP5,2,CB_ALL_DEFDOWN2,,,,,,\r\n";
    let rows = call("formation.editor_import", json!({"csv":csv}));
    let moved = call(
        "formation.editor_move",
        json!({"formation":rows[0],"source":1,"target":2}),
    );
    assert_eq!(moved["swapped"], true);
    assert_eq!(moved["formation"]["positions"][0]["defense_correction"], -2);
    assert_eq!(moved["formation"]["positions"][1]["attack_correction"], 5);
    let normalized = call(
        "formation.editor_renumber",
        json!({"formations":[moved["formation"]],"selection":0}),
    );
    assert_eq!(normalized["active_id"], 1);
    let output = call(
        "formation.editor_csv",
        json!({"formations":normalized["formations"],"bom":false}),
    );
    assert!(output
        .as_str()
        .unwrap()
        .contains("1,CB_ALL_DEFDOWN2,2,BATTLE_ALL_ATKUP5"));
}

#[test]
fn motion_preview_timing_and_position() {
    let seq = json!({"start_tick":0,"stages":["attack_in","attack"],"stage_ids":["a","b"],"wait_after_ticks":[2,0],"movement_after":[{"target":[6,8],"speed_px_per_tick":2,"start_on":"motion_start"},null]});
    let intervals = call(
        "motion.preview_intervals",
        json!({"sequence":seq,"durations":[3,4]}),
    );
    assert_eq!(intervals[0]["movementTicks"], 5);
    assert_eq!(intervals[1]["start"], 7);
    assert_eq!(
        call(
            "motion.preview_marker_tick",
            json!({"when":{"anchor":"stage_end","offset_ticks":-1},"interval":intervals[0]})
        ),
        2
    );
    let position = call(
        "motion.preview_position",
        json!({"origin":[0,0],"intervals":intervals,"tick":5}),
    );
    assert!(same(&position, &json!([6, 8])));
}
