use super::super::waves::{empty_wave, enemies, fixed_occupied_slots, wave_mode};
use crate::Result;
use serde_json::{json, Map, Value};

/// Metadata preserves document order and lets draft modes edit their candidates.
pub(crate) fn metadata_placements(
    headers: Vec<(&str, Option<&str>)>,
) -> Vec<(usize, &'static str)> {
    headers
        .into_iter()
        .enumerate()
        .filter_map(|(index, (name, mode))| {
            super::super::waves::wave_digits(name)?;
            let collection = if mode == Some("fixed") {
                "slots"
            } else {
                "candidates"
            };
            Some((index, collection))
        })
        .collect()
}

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
