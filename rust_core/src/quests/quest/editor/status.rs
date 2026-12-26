use super::super::{
    contract::{id, public_skill_id, STATUS_FIELDS},
    waves::enemies,
};
use super::wave_editor::editor_wave_keys;
use crate::{canonical, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(serde::Deserialize)]
pub(crate) struct StatusInput {
    key: String,
    kind: String,
    raw: String,
    initial: Option<String>,
    original: Option<String>,
}

pub(crate) fn duplicate_skills(first: &Value, second: &Value) -> bool {
    public_skill_id(first).is_ok_and(|id| id != 0 && public_skill_id(second) == Ok(id))
}

pub(crate) fn metadata_values(fields: Vec<(&str, &str)>) -> Value {
    let mut values = Vec::with_capacity(fields.len());
    for (index, (kind, raw)) in fields.into_iter().enumerate() {
        match editor_status_value(kind, raw) {
            Ok(value) => values.push(value),
            Err(error) => return json!({"index":index,"error":error}),
        }
    }
    Value::Array(values)
}

pub(crate) fn status_edit(fields: Vec<StatusInput>) -> Value {
    let mut updated = Value::Object(Default::default());
    for (index, field) in fields.into_iter().enumerate() {
        let mut value = match editor_status_value(&field.kind, &field.raw) {
            Ok(value) => value,
            Err(error) => return json!({"index":index,"error":error}),
        };
        // The browser can normalize line breaks when initializing a text control.
        if field.kind == "identifier" && field.initial.as_ref() == Some(&field.raw) {
            if let Some(original) = field
                .original
                .filter(|s| !s.chars().all(crate::editor::browser_text::is_whitespace))
            {
                value = Value::String(original);
            }
        }
        updated[field.key] = value;
    }
    let duplicate = duplicate_skills(&updated["skill1"], &updated["skill2"]);
    json!({"updated":updated,"duplicate":duplicate})
}

pub fn editor_status_references(document: &Value) -> BTreeSet<String> {
    editor_wave_keys(document)
        .iter()
        .flat_map(|wave| enemies(&document[wave]))
        .filter_map(|(_, enemy)| id(&enemy["id"]).map(|id| id.to_string()))
        .collect()
}

pub fn editor_missing_status_fields(status: &Value) -> Vec<&'static str> {
    STATUS_FIELDS
        .into_iter()
        .filter(|field| {
            let value = &status[*field];
            value.is_null()
                || value.as_str().is_some_and(|text| {
                    text.chars().all(crate::editor::browser_text::is_whitespace)
                })
        })
        .collect()
}

pub fn editor_status_value(kind: &str, raw: &str) -> Result<Value> {
    let value = raw.trim();
    if value.is_empty() {
        return if ["animationeffect", "bosstype"].contains(&kind) {
            Ok(json!(0))
        } else {
            Err("Required value missing".into())
        };
    }
    match kind {
        "animationeffect" | "bosstype" | "objecttype" => {
            let negative = value.starts_with('-');
            let digits = value.strip_prefix('-').unwrap_or(value);
            let magnitude = canonical(digits, 0, i32::MAX as u64 + u64::from(negative))? as i64;
            let number = if negative { -magnitude } else { magnitude };
            let valid = match kind {
                "animationeffect" => true,
                "bosstype" => (0..=3).contains(&number),
                _ => (0..=2).contains(&number),
            };
            if !valid {
                return Err("Integer value out of range".into());
            }
            Ok(json!(number))
        }
        "attribute" => Ok(json!(canonical(value, 0, 3)?)),
        "speed" => Ok(json!(canonical(value, 0, 32)?)),
        "gold" => Ok(json!(canonical(value, 0, u32::MAX as u64)?)),
        "number" => {
            let number = value.parse::<f64>().map_err(|_| "Invalid numeric value")?;
            if number < 0.0 || !number.is_finite() || !(number as f32).is_finite() {
                return Err("Nonnegative finite f32 value required".into());
            }
            Ok(json!(number))
        }
        "identifier" => {
            Ok(public_skill_id(&json!(raw)).map_or_else(|_| json!(raw), |id| json!(id)))
        }
        _ => Err("Unknown Quest status field".into()),
    }
}
