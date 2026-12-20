use super::stage::MAX_STAGES;
use crate::Result;
use serde_json::{json, Value};

const EDITABLE_FIELDS: [&str; 8] = [
    "action",
    "start_tick",
    "stages",
    "stage_ids",
    "wait_after_ticks",
    "movement_after",
    "loop_ends",
    "approved",
];

pub fn merge_patch(source: &Value, patch: &Value) -> Result<Value> {
    let mut result = source.as_object().ok_or("Preset形式不正")?.clone();
    for (k, change) in patch.as_object().ok_or("Preset patch不正")? {
        if change.is_null() {
            result.remove(k);
        } else if change.is_object() && result.get(k).is_some_and(Value::is_object) {
            let updated = merge_patch(result.get(k).ok_or("Preset key不正")?, change)?;
            result.insert(k.clone(), updated);
        } else {
            result.insert(k.clone(), change.clone());
        }
    }
    Ok(Value::Object(result))
}

/// Base library must be initialized by caller; no mutation of project or generated IDs.
pub fn effective_preset(project: &Value, key: &str, character_id: Option<&str>) -> Result<Value> {
    let base = project["base_presets"]
        .get(key)
        .and_then(Value::as_object)
        .ok_or("共通Presetなし")?;
    let stages = base
        .get("stages")
        .and_then(Value::as_array)
        .ok_or("Preset stages不正")?;
    if stages.len() > MAX_STAGES {
        return Err("Preset stage数上限超過".into());
    }
    let mut seq = serde_json::Map::new();
    for k in std::iter::once("id").chain(EDITABLE_FIELDS) {
        seq.insert(
            k.into(),
            base.get(k)
                .cloned()
                .unwrap_or_else(|| json!(vec![Value::Null; stages.len()])),
        );
    }
    let mut events = base
        .get("markers")
        .and_then(Value::as_array)
        .ok_or("Preset markers不正")?
        .clone();
    if let Some(id) = character_id.filter(|s| !s.is_empty()) {
        if id.len() > 96
            || !id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-.:".contains(&b))
        {
            return Err("character_id不正".into());
        }
        let over = &project["character_overrides"][id][key];
        if let Some(overrides) = over["motion_override"].as_object() {
            for k in EDITABLE_FIELDS {
                if let Some(v) = overrides.get(k) {
                    seq.insert(k.into(), v.clone());
                }
            }
        }
        let mut changed = vec![];
        for event in events {
            let id = event["id"].as_str().ok_or("marker ID不正")?;
            if let Some(patch) = over["event_overrides"].get(id) {
                if patch.is_null() {
                    continue;
                }
                let mut item = merge_patch(&event, patch)?;
                item["id"] = json!(id);
                changed.push(item);
            } else {
                changed.push(event);
            }
        }
        if let Some(added) = over["added_events"].as_array() {
            changed.extend(added.iter().cloned());
        }
        events = changed;
    }
    let indices = seq
        .get("stage_ids")
        .and_then(Value::as_array)
        .ok_or("stage_ids不正")?;
    for e in &mut events {
        let index = e["when"]["stage_id"]
            .as_str()
            .and_then(|id| indices.iter().position(|x| x.as_str() == Some(id)));
        if let Some(i) = index {
            if let Some(w) = e.get_mut("when").and_then(Value::as_object_mut) {
                w.insert("stage_index".into(), json!(i));
            }
        }
    }
    Ok(json!({"sequence":seq,"markers":events}))
}
