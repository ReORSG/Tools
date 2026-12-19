//! Pure draft identity and serialization, excluding actual timestamps/storage.
use crate::{resource, Result};
use serde_json::{json, Value};
pub const MAX_BYTES: usize = 12 * 1024 * 1024;
pub fn name(tool: &str, relative: &str) -> Result<String> {
    if !["motion", "quest", "scene", "formation"].contains(&tool) || relative.chars().count() > 512
    {
        return Err("復旧データ識別子不正".into());
    }
    Ok(format!(
        ".development_tool_suite/drafts/{}_{}.draft.json",
        tool,
        &resource::sha256(relative.as_bytes())[..20]
    ))
}
pub fn load(raw: &[u8], tool: &str, relative: &str) -> Result<Value> {
    name(tool, relative)?;
    let v = crate::json::parse(raw, MAX_BYTES)?;
    if v["draft_version"].as_u64() != Some(1)
        || v["tool"] != tool
        || v["source_path"] != relative
        || !v["data"].is_object()
    {
        return Err("復旧データ形式不正".into());
    }
    Ok(v)
}
pub fn create(
    tool: &str,
    relative: &str,
    data: &Value,
    source_hash: Option<&str>,
    saved_at: &str,
) -> Result<Value> {
    let name = name(tool, relative)?;
    if !data.is_object() || source_hash.is_some_and(|s| !resource::valid_digest(s)) {
        return Err("復旧データ形式不正".into());
    }
    let doc = json!({"draft_version":1,"tool":tool,"source_path":relative,"source_sha256":source_hash,"saved_at":saved_at,"data":data});
    let content = serde_json::to_string(&doc).map_err(|e| e.to_string())?;
    if content.len() > MAX_BYTES {
        return Err("復旧データ容量上限超過".into());
    }
    Ok(json!({"name":name,"content":content}))
}
pub fn remap_quest(raw: &[u8], from: &str, to: &str) -> Result<Value> {
    let mut d = crate::json::parse(raw, MAX_BYTES)?;
    if d["tool"] != "quest" || d["source_path"] != from {
        return Err("Quest復旧データ参照先不一致".into());
    }
    d["source_path"] = json!(to);
    let content = serde_json::to_string(&d).map_err(|e| e.to_string())?;
    if content.len() > MAX_BYTES {
        return Err("復旧データ容量上限超過".into());
    }
    Ok(
        json!({"from":format!("out/{}",name("quest",from)?),"to":format!("out/{}",name("quest",to)?),"content":content}),
    )
}
