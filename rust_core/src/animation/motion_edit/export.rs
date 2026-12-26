use super::schema::{allowed, arr_mut, obj, obj_mut};
use super::validation::{validate_library, validate_project};
use crate::{motion, Result};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

fn clean_marker(v: &mut Value) {
    if let Some(o) = v.as_object_mut() {
        o.remove("note");
        if let Some(s) = o.get_mut("settings").and_then(Value::as_object_mut) {
            s.remove("preview_number");
        }
    }
}

fn clean_events(v: &mut Value) -> Result<()> {
    let a = arr_mut(v)?;
    a.retain(|m| m["type"] != "annotation");
    for m in a {
        clean_marker(m);
    }
    Ok(())
}

pub fn export_library(p: &Value) -> Result<Value> {
    let issues = validate_library(p, true)?;
    if !issues.is_empty() {
        return Err(issues.join("\n"));
    }
    let mut out = json!({"schema_version":1,"kind":"battle_motion_timing_preset_export","timebase":{"ticks_per_second":60},"base_presets":p["base_presets"],"character_overrides":p["character_overrides"],"source_evidence":p.get("source_evidence").cloned().unwrap_or(json!({}))});
    if allowed(&p["stage_layout"]["status"], &["observed", "adopted"]) {
        out["stage_layout"] = p["stage_layout"].clone();
    }
    for base in obj_mut(&mut out["base_presets"])?.values_mut() {
        clean_events(&mut base["markers"])?;
    }
    for by in obj_mut(&mut out["character_overrides"])?.values_mut() {
        for over in obj_mut(by)?.values_mut() {
            obj_mut(over)?.entry("added_events").or_insert(json!([]));
            clean_events(&mut over["added_events"])?;
            if let Some(patches) = over["event_overrides"].as_object_mut() {
                for patch in patches.values_mut() {
                    clean_marker(patch);
                }
            }
        }
    }
    Ok(out)
}

pub fn export_project(p: &Value, observed: &BTreeMap<String, String>) -> Result<Value> {
    let problems = validate_project(p, observed, true);
    if !problems.is_empty() {
        return Err(problems
            .iter()
            .map(|i| format!("[{}] {}", i.code, i.message_ja))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let mut out = Map::new();
    for k in [
        "schema_version",
        "timebase",
        "actors",
        "sequences",
        "markers",
        "stage_layout",
        "source_evidence",
    ] {
        out.insert(k.into(), p.get(k).ok_or("出力フィールド欠落")?.clone());
    }
    out.insert("kind".into(), json!("battle_motion_timing_export"));
    let mut assets = Map::new();
    for (id, a) in obj(&p["assets"])? {
        let mut asset = Map::new();
        for k in ["type", "relative_path", "sha256"] {
            asset.insert(k.into(), a.get(k).ok_or("素材出力フィールド欠落")?.clone());
        }
        let deps:Vec<_>=a.get("dependencies").and_then(Value::as_array).into_iter().flatten().map(|d|json!({"type":d["type"],"relative_path":d["relative_path"],"sha256":d["sha256"]})).collect();
        asset.insert("dependencies".into(), json!(deps));
        assets.insert(id.clone(), Value::Object(asset));
    }
    out.insert("assets".into(), Value::Object(assets));
    let mut out = Value::Object(out);
    for a in arr_mut(&mut out["actors"])? {
        let a = obj_mut(a)?;
        a.remove("label");
        a.remove("role");
    }
    clean_events(&mut out["markers"])?;
    let timeline = motion::resolve_timeline(p);
    for m in arr_mut(&mut out["markers"])? {
        m["resolved_tick"] = timeline
            .resolved
            .iter()
            .find(|v| v["id"] == m["id"])
            .ok_or("Marker時刻なし")?["tick"]
            .clone();
    }
    out["resolved_stages"] = json!(timeline.intervals);
    Ok(out)
}
