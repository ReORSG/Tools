mod common;

use common::{assert_same, invoke, try_invoke};
use serde_json::{json, Value};

#[test]
fn dragged_formation_is_renumbered_and_selected() {
    let rows: Vec<_> = ["a", "b", "c"]
        .iter()
        .enumerate()
        .map(|(i, name)| json!({"id":i+1,"name":name,"description":"","positions":[]}))
        .collect();
    let run = |source, target| {
        try_invoke(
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
        );
        assert_eq!(actual, patch, "{action} at {index}");
        let edit: CandidateAction = serde_json::from_value(json!(action)).unwrap();
        assert_eq!(edit.apply(&mut rows, index), !actual.is_null());
        assert_eq!(rows, expected);
    }
}

#[test]
fn quest_route_ids_require_canonical_u32_text() {
    let route = |text| try_invoke("quest.editor_route_id", json!({"text":text}));
    assert_eq!(route("4294967295").unwrap(), u32::MAX);
    for text in ["01", " 1", "4294967296", ""] {
        assert!(route(text).is_err(), "{text:?}");
    }
}

#[test]
fn quest_route_mapping_checks_story_keys_and_hall_ranges() {
    let mapping = |key, id| tools_core::quest_routes::mapping(&json!([[key, id]]));
    assert_eq!(
        mapping("story/1110102", 1110102).unwrap(),
        json!({"story/1110102":1110102})
    );
    assert!(mapping("story/1110102", 1110103).is_err());
    assert!(mapping("story/11101", 11101).is_err());
    assert!(mapping("story/011101", 11101).is_err());
    assert!(mapping("story/15101", 15101).is_err());
    for id in [1100001, 1100004, 1100005, 1100008] {
        assert!(mapping("hall", id).is_ok(), "hall id {id}");
    }
    for id in [1100000, 1100009, 1101001] {
        assert!(mapping("hall", id).is_err(), "hall id {id}");
    }
    let candidate = tools_core::quest_routes::classify(1110102).unwrap();
    assert_eq!(candidate["episode"], 1);
    assert_eq!(candidate["section"], 2);
}

#[test]
fn quest_duplicate_skills_require_valid_ids() {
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
            ),
            duplicate,
            "skill id {id}"
        );
    }
}

#[test]
fn preview_gaps_and_reaction_ties_keep_first_marker() {
    let intervals = invoke(
        "motion.preview_intervals",
        json!({
            "sequence": {
                "start_tick": 1,
                "stages": ["a", "b"],
                "stage_ids": ["one", "two"],
                "wait_after_ticks": [4, 0],
                "movement_after": [null, null]
            },
            "durations": [2, 3]
        }),
    );
    let sample = |tick| {
        invoke(
            "motion.preview_frame",
            json!({
                "tick": tick,
                "intervals": intervals,
                "origin": [3, 4],
                "markers": [
                    [3, "reaction_motion", "defender", "first"],
                    [3, "reaction_motion", "defender", "second"],
                    [7, "reaction_motion", "attacker", "ignore"]
                ]
            }),
        )
    };
    assert_eq!(sample(0)["reaction"], json!({"motion":"wait","frame":0}));
    assert_eq!(sample(3)["active"], json!([0, 1]));
    assert_eq!(sample(5)["attacker"]["frame"], 1);
    assert_eq!(sample(7)["attacker"]["frame"], 0);
    let frame = sample(8);
    assert_eq!(frame["reaction"], json!({"motion":"first","frame":5}));
    assert_eq!(frame["nearby"], json!([2]));
}

#[test]
fn atlas_sheet_clamps_extreme_aspect_ratios() {
    let extent = invoke("atlas.sheet", json!({"size":[3200,1]}));
    assert_eq!(extent["height"], 1.0);
    assert_eq!(extent["width"], 1600.0);
}

#[test]
fn atlas_fit_clamps_zoom() {
    for (bounds, expected) in [([0, 24], 0.05), ([224, 124], 1.0), ([4000, 4000], 3.0)] {
        assert_eq!(
            invoke("atlas.fit", json!({"size":[200,100],"bounds":bounds})),
            expected,
            "bounds {bounds:?}"
        );
    }
}

#[test]
fn character_editor_accepts_padded_digits() {
    let parts = json!({"variant":99,"flag":2,"base":9999});
    for fields in [
        json!({"id":"\u{feff}009929999 "}),
        json!({"id":9929999}),
        json!({"variant":"099","flag":"2","base":"9999"}),
    ] {
        assert_eq!(invoke("character.editor_id", fields), parts);
    }
}

#[test]
fn character_editor_does_not_coerce_invalid_fields() {
    for fields in [
        json!({"id": null}),
        json!({"id": ""}),
        json!({"id": "1e3"}),
        json!({"id": true}),
        json!({"id": 1000.5}),
        json!({"id": "\u{85}1000"}),
        json!({"id": 9930000}),
        json!({"variant":"0","flag":"","base":"1000"}),
    ] {
        let context = fields.to_string();
        let result = invoke("character.editor_id", fields);
        assert_same(&result, &Value::Null, &context);
    }
}
