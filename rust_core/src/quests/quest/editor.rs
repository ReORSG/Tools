use super::contract::{id, public_skill_id, STATUS_FIELDS};
use super::waves::{empty_wave, enemies, fixed_occupied_slots, wave_mode};
use crate::{canonical, Result, MAX_SAFE_COUNT};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

/// Wave keys shown by the editor include invalid numeric names so they can be repaired.
pub fn editor_wave_keys(doc: &Value) -> Vec<String> {
    let mut names = doc
        .as_object()
        .into_iter()
        .flat_map(|o| o.keys())
        .filter(|key| {
            key.strip_prefix("wave").is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit())
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    names.sort_by(|a, b| {
        let a = a[4..].trim_start_matches('0');
        let b = b[4..].trim_start_matches('0');
        a.len().cmp(&b.len()).then_with(|| a.cmp(b))
    });
    names
}

pub(crate) fn editor_wave_view(document: &Value, current: Option<&str>) -> Value {
    let waves = editor_wave_keys(document);
    let index = current
        .and_then(|current| waves.iter().position(|name| name == current))
        .unwrap_or(0);
    let selected = waves.get(index);
    let wave = selected
        .and_then(|key| document.get(key))
        .unwrap_or(&Value::Null);
    let entries = enemies(wave);
    let occupied = if wave_mode(wave) == "fixed" {
        fixed_occupied_slots(&entries)
    } else {
        Default::default()
    };
    let enemies = entries
        .into_iter()
        .map(|(name, enemy)| (name, enemy.clone()))
        .collect::<Map<_, _>>();
    json!({
        "waves": waves,
        "selected": selected,
        "can_move_up": index > 0,
        "can_move_down": index + 1 < waves.len(),
        "enemies": enemies,
        "occupied": occupied,
    })
}

pub fn editor_wave_change(
    document: &Value,
    selected: &str,
    action: &str,
    mode: Option<&str>,
) -> Result<Value> {
    let mut doc = document.as_object().ok_or("Invalid Quest root")?.clone();
    let mut waves = editor_wave_keys(document);
    let index = waves.iter().position(|key| key == selected);
    if action == "add" {
        let next = waves
            .last()
            .map(|key| key[4..].parse::<u64>())
            .transpose()
            .map_err(|_| "Invalid Wave index")?
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("Wave index overflow")?;
        let key = format!("wave{next}");
        doc.insert(key.clone(), empty_wave("fixed")?);
        return Ok(json!({"document":doc,"selected":key}));
    }
    let index = index.ok_or("No selected Wave")?;
    if action == "mode" {
        let wave = doc
            .get_mut(selected)
            .and_then(Value::as_object_mut)
            .ok_or("Invalid Wave")?;
        wave.insert(
            "placement".into(),
            empty_wave(mode.ok_or("Missing mode")?)?["placement"].clone(),
        );
        return Ok(json!({"document":doc,"selected":selected}));
    }
    let originals = waves.clone();
    let selected_index = match action {
        "copy" => {
            waves.insert(index + 1, selected.to_owned());
            index + 1
        }
        "up" if index > 0 => {
            waves.swap(index, index - 1);
            index - 1
        }
        "down" if index + 1 < waves.len() => {
            waves.swap(index, index + 1);
            index + 1
        }
        "delete" => {
            waves.remove(index);
            index.min(waves.len().saturating_sub(1))
        }
        _ => return Err("Invalid Wave editing action".into()),
    };
    for key in originals {
        doc.shift_remove(&key);
    }
    if waves.is_empty() {
        doc.insert("wave1".into(), empty_wave("fixed")?);
    }
    for (i, key) in waves.iter().enumerate() {
        doc.insert(format!("wave{}", i + 1), document[key].clone());
    }
    Ok(json!({"document":doc,"selected":format!("wave{}",selected_index+1)}))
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

pub fn editor_percent(raw: &str) -> Result<Value> {
    // probability = displayed percentage / 100, preserving exact decimal input.
    let decimal = crate::decimal::Decimal::parse(raw.trim())?.shift(-2)?;
    decimal.probability()?;
    Ok(Value::Number(decimal.number()?))
}

pub fn editor_drop_tsv(text: &str) -> Result<Value> {
    let mut drops = Map::new();
    let lines = text.trim().lines().collect::<Vec<_>>();
    if lines.is_empty() || lines.len() > 1000 {
        return Err("Drop TSV must contain 1 to 1000 rows".into());
    }
    for (index, line) in lines.into_iter().enumerate() {
        let cols = line.split('\t').map(str::trim).collect::<Vec<_>>();
        if cols.len() != 3 {
            return Err(format!("TSV line {}: expected three fields", index + 1));
        }
        let id = canonical(cols[0], 1, u32::MAX as u64)?.to_string();
        let probability = editor_percent(cols[1])?;
        let count = canonical(cols[2], 1, MAX_SAFE_COUNT)?;
        if drops
            .insert(id, json!({"probability":probability,"count":count}))
            .is_some()
        {
            return Err(format!("TSV line {}: duplicate Item ID", index + 1));
        }
    }
    Ok(Value::Object(drops))
}
