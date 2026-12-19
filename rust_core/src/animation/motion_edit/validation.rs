use super::schema::{action, allowed, arr, find_index, obj, valid_name, CUSTOM, EVENTS, MOTIONS};
use crate::{motion, Result};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn validate_effective(s: &Value, events: &Value, ctx: &str, export: bool) -> Vec<String> {
    let mut issues = Vec::new();
    let mut add = |x: &str| issues.push(format!("{ctx}: {x}"));
    let stages = s["stages"].as_array();
    let n = stages.map_or(0, Vec::len);
    if !(1..=motion::MAX_STAGES).contains(&n)
        || !stages.is_some_and(|a| a.iter().all(|v| allowed(v, MOTIONS)))
    {
        add("Motion名または件数不正");
    }
    let ids = s["stage_ids"].as_array();
    if !ids.is_some_and(|a| {
        a.len() == n
            && a.iter().all(|x| x.as_str().is_some_and(|s| !s.is_empty()))
            && a.iter()
                .filter_map(Value::as_str)
                .collect::<BTreeSet<_>>()
                .len()
                == n
    }) {
        add("Motion ID不正");
    }
    if !s["wait_after_ticks"].as_array().is_some_and(|a| {
        a.len() == n && a.iter().all(|v| v.as_u64().is_some()) && a.last() == Some(&json!(0))
    }) {
        add("待機時間不正");
    }
    if s.get("movement_after").is_some()
        && !s["movement_after"].as_array().is_some_and(|a| {
            a.len() == n
                && a.iter().all(|v| motion::parse_movement(v).is_ok())
                && a.last() == Some(&Value::Null)
        })
    {
        add("移動設定不正");
    }
    match s["action"].as_str() {
        Some(CUSTOM) => {}
        Some(a) if action(a).as_ref() == stages => {}
        _ => add("Sequence種類または固定順序不正"),
    }
    if export && s["approved"] != true {
        add("Sequence未承認");
    }
    let mut seen = BTreeSet::new();
    if let Some(events) = events.as_array() {
        for e in events {
            let id = e["id"].as_str().unwrap_or("");
            if id.is_empty() || !seen.insert(id) {
                add("イベントID重複または欠落");
            }
            let w = &e["when"];
            if !allowed(&e["type"], EVENTS)
                || !allowed(&w["anchor"], &["stage_start", "stage_end"])
                || w["sequence_id"] != s["id"]
                || !ids.is_some_and(|a| a.contains(&w["stage_id"]))
                || w["offset_ticks"]
                    .as_i64()
                    .is_none_or(|n| n.unsigned_abs() > motion::MAX_TICKS)
            {
                add("イベントの参照Motion/Offset不正");
            }
            if e.get("target_role").is_some()
                && !allowed(&e["target_role"], &["attacker", "defender"])
            {
                add("イベント対象役割不正");
            }
            if allowed(&e["type"], &["voice_request", "se_request"])
                && !e["settings"]["voice_identifier"].is_string()
            {
                add("Voice/SE識別子不正");
            }
            if e["type"] == "reaction_motion" && !allowed(&e["settings"]["motion"], MOTIONS) {
                add("被弾Motion不正");
            }
            if export
                && e["type"] != "annotation"
                && (e["approved"] != true
                    || !allowed(&e["evidence_status"], &["observed", "adopted"]))
            {
                add("イベント未承認");
            }
        }
    } else {
        add("イベント配列不正");
    }
    issues
}

pub fn validate_library(p: &Value, export: bool) -> Result<Vec<String>> {
    let mut issues = vec![];
    let bases = obj(&p["base_presets"])?;
    for (key, base) in bases {
        issues.extend(validate_effective(base, &base["markers"], key, export));
    }
    for (cid, by) in obj(&p["character_overrides"])? {
        if !valid_name(cid) {
            issues.push("Character ID不正".into());
            continue;
        }
        for (key, over) in obj(by)? {
            let ctx = format!("{cid}/{key}");
            let Some(base) = bases.get(key) else {
                issues.push(format!("{ctx}: Base Presetなし"));
                continue;
            };
            if let Some(patches) = over["event_overrides"].as_object() {
                for mid in patches.keys() {
                    if !arr(&base["markers"])?
                        .iter()
                        .any(|e| e["id"] == mid.as_str())
                    {
                        issues.push(format!("{ctx}: 継承イベント {mid} がありません"));
                    }
                }
            }
            match motion::effective_preset(p, key, Some(cid)) {
                Ok(e) => issues.extend(validate_effective(
                    &e["sequence"],
                    &e["markers"],
                    &ctx,
                    export
                        && ["motion_override", "event_overrides", "added_events"]
                            .iter()
                            .any(|k| over.get(*k).is_some()),
                )),
                Err(e) => issues.push(format!("{ctx}: {e}")),
            }
        }
    }
    Ok(issues)
}

fn issue(code: &'static str, path: &str, msg: &str, warning: bool) -> motion::Issue {
    motion::Issue {
        code,
        message_ja: msg.into(),
        source_path: path.into(),
        recoverable: true,
        suggested_action: String::new(),
        level: if warning { "warning" } else { "error" },
    }
}

/// Asset observations are path -> actual SHA-256, null/missing means unavailable.
/// The host (phase 4) supplies this map from safe filesystem checks.
pub fn validate_project(
    p: &Value,
    observed: &BTreeMap<String, String>,
    export: bool,
) -> Vec<motion::Issue> {
    let mut out = vec![];
    if p["schema_version"].as_u64() != Some(1) || p["kind"] != "battle_motion_timing_project" {
        out.push(issue("SCHEMA_VERSION", "", "プロジェクト形式不正", false));
        return out;
    }
    if p["timebase"] != json!({"ticks_per_second":60}) {
        out.push(issue("TIMEBASE", "", "時間軸不正", false));
    }
    for k in ["assets", "stage_layout"] {
        if !p[k].is_object() {
            out.push(issue("DATA_SHAPE", k, "オブジェクト形式不正", false));
        }
    }
    for k in ["actors", "sequences", "markers"] {
        if !p[k].is_array() {
            out.push(issue("DATA_SHAPE", k, "配列形式不正", false));
        }
    }
    if !out.is_empty() {
        return out;
    }
    let mut seen = BTreeSet::new();
    for k in ["actors", "sequences", "markers"] {
        if let Some(a) = p[k].as_array() {
            for x in a {
                if !x["id"]
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && seen.insert(s))
                {
                    out.push(issue("DUPLICATE_ID", k, "ID欠落または重複", false));
                }
            }
        }
    }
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
    let timeline = motion::resolve_timeline(p);
    for item in &timeline.resolved {
        let m = &item["marker"];
        let id = m["id"].as_str().unwrap_or("");
        let tick = item["tick"].as_u64().unwrap_or(0);
        if !allowed(&m["type"], EVENTS) {
            out.push(issue("EVENT_TYPE", id, "未対応Marker種類", false));
        }
        if !m["actor_id"].is_null()
            && m["actor_id"]
                .as_str()
                .is_none_or(|id| find_index(&p["actors"], id).is_err())
        {
            out.push(issue("MARKER_ACTOR", id, "Marker Actor参照不正", false));
        }
        if !allowed(
            &m["evidence_status"],
            &["unverified", "provisional", "observed", "adopted"],
        ) {
            out.push(issue("EVIDENCE_STATUS", id, "根拠状態不正", false));
        }
        let mut ranges = BTreeMap::<&str, (u64, u64)>::new();
        for i in &timeline.intervals {
            let range = ranges
                .entry(&i.sequence_id)
                .or_insert((i.start_tick, i.end_tick));
            range.0 = range.0.min(i.start_tick);
            range.1 = range.1.max(i.end_tick);
        }
        if !ranges.is_empty()
            && !ranges.values().any(|(lo, hi)| *lo <= tick && tick < *hi)
            && m["out_of_range_approved"] != true
        {
            out.push(issue(
                "MARKER_OUTSIDE",
                id,
                "MarkerはSequence範囲外",
                !export,
            ));
        }
        if export
            && m["type"] != "annotation"
            && (m["approved"] != true || !allowed(&m["evidence_status"], &["observed", "adopted"]))
        {
            out.push(issue("MARKER_UNAPPROVED", id, "Marker未承認", false));
        }
        if m["type"] == "reaction_motion" && !allowed(&m["settings"]["motion"], MOTIONS) {
            out.push(issue("REACTION_MOTION", id, "被弾Motion不正", false));
        }
        if export
            && allowed(&m["type"], &["voice_request", "se_request"])
            && !m["settings"]["voice_identifier"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 128)
        {
            out.push(issue(
                if m["type"] == "voice_request" {
                    "VOICE_IDENTIFIER"
                } else {
                    "SE_IDENTIFIER"
                },
                id,
                "Voice/SE識別子不正",
                false,
            ));
        }
    }
    if export {
        let layout = &p["stage_layout"];
        if !allowed(&layout["status"], &["observed", "adopted"]) {
            out.push(issue("LAYOUT_UNVERIFIED", "", "Stage配置未確認", false));
        }
        let params = &layout["parameters"];
        if ![
            "ally_origin",
            "enemy_origin",
            "basis_x",
            "basis_y",
            "foot_anchor",
            "global_scale",
        ]
        .iter()
        .all(|k| params.get(*k).is_some())
        {
            out.push(issue("LAYOUT_PARAMS", "", "Stage配置パラメータ不足", false));
        } else if !params.as_object().is_some_and(|o| {
            o.values().all(|v| {
                if let Some(a) = v.as_array() {
                    a.iter().all(|v| v.as_f64().is_some_and(f64::is_finite))
                } else {
                    v.as_f64().is_some_and(f64::is_finite)
                }
            })
        }) {
            out.push(issue("LAYOUT_FINITE", "", "Stage配置数値不正", false));
        }
        if let Some(s) = p["sequences"].as_array() {
            if s.is_empty() {
                out.push(issue("SEQUENCE_EMPTY", "", "Sequenceなし", false));
            }
            if s.iter().any(|x| x["approved"] != true) {
                out.push(issue("SEQUENCE_UNAPPROVED", "", "Sequence未承認", false));
            }
            if s.iter().any(|x| {
                timeline
                    .intervals
                    .iter()
                    .filter(|i| x["id"] == i.sequence_id.as_str())
                    .count()
                    != x["stages"].as_array().map_or(0, Vec::len)
            }) {
                out.push(issue("STAGES_INCOMPLETE", "", "Motion参照未解決", false));
            }
        }
    }
    out.extend(timeline.issues);
    out
}
