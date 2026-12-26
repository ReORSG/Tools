use super::super::schema::{action, allowed, arr, obj, valid_name, CUSTOM, EVENTS, MOTIONS};
use crate::{motion, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;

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
