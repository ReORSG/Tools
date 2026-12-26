//! Native and JSON bridge entry point; no arbitrary file path/command invocation.
use crate::Result;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeSet;
mod content;
mod master_commands;
mod motion_commands;
mod publication;
mod quests;

fn typed<T: DeserializeOwned>(v: &Value) -> Result<T> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}
fn text<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str().ok_or_else(|| format!("{k}は文字列です"))
}
fn boolean(v: &Value, k: &str, default: bool) -> Result<bool> {
    match v.get(k) {
        None => Ok(default),
        Some(x) => x.as_bool().ok_or_else(|| format!("{k}はboolです")),
    }
}
fn optional_ids(v: &Value, k: &str) -> Result<Option<BTreeSet<u32>>> {
    match v.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(ids) => Ok(Some(typed(ids)?)),
    }
}
fn as_json<T: serde::Serialize>(v: T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}
pub fn invoke(request: &Value) -> Result<Value> {
    let op = text(request, "operation")?;
    let v = request
        .get("input")
        .filter(|v| v.is_object())
        .ok_or("inputはオブジェクトです")?;
    match op.split_once('.').map_or(op, |(domain, _)| domain) {
        "character" | "masters" | "effects" => master_commands::handle(op, v),
        "formation" | "gacha" => content::handle(op, v),
        "quest" => quests::handle(op, v),
        "editor" if op == "editor.valid_id" => as_json(
            typed::<crate::editor::identifier::Field>(&v["field"])?.accepts(text(v, "text")?),
        ),
        "motion" => motion_commands::handle(op, v),
        "atlas" => match op {
            "atlas.sheet" => Ok(crate::editor::atlas::sheet(typed(&v["size"])?)),
            "atlas.fit" => as_json(crate::editor::atlas::fit(
                typed(&v["size"])?,
                typed(&v["bounds"])?,
            )),
            _ => Err(format!("未対応操作: {op}")),
        },
        "resource" | "public" | "draft" => publication::handle(op, v),
        _ => Err(format!("未対応操作: {op}")),
    }
}
