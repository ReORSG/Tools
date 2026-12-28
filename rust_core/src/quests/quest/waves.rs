use super::contract::integer;
use crate::Result;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub(super) fn wave_digits(k: &str) -> Option<&str> {
    let s = k.strip_prefix("wave")?;
    if s.is_empty() || s.starts_with('0') || !s.bytes().all(|b| b.is_ascii_digit()) {
        None
    } else {
        Some(s)
    }
}

pub fn sorted_waves(doc: &Value) -> Vec<String> {
    let Some(o) = doc.as_object() else {
        return vec![];
    };
    let mut names: Vec<_> = o
        .keys()
        .filter(|s| wave_digits(s).is_some())
        .cloned()
        .collect();
    names.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
    names
}

pub(super) fn enemies(wave: &Value) -> Vec<(String, &Value)> {
    let p = &wave["placement"];
    match p["mode"].as_str() {
        Some("fixed") => p["slots"]
            .as_object()
            .map(|s| s.iter().map(|(k, v)| (k.clone(), v)).collect())
            .unwrap_or_default(),
        Some("auto") => p["candidates"]
            .as_array()
            .map(|s| {
                s.iter()
                    .enumerate()
                    .map(|(i, v)| (i.to_string(), v))
                    .collect()
            })
            .unwrap_or_default(),
        _ => vec![],
    }
}

pub fn empty_quest() -> Value {
    json!({"ap_cost":super::DEFAULT_AP_COST,"clear_rewards":[],"enemy_status":{},"wave1":{"placement":{"mode":"fixed","slots":{}}}})
}

pub fn reorder_wave_keys(
    waves: &[String],
    source: usize,
    insertion: usize,
) -> Result<(Vec<String>, usize)> {
    if source >= waves.len() || insertion > waves.len() {
        return Err("Wave移動範囲外".into());
    }
    let mut out = waves.to_vec();
    let moved = out.remove(source);
    let index = insertion - usize::from(insertion > source);
    out.insert(index, moved);
    Ok((out, index))
}

pub fn reindex_waves(doc: &Value, order: &[String]) -> Result<Value> {
    let mut result = Map::new();
    for (idx, k) in order.iter().enumerate() {
        let w = doc.get(k).ok_or("Wave参照なし")?;
        if wave_digits(k).is_none() {
            return Err("Wave参照不正".into());
        }
        result.insert(format!("wave{}", idx + 1), w.clone());
    }
    Ok(Value::Object(result))
}

pub fn empty_wave(mode: &str) -> Result<Value> {
    match mode {
        "fixed" => Ok(json!({"placement":{"mode":"fixed","slots":{}}})),
        "auto" => {
            Ok(json!({"placement":{"mode":"auto","min_count":1,"max_count":1,"candidates":[]}}))
        }
        _ => Err("配置方式不正".into()),
    }
}

pub fn wave_mode(wave: &Value) -> &str {
    wave["placement"]["mode"].as_str().unwrap_or("")
}

pub fn wave_enemies(wave: &Value) -> Value {
    Value::Object(
        enemies(wave)
            .into_iter()
            .map(|(k, v)| (k, v.clone()))
            .collect(),
    )
}

pub fn occupied_slots(wave: &Value) -> BTreeMap<u32, String> {
    if wave_mode(wave) != "fixed" {
        return BTreeMap::new();
    }
    fixed_occupied_slots(&enemies(wave))
}

pub(super) fn fixed_occupied_slots(enemies: &[(String, &Value)]) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    for (k, v) in enemies {
        if !v.is_object() {
            continue;
        }
        if let Ok(n) = k.parse::<u32>() {
            if (1..=9).contains(&n) {
                out.entry(n).or_insert_with(|| k.clone());
            }
            if let Some(multi) = v["multi"].as_array() {
                for slot in multi {
                    if let Some(n) = integer(slot, 1, 9) {
                        out.entry(n as u32).or_insert_with(|| k.clone());
                    }
                }
            }
        }
    }
    out
}
