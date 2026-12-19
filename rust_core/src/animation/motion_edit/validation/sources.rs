use super::super::schema::{action, allowed, find_index, CUSTOM};
use super::issue;
use crate::motion;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn validate_assets(
    p: &Value,
    observed: &BTreeMap<String, String>,
    out: &mut Vec<motion::Issue>,
) {
    if let Some(assets) = p["assets"].as_object() {
        for (id, a) in assets {
            if !a.is_object() {
                out.push(issue("ASSET_SHAPE", id, "素材形式不正", false));
                continue;
            }
            if !a["sha256"]
                .as_str()
                .is_some_and(crate::resource::valid_digest)
            {
                out.push(issue("HASH_MISSING", id, "素材SHA-256不正", false));
            }
            let loc = a["local_path"].as_str().unwrap_or("");
            match observed.get(loc) {
                None => out.push(issue("ASSET_MISSING", loc, "素材がありません", false)),
                Some(actual) if a["sha256"] != actual.as_str() => {
                    out.push(issue("ASSET_CHANGED", loc, "素材変更あり", false))
                }
                _ => {}
            }
            if let Some(r) = a["unresolved_references"].as_array() {
                for _ in r {
                    out.push(issue("ASSET_UNRESOLVED", id, "素材参照未解決", false));
                }
            }
            if let Some(deps) = a["dependencies"].as_array() {
                for d in deps {
                    let loc = d["local_path"].as_str().unwrap_or("");
                    if !observed.get(loc).is_some_and(|h| d["sha256"] == h.as_str()) {
                        out.push(issue(
                            "DEPENDENCY_MISSING",
                            loc,
                            "依存素材なしまたは変更あり",
                            false,
                        ));
                    }
                }
            }
        }
    }
}

pub(super) fn validate_actors(p: &Value, out: &mut Vec<motion::Issue>) {
    if let Some(actors) = p["actors"].as_array() {
        for a in actors {
            let id = a["id"].as_str().unwrap_or("");
            if a["source_ref"]
                .as_str()
                .is_none_or(|k| p["assets"].get(k).is_none())
            {
                out.push(issue("ACTOR_ASSET", id, "Actor素材参照不正", false));
            }
            if !allowed(&a["team"], &["ally", "enemy"])
                || !a["formation_slot"]
                    .as_u64()
                    .is_some_and(|n| (1..=9).contains(&n))
            {
                out.push(issue("FORMATION", id, "陣営またはFormation番号不正", false));
            }
            if !a["scale"].as_f64().is_some_and(|n| n.is_finite())
                || !a["offset"]
                    .as_array()
                    .is_some_and(|v| v.iter().all(|x| x.as_f64().is_some_and(f64::is_finite)))
            {
                out.push(issue("ACTOR_COORD", id, "Actor座標または倍率不正", false));
            }
            if !a["scale"].as_f64().is_some_and(|n| n > 0.0) {
                out.push(issue("ACTOR_SCALE", id, "表示倍率不正", false));
            }
        }
    }
}

pub(super) fn validate_sequences(p: &Value, out: &mut Vec<motion::Issue>) {
    if let Some(seqs) = p["sequences"].as_array() {
        for s in seqs {
            let id = s["id"].as_str().unwrap_or("");
            let n = s["stages"].as_array().map_or(0, Vec::len);
            match s["action"].as_str() {
                Some(CUSTOM) if !(1..=motion::MAX_STAGES).contains(&n) => {
                    out.push(issue("STAGE_COUNT", id, "Motion件数不正", false))
                }
                Some(CUSTOM) => {}
                Some(a) if action(a).as_ref() == s["stages"].as_array() => {}
                _ => out.push(issue(
                    "STAGE_ORDER",
                    id,
                    "固定順序またはSequence種類不正",
                    false,
                )),
            }
            if !s["stage_ids"].as_array().is_some_and(|a| {
                a.len() == n
                    && a.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty()))
                    && a.iter()
                        .filter_map(Value::as_str)
                        .collect::<BTreeSet<_>>()
                        .len()
                        == n
            }) {
                out.push(issue("STAGE_IDS", id, "Motion識別子不正", false));
            }
            match s["wait_after_ticks"].as_array() {
                Some(a) if a.len() == n => {
                    if a.iter()
                        .any(|v| v.as_u64().is_none_or(|n| n > motion::MAX_TICKS))
                        || a.last().is_some_and(|x| x != &json!(0))
                    {
                        out.push(issue("STAGE_WAIT", id, "待機時間不正", false));
                    }
                }
                _ => out.push(issue("STAGE_WAITS", id, "待機時間件数不正", false)),
            }
            if s.get("movement_after").is_some()
                && !s["movement_after"].as_array().is_some_and(|a| {
                    a.len() == n
                        && a.iter().all(|v| motion::parse_movement(v).is_ok())
                        && a.last().is_none_or(Value::is_null)
                })
            {
                out.push(issue("MOVE_INVALID", id, "移動設定不正", false));
            }
            if s["actor_id"]
                .as_str()
                .is_none_or(|id| find_index(&p["actors"], id).is_err())
            {
                out.push(issue("SEQUENCE_ACTOR", id, "Actor参照不正", false));
            }
        }
    }
}
