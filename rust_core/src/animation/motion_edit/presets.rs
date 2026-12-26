use super::identity::{ensure, Ids};
use super::schema::{arr, arr_mut, obj, obj_mut, string, valid_name, CUSTOM, FIELDS};
use crate::{motion, Result};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

fn diff(a: &Value, b: &Value) -> Result<Value> {
    let (a, b) = (obj(a)?, obj(b)?);
    let mut out = Map::new();
    for k in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
        match (a.get(k), b.get(k)) {
            (_, None) => {
                out.insert(k.clone(), Value::Null);
            }
            (None, Some(v)) => {
                out.insert(k.clone(), v.clone());
            }
            (Some(x), Some(y)) if x != y => {
                let d = if x.is_object() && y.is_object() {
                    diff(x, y)?
                } else {
                    y.clone()
                };
                out.insert(k.clone(), d);
            }
            _ => {}
        }
    }
    Ok(Value::Object(out))
}

fn marker_store(p: &Value, m: &Value, preview: &Value) -> Result<Value> {
    let mut m = m.clone();
    let id = obj_mut(&mut m)?.remove("actor_id").unwrap_or(Value::Null);
    let role = if &id != preview {
        arr(&p["actors"])?
            .iter()
            .find(|a| a["id"] == id)
            .map(|a| a["role"].as_str().unwrap_or("defender"))
            .unwrap_or(m["target_role"].as_str().unwrap_or("attacker"))
    } else {
        m["target_role"].as_str().unwrap_or("attacker")
    };
    let role = role.to_owned();
    m["target_role"] = json!(role);
    Ok(m)
}

pub(super) fn preset_edit(p: &mut Value, op: &str, v: &Value, ids: &mut Ids) -> Result<()> {
    if op == "storage" {
        p["sequences"] = json!([]);
        p["markers"] = json!([]);
        return Ok(());
    }
    ensure(p, ids)?;
    match op {
        "ensure_library" => {}
        "add_preset" => {
            let key = string(&v["key"])?;
            let source = v["clone_from"].as_str().unwrap_or("normal_attack");
            if !valid_name(key) || p["base_presets"].get(key).is_some() {
                return Err("Preset名不正または重複".into());
            }
            let mut preset = p["base_presets"].get(source).ok_or("複製元なし")?.clone();
            let new_id = format!("preset_{key}_{}", ids.take()?);
            preset["id"] = json!(new_id);
            preset["action"] = json!(CUSTOM);
            let old = arr(&preset["stage_ids"])?.clone();
            let new = ids.many(old.len())?;
            let mapping: BTreeMap<_, _> = old
                .iter()
                .zip(&new)
                .map(|(a, b)| Ok((string(a)?, b.clone())))
                .collect::<Result<_>>()?;
            preset["stage_ids"] = json!(new);
            for m in arr_mut(&mut preset["markers"])? {
                m["id"] = json!(ids.take()?);
                m["when"]["sequence_id"] = json!(new_id);
                if let Some(id) = m["when"]["stage_id"].as_str().and_then(|s| mapping.get(s)) {
                    m["when"]["stage_id"] = json!(id);
                }
            }
            preset["approved"] = json!(false);
            p["base_presets"][key] = preset;
        }
        "activate_preview" => {
            let key = string(&v["key"])?;
            let cid = v["character_id"].as_str().filter(|s| !s.is_empty());
            let eff = motion::effective_preset(p, key, cid)?;
            let actors = arr(&p["actors"])?;
            let preview = v["preview_actor_id"]
                .as_str()
                .or_else(|| {
                    p["editor"]["preview_actor_id"]
                        .as_str()
                        .filter(|s| !s.is_empty() && actors.iter().any(|a| a["id"] == *s))
                })
                .or_else(|| {
                    actors
                        .iter()
                        .find(|a| a["role"] == "attacker")
                        .or_else(|| actors.first())
                        .and_then(|a| a["id"].as_str())
                })
                .map(str::to_owned);
            let mut seq = eff["sequence"].clone();
            seq["actor_id"] = json!(preview.as_deref().unwrap_or(""));
            let mut events = arr(&eff["markers"])?.clone();
            for m in &mut events {
                let role = m["target_role"].as_str().unwrap_or("attacker");
                m["actor_id"] = if role == "attacker" {
                    json!(preview)
                } else {
                    actors
                        .iter()
                        .find(|a| a["role"] == role)
                        .map(|a| a["id"].clone())
                        .unwrap_or(Value::Null)
                };
            }
            p["editor"]["preset_key"] = json!(key);
            p["editor"]["edit_scope"] = json!(if cid.is_some() { "override" } else { "base" });
            p["editor"]["character_id"] = json!(cid.unwrap_or(""));
            p["editor"]["preview_actor_id"] = json!(preview.unwrap_or_default());
            p["sequences"] = json!([seq]);
            p["markers"] = json!(events);
        }
        "commit_preview" => {
            let Some(seq) = arr(&p["sequences"])?.first() else {
                return Ok(());
            };
            let key = string(&p["editor"]["preset_key"])?.to_owned();
            let base = p["base_presets"]
                .get(&key)
                .ok_or("Base Presetがありません")?
                .clone();
            if seq["id"] != base["id"] {
                return Err("Sequence ID不一致".into());
            }
            let n = arr(&seq["stages"])?.len();
            let updated: Map<String, Value> = FIELDS
                .iter()
                .map(|k| {
                    (
                        (*k).into(),
                        seq.get(*k).cloned().unwrap_or(json!(vec![Value::Null; n])),
                    )
                })
                .collect();
            let events: Vec<Value> = arr(&p["markers"])?
                .iter()
                .map(|m| marker_store(p, m, &seq["actor_id"]))
                .collect::<Result<_>>()?;
            if p["editor"]["edit_scope"] == "base" {
                let b = obj_mut(&mut p["base_presets"][key.as_str()])?;
                b.extend(updated);
                b.insert("markers".into(), json!(events));
                return Ok(());
            }
            let cid = string(&p["editor"]["character_id"])?.to_owned();
            if !valid_name(&cid) {
                return Err("Character ID不正".into());
            }
            let original: BTreeMap<&str, &Value> = arr(&base["markers"])?
                .iter()
                .map(|e| Ok((string(&e["id"])?, e)))
                .collect::<Result<_>>()?;
            let edited: BTreeMap<&str, &Value> = events
                .iter()
                .map(|e| Ok((string(&e["id"])?, e)))
                .collect::<Result<_>>()?;
            let mut patches = Map::new();
            for (id, e) in &original {
                match edited.get(id) {
                    None => {
                        patches.insert((*id).into(), Value::Null);
                    }
                    Some(x) if x != e => {
                        patches.insert((*id).into(), diff(e, x)?);
                    }
                    _ => {}
                }
            }
            let added: Vec<_> = events
                .iter()
                .filter(|e| {
                    e["id"]
                        .as_str()
                        .is_some_and(|id| !original.contains_key(id))
                })
                .cloned()
                .collect();
            let seq_diff: Map<_, _> = updated
                .into_iter()
                .filter(|(k, v)| base.get(k) != Some(v))
                .collect();
            let mut result = Map::new();
            if !seq_diff.is_empty() {
                result.insert("motion_override".into(), Value::Object(seq_diff));
            }
            if !patches.is_empty() {
                result.insert("event_overrides".into(), Value::Object(patches));
            }
            if !added.is_empty() {
                result.insert("added_events".into(), json!(added));
            }
            let over = obj_mut(&mut p["character_overrides"])?;
            let by = obj_mut(over.entry(cid.clone()).or_insert(json!({})))?;
            if result.is_empty() {
                by.remove(&key);
            } else {
                by.insert(key, Value::Object(result));
            }
            if by.is_empty() {
                over.remove(&cid);
            }
        }
        "storage" => {
            p["sequences"] = json!([]);
            p["markers"] = json!([]);
        }
        _ => return Err("Preset操作不正".into()),
    }
    Ok(())
}
