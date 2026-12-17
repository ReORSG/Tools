use serde_json::{json, Value};
use tools_core::{decimal, dispatch, motion_edit, quest};
mod common;
use common::same;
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
fn quest_route_and_draft() {
    let result = call(
        "quest.route_import",
        json!({"format":"tsv","content":"button_key\tquest_id\nbutton-a\t110001\n"}),
    );
    assert_eq!(result, json!([["button-a", 110001]]));
    assert_eq!(
        call("quest.route_classify", json!({"id":110001})),
        json!({"kind":"ゼロ","part":1,"incremental":"00","episode":1})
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
