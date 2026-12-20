use super::contract::{parse, MAX_BYTES, STATUS_FIELDS};
use super::validation::validate;
use super::waves::sorted_waves;
use crate::Result;
use serde_json::Value;

/// Validated compact export with numeric key order and stable field ordering.
/// Decimal values are emitted without binary floating-point conversion.
pub fn serialize(doc: &Value) -> Result<String> {
    let errors = validate(doc);
    if let Some(first) = errors.first() {
        return Err(format!(
            "書出し不可: {}（ほか{}件）",
            first.message,
            errors.len() - 1
        ));
    }
    fn j(v: &Value) -> Result<String> {
        crate::decimal::emit(v)
    }
    fn object(fields: Vec<(String, String)>) -> Result<String> {
        let mut items = Vec::new();
        for (k, v) in fields {
            items.push(format!("{}:{v}", j(&Value::String(k))?));
        }
        Ok(format!("{{{}}}", items.join(",")))
    }
    fn numeric(v: &Value) -> Result<Vec<(&String, &Value)>> {
        let mut rows = v
            .as_object()
            .ok_or("辞書形式不正")?
            .iter()
            .collect::<Vec<_>>();
        rows.sort_by(|(a, _), (b, _)| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
        Ok(rows)
    }
    fn enemy(v: &Value, fixed: bool) -> Result<String> {
        let mut fields = vec![("id".into(), j(&v["id"])?)];
        if fixed {
            let mut multi = v["multi"].as_array().ok_or("multi形式不正")?.clone();
            multi.sort_by_key(Value::as_u64);
            fields.push(("multi".into(), j(&Value::Array(multi))?));
        }
        let mut drops = vec![];
        for (k, d) in numeric(&v["drop"])? {
            drops.push((
                k.clone(),
                object(vec![
                    ("probability".into(), j(&d["probability"])?),
                    ("count".into(), j(&d["count"])?),
                ])?,
            ));
        }
        fields.push(("drop".into(), object(drops)?));
        fields.push(("bosstype".into(), j(&v["bosstype"])?));
        object(fields)
    }
    let mut fields = vec![("clear_rewards".into(), j(&doc["clear_rewards"])?)];
    let mut status = vec![];
    for (k, v) in numeric(&doc["enemy_status"])? {
        let mut s = vec![];
        for f in STATUS_FIELDS {
            s.push((f.into(), j(&v[f])?));
        }
        status.push((k.clone(), object(s)?));
    }
    fields.push(("enemy_status".into(), object(status)?));
    for w in sorted_waves(doc) {
        let p = &doc[&w]["placement"];
        let mut parts = vec![("mode".into(), j(&p["mode"])?)];
        if p["mode"] == "fixed" {
            let mut slots = vec![];
            for (k, v) in numeric(&p["slots"])? {
                slots.push((k.clone(), enemy(v, true)?));
            }
            parts.push(("slots".into(), object(slots)?));
        } else {
            parts.push(("min_count".into(), j(&p["min_count"])?));
            parts.push(("max_count".into(), j(&p["max_count"])?));
            let mut candidates = Vec::new();
            for v in p["candidates"].as_array().ok_or("候補形式不正")? {
                candidates.push(enemy(v, false)?);
            }
            parts.push(("candidates".into(), format!("[{}]", candidates.join(","))));
        }
        fields.push((w, object(vec![("placement".into(), object(parts)?)])?));
    }
    let output = object(fields)?;
    if output.len() > MAX_BYTES {
        return Err("Quest保存サイズ上限超過".into());
    }
    if !validate(&parse(output.as_bytes())?).is_empty() {
        return Err("Quest出力の再検証に失敗".into());
    }
    Ok(output)
}
