//! Reusable generator conditions, optimistic update plan (no filesystem writes).
use crate::{quest_random, resource, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PRESETS: usize = 100;
const REQUIRED: &[&str] = &[
    "wave_count",
    "mode",
    "min_count",
    "max_count",
    "enemy_ids",
    "ranges",
    "attributes",
    "slots",
    "drop_rules",
    "drop_count",
];
const OPTIONAL: &[&str] = &[
    "steps",
    "skill_choices",
    "enemy_attributes",
    "item_master_path",
    "objecttype",
    "animationeffect",
    "bosstype",
    "clear_rewards",
];
fn name(v: &Value) -> Result<String> {
    let s = v.as_str().ok_or("プリセット名不正")?;
    let n = s.trim();
    if n.is_empty()
        || n.chars().count() > 80
        || s.chars().any(|c| (c as u32) < 32 || c as u32 == 127)
    {
        return Err("プリセット名不正".into());
    }
    Ok(n.into())
}
fn conditions(v: &Value, legacy: bool) -> Result<()> {
    let o = v.as_object().ok_or("プリセット設定不正")?;
    if REQUIRED.iter().any(|k| !o.contains_key(*k))
        || o.keys()
            .any(|k| !REQUIRED.contains(&k.as_str()) && !OPTIONAL.contains(&k.as_str()))
        || !v["enemy_ids"].is_array()
        || o.get("item_master_path").is_some_and(|v| !v.is_string())
    {
        return Err("プリセット項目不正".into());
    }
    let mut raw = v.clone();
    raw["quest_count"] = json!(1);
    raw["seed"] = json!(0);
    quest_random::validate_conditions(&raw, legacy)
}
pub fn load(raw: Option<&[u8]>) -> Result<Value> {
    let Some(raw) = raw else {
        return Ok(json!({"presets":[],"sha256":null}));
    };
    let d = crate::json::parse(raw, MAX_BYTES)?;
    if d.as_object().is_none_or(|o| o.len() != 2) || d["version"].as_u64() != Some(1) {
        return Err("プリセット形式不正".into());
    }
    let rows = d["presets"]
        .as_array()
        .filter(|a| a.len() <= MAX_PRESETS)
        .ok_or("プリセット件数不正")?;
    let mut names = BTreeSet::new();
    for r in rows {
        let n = name(&r["name"])?;
        if r.as_object().is_none_or(|o| o.len() != 2) || r["name"] != n || !names.insert(n) {
            return Err("プリセット名重複または形式不正".into());
        }
        conditions(&r["conditions"], true)?;
    }
    Ok(json!({"presets":rows,"sha256":resource::sha256(raw)}))
}
pub fn change(raw: Option<&[u8]>, req: &Value) -> Result<Value> {
    let action = req["action"]
        .as_str()
        .filter(|s| ["add", "update", "delete"].contains(s))
        .ok_or("プリセット操作不正")?;
    let o = req.as_object().ok_or("操作形式不正")?;
    if !o.contains_key("expected_sha256")
        || o.keys().any(|k| {
            !(["action", "name", "expected_sha256"].contains(&k.as_str())
                || k == "conditions" && action != "delete"
                || k == "new_name" && action == "update")
        })
    {
        return Err("操作項目不正".into());
    }
    let current = load(raw)?;
    if current["sha256"] != req["expected_sha256"] {
        return Err("プリセットが外部で変更されました。再読込してください。".into());
    }
    let n = name(&req["name"])?;
    let new = req
        .get("new_name")
        .map(name)
        .transpose()?
        .unwrap_or_else(|| n.clone());
    let mut rows = current["presets"]
        .as_array()
        .ok_or("プリセット配列不正")?
        .clone();
    let pos = rows.iter().position(|r| r["name"] == n);
    match action {
        "add" => {
            if pos.is_some() || rows.len() >= MAX_PRESETS {
                return Err("プリセット名重複または上限超過".into());
            }
            conditions(&req["conditions"], false)?;
            rows.push(json!({"name":n,"conditions":req["conditions"]}));
        }
        "delete" => {
            rows.remove(pos.ok_or("プリセットなし")?);
        }
        _ => {
            let pos = pos.ok_or("プリセットなし")?;
            if rows
                .iter()
                .enumerate()
                .any(|(i, r)| i != pos && r["name"] == new)
            {
                return Err("プリセット名重複".into());
            }
            conditions(&req["conditions"], false)?;
            rows[pos] = json!({"name":new,"conditions":req["conditions"]});
        }
    }
    let content =
        serde_json::to_string(&json!({"version":1,"presets":rows})).map_err(|e| e.to_string())?;
    if content.len() > MAX_BYTES {
        return Err("プリセット保存容量上限超過".into());
    }
    Ok(
        json!({"presets":rows,"sha256":resource::sha256(content.as_bytes()),"content":content,"expected_sha256":current["sha256"]}),
    )
}
