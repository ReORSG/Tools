use serde_json::{json, Value};
use tools_core::dispatch;

fn invoke(operation: &str, input: Value) -> Result<Value, String> {
    dispatch::invoke(&json!({"operation":operation,"input":input}))
}

#[test]
fn dragged_formation_is_renumbered_and_selected() {
    let rows: Vec<_> = ["a", "b", "c"]
        .iter()
        .enumerate()
        .map(|(i, name)| json!({"id":i+1,"name":name,"description":"","positions":[]}))
        .collect();
    let run = |source, target| {
        invoke(
            "formation.editor_reorder",
            json!({"source":source,"target":target,"formations":rows}),
        )
    };
    for (source, target, expected) in [(0, 2, ["b", "c", "a"]), (2, 0, ["c", "a", "b"])] {
        let result = run(source, target).unwrap();
        assert_eq!(result["active_id"], target + 1);
        for (index, name) in expected.iter().enumerate() {
            assert_eq!(result["formations"][index]["name"], *name);
            assert_eq!(result["formations"][index]["id"], index + 1);
        }
    }
    assert!(run(3, 0).is_err());
}

#[test]
fn candidate_patches_match_native_edits() {
    use tools_core::gacha::CandidateAction;
    for (action, index, patch, expected) in [
        ("remove", 0, json!({"remove":0}), vec![2, 3]),
        ("up", 0, Value::Null, vec![1, 2, 3]),
        ("down", 2, Value::Null, vec![1, 2, 3]),
        ("up", 1, json!({"swap":[1,0]}), vec![2, 1, 3]),
        ("down", 1, json!({"swap":[1,2]}), vec![1, 3, 2]),
    ] {
        let mut rows = vec![1, 2, 3];
        let actual = invoke(
            "gacha.editor_change",
            json!({"index":index,"length":rows.len(),"action":action}),
        )
        .unwrap();
        assert_eq!(actual, patch);
        let edit: CandidateAction = serde_json::from_value(json!(action)).unwrap();
        assert_eq!(edit.apply(&mut rows, index), !actual.is_null());
        assert_eq!(rows, expected);
    }
}

#[test]
fn quest_routes_and_skills_keep_distinct_id_limits() {
    let route = |text| invoke("quest.editor_route_id", json!({"text":text}));
    assert_eq!(route("4294967295").unwrap(), u32::MAX);
    for text in ["01", " 1", "4294967296", ""] {
        assert!(route(text).is_err())
    }
    let mapping = |key, id| tools_core::quest_routes::mapping(&json!([[key, id]]));
    assert_eq!(
        mapping("story/1110102", 1110102).unwrap(),
        json!({"story/1110102":1110102})
    );
    assert!(mapping("story/1110102", 1110103).is_err());
    assert!(mapping("story/11101", 11101).is_err());
    for id in [1100001, 1100004, 1100005, 1100008] {
        assert!(mapping("hall", id).is_ok());
    }
    for id in [1100000, 1100009, 1101001] {
        assert!(mapping("hall", id).is_err());
    }
    let candidate = tools_core::quest_routes::classify(1110102).unwrap();
    assert_eq!(candidate["episode"], 1);
    assert_eq!(candidate["section"], 2);
    assert!(mapping("story/011101", 11101).is_err());
    assert!(mapping("story/15101", 15101).is_err());
    for (id, duplicate) in [
        ("0", false),
        ("1", true),
        ("01", false),
        ("4294967295", false),
    ] {
        assert_eq!(
            invoke(
                "quest.editor_duplicate_skills",
                json!({"first":id,"second":id})
            )
            .unwrap(),
            duplicate
        );
    }
}

#[test]
fn preview_gaps_and_reaction_ties_keep_first_marker() {
    let intervals=invoke("motion.preview_intervals",json!({
        "sequence":{"start_tick":1,"stages":["a","b"],"stage_ids":["one","two"],"wait_after_ticks":[4,0],"movement_after":[null,null]},
        "durations":[2,3]
    })).unwrap();
    let sample = |tick| {
        invoke("motion.preview_frame",json!({"tick":tick,"intervals":intervals,"origin":[3,4],
        "markers":[[3,"reaction_motion","defender","first"],[3,"reaction_motion","defender","second"],[7,"reaction_motion","attacker","ignore"]]})).unwrap()
    };
    assert_eq!(sample(0)["reaction"], json!({"motion":"wait","frame":0}));
    assert_eq!(sample(3)["active"], json!([0, 1]));
    assert_eq!(sample(5)["attacker"]["frame"], 1);
    assert_eq!(sample(7)["attacker"]["frame"], 0);
    assert_eq!(sample(8)["reaction"], json!({"motion":"first","frame":5}));
    assert_eq!(sample(8)["nearby"], json!([2]));
}

#[test]
fn atlas_canvas_clamps_extreme_aspect_ratios_and_zoom() {
    let extent = invoke("atlas.sheet", json!({"size":[3200,1]})).unwrap();
    assert_eq!(extent["height"], 1.0);
    assert_eq!(extent["width"], 1600.0);
    for (bounds, expected) in [([0, 24], 0.05), ([224, 124], 1.0), ([4000, 4000], 3.0)] {
        assert_eq!(
            invoke("atlas.fit", json!({"size":[200,100],"bounds":bounds})).unwrap(),
            expected
        );
    }
}

#[test]
fn character_editor_accepts_padded_digits_without_coercing_invalid_fields() {
    let parts = json!({"variant":99,"flag":2,"base":9999});
    for fields in [
        json!({"id":"\u{feff}009929999 "}),
        json!({"id":9929999}),
        json!({"variant":"099","flag":"2","base":"9999"}),
    ] {
        assert_eq!(invoke("character.editor_id", fields).unwrap(), parts);
    }
    for id in [
        json!(null),
        json!(""),
        json!("1e3"),
        json!(true),
        json!(1000.5),
        json!("\u{85}1000"),
        json!(9930000),
    ] {
        assert_eq!(
            invoke("character.editor_id", json!({"id":id})).unwrap(),
            Value::Null
        );
    }
    assert_eq!(
        invoke(
            "character.editor_id",
            json!({"variant":"0","flag":"","base":"1000"})
        )
        .unwrap(),
        Value::Null
    );
}
