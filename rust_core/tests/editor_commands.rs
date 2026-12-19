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
